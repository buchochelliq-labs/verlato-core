//! Where a release range's history comes from (issue #27).
//!
//! Verlato reads ranges from git by default ([`History::Git`]). A caller whose history lives
//! elsewhere (Mercurial, a tool with its own snapshots, plain folders) can supply it instead
//! ([`History::Supplied`]): a revisions file lists the revisions oldest first, with their
//! author, date, message, changed files and tags, and each file's content at a revision comes
//! from a folder per revision or from a read command. Both sources answer the same questions
//! (the commits of a range, the latest tag, a file at a revision, a revision's changes), so the
//! pipeline, the IntentumDiff engine and the `git` diff engine work the same way on both.
//!
//! The revisions file (`verlato.revisions.v1`) is documented in `docs/guide/history.md`.

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::git::{is_root_base, BaseResolution, Git, RawChange};
use crate::models::{ChangedFile, Commit};

/// The schema name a revisions file may declare in its `schema` field.
pub const REVISIONS_SCHEMA: &str = "verlato.revisions.v1";

/// The head that names the newest supplied revision, as `HEAD` does in git.
const HEAD: &str = "HEAD";

/// The history a range is read from.
#[derive(Clone)]
pub enum History {
    /// The git repository in the working directory (the default).
    Git(Git),
    /// A history the caller supplied with `--revisions`.
    Supplied(Arc<SuppliedHistory>),
}

impl History {
    pub fn is_git(&self) -> bool {
        matches!(self, History::Git(_))
    }

    /// The git repository, when the history is git's.
    pub fn git(&self) -> Option<&Git> {
        match self {
            History::Git(git) => Some(git),
            History::Supplied(_) => None,
        }
    }

    /// The base a range should start from (see [`Git::resolve_base`]). A supplied history is
    /// linear, so its bases are only checked.
    pub fn resolve_base(&self, base: &str, head: &str) -> Result<BaseResolution> {
        match self {
            History::Git(git) => git.resolve_base(base, head),
            History::Supplied(history) => {
                history.range(base, head)?;
                Ok(BaseResolution {
                    base: base.to_owned(),
                    note: None,
                })
            }
        }
    }

    /// The commits of `base..head`, oldest first, with their changed files and patches.
    pub fn collect_commits(&self, base: &str, head: &str) -> Result<Vec<Commit>> {
        match self {
            History::Git(git) => git.collect_commits(base, head),
            History::Supplied(history) => history.collect_commits(base, head),
        }
    }

    /// The newest tag at or before `head`.
    pub fn latest_tag(&self, head: &str) -> Option<String> {
        match self {
            History::Git(git) => git.latest_tag(head),
            History::Supplied(history) => history.latest_tag(head),
        }
    }

    /// A text file at a revision, or `None` when it is missing or unreadable.
    pub fn read_text(&self, rev: &str, path: &str) -> Option<String> {
        match self {
            History::Git(git) => git.run(&["show", &format!("{rev}:{path}")]).ok(),
            History::Supplied(history) => {
                let index = history.resolve(rev).ok()?;
                let bytes = history.read(index, path).ok()??;
                String::from_utf8(bytes.to_vec()).ok()
            }
        }
    }

    /// The files `sha` changed against `parent` (the empty tree for a root revision).
    pub fn raw_changes(&self, parent: Option<&str>, sha: &str) -> Result<Vec<RawChange>> {
        match self {
            History::Git(git) => {
                let parent = parent.map_or_else(|| git.empty_tree(), str::to_owned);
                git.raw_changes(&parent, sha)
            }
            History::Supplied(history) => {
                let index = history.resolve(sha)?;
                Ok(history
                    .changes(index)?
                    .iter()
                    .map(FileChange::raw_change)
                    .collect())
            }
        }
    }

    /// Both sides of each change: `[old 0, new 0, old 1, new 1, ...]`. A side that is missing
    /// (the old side of an addition, the new side of a removal) may be `None`.
    pub fn read_change_sides(
        &self,
        parent: Option<&str>,
        sha: &str,
        changes: &[RawChange],
    ) -> Result<Vec<Option<Vec<u8>>>> {
        match self {
            History::Git(git) => {
                let parent = parent.map_or_else(|| git.empty_tree(), str::to_owned);
                let mut specs = Vec::with_capacity(changes.len() * 2);
                for change in changes {
                    specs.push(format!("{parent}:{}", change.old_path));
                    specs.push(format!("{sha}:{}", change.new_path));
                }
                git.read_blobs(&specs)
            }
            History::Supplied(history) => {
                let index = history.resolve(sha)?;
                let mut sides = Vec::with_capacity(changes.len() * 2);
                for change in changes {
                    let old = match (change.status, index.checked_sub(1)) {
                        ('A', _) | (_, None) => None,
                        (_, Some(previous)) => history
                            .read(previous, &change.old_path)?
                            .map(|b| b.to_vec()),
                    };
                    let new = match change.status {
                        'D' => None,
                        _ => history.read(index, &change.new_path)?.map(|b| b.to_vec()),
                    };
                    sides.push(old);
                    sides.push(new);
                }
                Ok(sides)
            }
        }
    }
}

/// Where the content of a supplied revision's files comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentSource {
    /// Each revision's files are in `<root>/<revision id>/` (or the revision's own `dir`).
    Dirs(PathBuf),
    /// A command that prints a file at a revision on stdout.
    Command(ReadCommand),
}

/// A read command: an argument vector in which `{rev}` and `{path}` are replaced, argument by
/// argument, with the revision id and the file path. It is never run through a shell, so a
/// value can't add arguments or run anything: each placeholder stays inside the one argument
/// it was written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadCommand {
    argv: Vec<String>,
}

impl ReadCommand {
    /// From an argument vector (the stdio service's `read_command` array, or the
    /// `read.command` array of a revisions file).
    pub fn from_argv(argv: Vec<String>) -> Result<ReadCommand> {
        ensure!(!argv.is_empty(), "The read command is empty");
        ensure!(
            !argv[0].contains("{rev}") && !argv[0].contains("{path}"),
            "The read command's program can't be a placeholder: {:?}",
            argv[0]
        );
        for placeholder in ["{rev}", "{path}"] {
            ensure!(
                argv.iter().any(|arg| arg.contains(placeholder)),
                "The read command must contain {placeholder}, e.g. 'hg cat -r {{rev}} -- {{path}}'"
            );
        }
        Ok(ReadCommand { argv })
    }

    /// From a command line (`--read-cmd`), split into arguments with POSIX shell quoting
    /// rules before anything is substituted. See [`split_command_line`].
    pub fn parse(command_line: &str) -> Result<ReadCommand> {
        ReadCommand::from_argv(split_command_line(command_line)?)
    }

    /// The arguments for one read.
    pub fn argv_for(&self, rev: &str, path: &str) -> Vec<String> {
        self.argv
            .iter()
            .map(|arg| substitute(arg, rev, path))
            .collect()
    }
}

/// Replace `{rev}` and `{path}` in one argument, in a single left-to-right pass, so a value
/// that itself contains a placeholder is never substituted again.
fn substitute(arg: &str, rev: &str, path: &str) -> String {
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        if let Some(after) = tail.strip_prefix("{rev}") {
            out.push_str(rev);
            rest = after;
        } else if let Some(after) = tail.strip_prefix("{path}") {
            out.push_str(path);
            rest = after;
        } else {
            out.push('{');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Split a command line into arguments with POSIX shell quoting: whitespace separates
/// arguments, `'...'` is literal, `"..."` keeps whitespace (with `\"`, `\\`, `\$` and `` \` ``
/// escapes), and a backslash outside quotes escapes the next character. Nothing else of the
/// shell applies: no variables, globs, pipes or redirections.
pub fn split_command_line(line: &str) -> Result<Vec<String>> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            '\'' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => current.push(c),
                        None => bail!("Unterminated ' quote in the read command: {line}"),
                    }
                }
            }
            '"' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => current.push(c),
                            Some('\n') => {}
                            Some(c) => {
                                current.push('\\');
                                current.push(c);
                            }
                            None => bail!("Unterminated \" quote in the read command: {line}"),
                        },
                        Some(c) => current.push(c),
                        None => bail!("Unterminated \" quote in the read command: {line}"),
                    }
                }
            }
            '\\' => {
                in_arg = true;
                match chars.next() {
                    Some('\n') => {}
                    Some(c) => current.push(c),
                    None => current.push('\\'),
                }
            }
            c => {
                in_arg = true;
                current.push(c);
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    Ok(args)
}

/// How a supplied history is read: the revisions file and the content source options that
/// override the file's own `read` setting.
#[derive(Debug, Clone, Default)]
pub struct HistoryOptions {
    /// The revisions file (`--revisions`).
    pub revisions: PathBuf,
    /// `--revision-dirs`: each revision's files are in `<dir>/<revision id>/`.
    pub revision_dirs: Option<PathBuf>,
    /// `--read-cmd`: the command that prints a file at a revision.
    pub read_command: Option<ReadCommand>,
}

/// One changed file of a supplied revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// `A`, `M`, `D`, `R` or `C`, as in `git diff --raw`.
    pub status: char,
    pub path: String,
    /// The path before a rename or copy (the path itself otherwise).
    pub old_path: String,
}

impl FileChange {
    fn raw_change(&self) -> RawChange {
        RawChange {
            status: self.status,
            old_path: self.old_path.clone(),
            new_path: self.path.clone(),
        }
    }

    /// The status word Verlato's changed files use (`git` module's `normalize_status`).
    fn status_word(&self) -> &'static str {
        match self.status {
            'A' => "added",
            'D' => "removed",
            'R' => "renamed",
            'C' => "copied",
            _ => "modified",
        }
    }
}

#[derive(Debug, Clone)]
struct Revision {
    id: String,
    author: String,
    subject: String,
    body: String,
    /// `None`: computed by comparing this revision's folder with the previous one's.
    files: Option<Vec<FileChange>>,
    /// This revision's own folder (`dir`), resolved.
    dir: Option<PathBuf>,
}

/// A file's content at a revision (`None`: not there), shared between readers.
type FileContent = Option<Arc<Vec<u8>>>;

/// A history supplied by the caller: the revisions of a revisions file, oldest first.
#[derive(Debug)]
pub struct SuppliedHistory {
    revisions: Vec<Revision>,
    ids: HashMap<String, usize>,
    /// Tag name to revision index, in the order they were listed.
    tags: Vec<(String, usize)>,
    content: ContentSource,
    /// Where the read command runs.
    cwd: PathBuf,
    files_read: Mutex<HashMap<(usize, String), FileContent>>,
    computed_changes: Mutex<HashMap<usize, Arc<Vec<FileChange>>>>,
}

// -- the revisions file -------------------------------------------------------

#[derive(Deserialize)]
#[serde(untagged)]
enum RevisionsDocument {
    Object(RevisionsFile),
    List(Vec<RevisionEntry>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevisionsFile {
    #[serde(default)]
    schema: Option<String>,
    #[serde(default)]
    read: Option<ReadEntry>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
    revisions: Vec<RevisionEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadEntry {
    #[serde(default)]
    dirs: Option<String>,
    #[serde(default)]
    command: Option<CommandEntry>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CommandEntry {
    Argv(Vec<String>),
    Line(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevisionEntry {
    id: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    #[allow(dead_code)]
    date: Option<String>,
    #[serde(default)]
    message: String,
    #[serde(default)]
    files: Option<Vec<FileEntry>>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    dir: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileEntry {
    path: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    old_path: Option<String>,
}

/// A repository-relative path with `/` separators, and nothing that could leave the folder it
/// is read from.
fn check_relative_path(path: &str, what: &str) -> Result<()> {
    ensure!(!path.is_empty(), "{what}: a file path is empty");
    ensure!(
        !path.contains('\0') && !path.contains('\\'),
        "{what}: file path {path:?} must use / separators"
    );
    ensure!(
        !path.starts_with('/') && Path::new(path).is_relative(),
        "{what}: file path {path:?} must be relative"
    );
    ensure!(
        path.split('/').all(|part| !matches!(part, "" | "." | ".."))
            && Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "{what}: file path {path:?} must not contain empty, . or .. components"
    );
    Ok(())
}

fn parse_status(raw: Option<&str>, what: &str) -> Result<char> {
    Ok(match raw.unwrap_or("modified").trim().to_lowercase().as_str() {
        "a" | "added" => 'A',
        "m" | "modified" => 'M',
        "d" | "removed" | "deleted" => 'D',
        "r" | "renamed" => 'R',
        "c" | "copied" => 'C',
        other => bail!(
            "{what}: unknown file status {other:?} (use added, modified, removed, renamed or copied)"
        ),
    })
}

impl SuppliedHistory {
    /// Read and check a revisions file. `cwd` is where relative option paths start and where
    /// the read command runs; paths inside the file start at the file's folder.
    pub fn load(options: &HistoryOptions, cwd: &Path) -> Result<SuppliedHistory> {
        let path = if options.revisions.is_absolute() {
            options.revisions.clone()
        } else {
            cwd.join(&options.revisions)
        };
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("Could not read the revisions file {}", path.display()))?;
        let document: RevisionsDocument = serde_json::from_str(&text)
            .with_context(|| format!("Invalid revisions file {}", path.display()))?;
        let file_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let resolve = |dir: &str, base: &Path| {
            let dir = PathBuf::from(dir);
            if dir.is_absolute() {
                dir
            } else {
                base.join(dir)
            }
        };
        let (read, tags, entries) = match document {
            RevisionsDocument::List(entries) => (None, BTreeMap::new(), entries),
            RevisionsDocument::Object(file) => {
                if let Some(schema) = &file.schema {
                    ensure!(
                        schema == REVISIONS_SCHEMA,
                        "Unsupported revisions schema {schema:?} (expected {REVISIONS_SCHEMA:?})"
                    );
                }
                (file.read, file.tags, file.revisions)
            }
        };
        let content = match (&options.revision_dirs, &options.read_command) {
            (Some(_), Some(_)) => bail!("Use --revision-dirs or --read-cmd, not both"),
            (Some(dirs), None) => ContentSource::Dirs(resolve(&dirs.to_string_lossy(), cwd)),
            (None, Some(command)) => ContentSource::Command(command.clone()),
            (None, None) => match read {
                Some(ReadEntry {
                    dirs: Some(_),
                    command: Some(_),
                }) => bail!("The revisions file's read setting has both dirs and command"),
                Some(ReadEntry {
                    dirs: Some(dirs), ..
                }) => ContentSource::Dirs(resolve(&dirs, &file_dir)),
                Some(ReadEntry {
                    command: Some(command),
                    ..
                }) => ContentSource::Command(match command {
                    CommandEntry::Argv(argv) => ReadCommand::from_argv(argv)?,
                    CommandEntry::Line(line) => ReadCommand::parse(&line)?,
                }),
                _ => ContentSource::Dirs(file_dir.clone()),
            },
        };
        let dirs_mode = matches!(content, ContentSource::Dirs(_));

        let mut revisions = Vec::with_capacity(entries.len());
        let mut ids = HashMap::new();
        let mut revision_tags: Vec<(String, usize)> = Vec::new();
        for (index, entry) in entries.into_iter().enumerate() {
            let id = entry.id.trim().to_owned();
            let what = format!("revision {:?}", entry.id);
            ensure!(!id.is_empty(), "Revision {} has an empty id", index + 1);
            ensure!(
                id == entry.id
                    && !id.starts_with('-')
                    && !id.chars().any(char::is_control)
                    && id != HEAD
                    && !is_root_base(&id),
                "{what}: an id must not be HEAD or (root), start with -, or hold whitespace at \
                 its ends or control characters"
            );
            let dir = entry.dir.as_deref().map(|dir| resolve(dir, &file_dir));
            if dirs_mode && dir.is_none() {
                ensure!(
                    id != "." && id != ".." && !id.contains('/') && !id.contains('\\'),
                    "{what}: the id names its folder, so it can't be . or .. or hold a slash; \
                     give the revision a dir"
                );
            }
            let files = match entry.files {
                None => {
                    ensure!(
                        dirs_mode,
                        "{what}: files is required when file content comes from a read command"
                    );
                    None
                }
                Some(files) => {
                    let mut changes = Vec::with_capacity(files.len());
                    for file in files {
                        check_relative_path(&file.path, &what)?;
                        let status = parse_status(file.status.as_deref(), &what)?;
                        let old_path = match (status, file.old_path) {
                            ('R' | 'C', Some(old)) => {
                                check_relative_path(&old, &what)?;
                                old
                            }
                            ('R' | 'C', None) => {
                                bail!(
                                    "{what}: {} is renamed or copied but has no old_path",
                                    file.path
                                )
                            }
                            (_, Some(old)) if old != file.path => bail!(
                                "{what}: old_path is only for renamed or copied files ({})",
                                file.path
                            ),
                            _ => file.path.clone(),
                        };
                        changes.push(FileChange {
                            status,
                            path: file.path,
                            old_path,
                        });
                    }
                    Some(changes)
                }
            };
            if ids.insert(id.clone(), index).is_some() {
                bail!("{what} is listed twice");
            }
            for tag in entry.tags {
                revision_tags.push((tag, index));
            }
            let (subject, body) = match entry.message.split_once('\n') {
                Some((subject, body)) => (subject.trim_end().to_owned(), body.trim().to_owned()),
                None => (entry.message.trim_end().to_owned(), String::new()),
            };
            revisions.push(Revision {
                id,
                author: entry.author,
                subject,
                body,
                files,
                dir,
            });
        }
        ensure!(
            !revisions.is_empty(),
            "The revisions file {} lists no revisions",
            path.display()
        );
        for (name, id) in tags {
            let index = *ids.get(&id).ok_or_else(|| {
                anyhow!("Tag {name:?} names revision {id:?}, which is not listed")
            })?;
            revision_tags.push((name, index));
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for (name, index) in &revision_tags {
            ensure!(
                !name.trim().is_empty() && name.trim() == name,
                "Tag {name:?} is empty or has whitespace at its ends"
            );
            if let Some(other) = seen.insert(name, *index) {
                ensure!(
                    other == *index,
                    "Tag {name:?} names two revisions: {:?} and {:?}",
                    revisions[other].id,
                    revisions[*index].id
                );
            }
        }
        // Order tags by revision, keeping the listed order within one revision.
        revision_tags.sort_by_key(|(_, index)| *index);
        revision_tags.dedup();
        Ok(SuppliedHistory {
            revisions,
            ids,
            tags: revision_tags,
            content,
            cwd: cwd.to_path_buf(),
            files_read: Mutex::new(HashMap::new()),
            computed_changes: Mutex::new(HashMap::new()),
        })
    }

    /// The revision a name means: `HEAD`, a revision id, a tag, or a unique id prefix of at
    /// least four characters.
    pub fn resolve(&self, name: &str) -> Result<usize> {
        let name = name.trim();
        if name == HEAD {
            return Ok(self.revisions.len() - 1);
        }
        if let Some(index) = self.ids.get(name) {
            return Ok(*index);
        }
        if let Some((_, index)) = self.tags.iter().find(|(tag, _)| tag == name) {
            return Ok(*index);
        }
        if name.chars().count() >= 4 {
            let mut matches = self
                .revisions
                .iter()
                .enumerate()
                .filter(|(_, r)| r.id.starts_with(name));
            if let Some((index, _)) = matches.next() {
                ensure!(
                    matches.next().is_none(),
                    "{name:?} is the start of more than one supplied revision id"
                );
                return Ok(index);
            }
        }
        bail!("{name:?} is not a revision id or tag in the supplied revisions")
    }

    /// The revision indexes of `base..head`: after `base` (from the first revision with the
    /// root base) up to and including `head`.
    fn range(&self, base: &str, head: &str) -> Result<std::ops::Range<usize>> {
        let head_index = self.resolve(head)?;
        let start = if is_root_base(base) {
            0
        } else {
            let base_index = self.resolve(base)?;
            ensure!(
                base_index <= head_index,
                "The base {base} comes after the head {head} in the supplied revisions"
            );
            base_index + 1
        };
        Ok(start..head_index + 1)
    }

    pub fn latest_tag(&self, head: &str) -> Option<String> {
        let head = self.resolve(head).ok()?;
        self.tags
            .iter()
            .rev()
            .find(|(_, index)| *index <= head)
            .map(|(name, _)| name.clone())
    }

    /// The folder holding a revision's files, in folder mode.
    fn dir(&self, index: usize) -> Option<PathBuf> {
        let ContentSource::Dirs(root) = &self.content else {
            return None;
        };
        let revision = &self.revisions[index];
        Some(
            revision
                .dir
                .clone()
                .unwrap_or_else(|| root.join(&revision.id)),
        )
    }

    /// A file at a revision: `None` when it doesn't exist there (folder mode only; a read
    /// command that fails is an error). Reads are cached.
    fn read(&self, index: usize, path: &str) -> Result<FileContent> {
        check_relative_path(path, "read")?;
        let key = (index, path.to_owned());
        if let Some(cached) = self.files_read.lock().expect("cache lock").get(&key) {
            return Ok(cached.clone());
        }
        let rev = &self.revisions[index].id;
        let content = match &self.content {
            ContentSource::Dirs(_) => {
                let file = self.dir(index).expect("folder mode").join(path);
                match std::fs::read(&file) {
                    Ok(bytes) => Some(Arc::new(bytes)),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => {
                        return Err(error)
                            .with_context(|| format!("Could not read {}", file.display()))
                    }
                }
            }
            ContentSource::Command(command) => {
                let argv = command.argv_for(rev, path);
                let output = Command::new(&argv[0])
                    .args(&argv[1..])
                    .current_dir(&self.cwd)
                    .stdin(Stdio::null())
                    .output()
                    .with_context(|| format!("Could not run the read command {:?}", argv[0]))?;
                if !output.status.success() {
                    bail!(
                        "The read command failed for {path} at revision {rev} ({}): {}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr).trim()
                    );
                }
                Some(Arc::new(output.stdout))
            }
        };
        self.files_read
            .lock()
            .expect("cache lock")
            .insert(key, content.clone());
        Ok(content)
    }

    /// A side of a change that must exist.
    fn read_present(&self, index: usize, path: &str) -> Result<Arc<Vec<u8>>> {
        self.read(index, path)?.ok_or_else(|| {
            let where_ = self
                .dir(index)
                .map(|dir| format!(" ({} does not exist)", dir.join(path).display()))
                .unwrap_or_default();
            anyhow!(
                "Revision {} lists {path} as changed, but the file is not there{where_}",
                self.revisions[index].id
            )
        })
    }

    /// The files a revision changed: as listed, or found by comparing its folder with the
    /// previous revision's.
    fn changes(&self, index: usize) -> Result<Arc<Vec<FileChange>>> {
        if let Some(files) = &self.revisions[index].files {
            return Ok(Arc::new(files.clone()));
        }
        if let Some(cached) = self
            .computed_changes
            .lock()
            .expect("cache lock")
            .get(&index)
        {
            return Ok(cached.clone());
        }
        let new_dir = self.dir(index).expect("folder mode");
        ensure!(
            new_dir.is_dir(),
            "The folder of revision {} does not exist: {}",
            self.revisions[index].id,
            new_dir.display()
        );
        let new_files = list_files(&new_dir)?;
        let old_files = match index.checked_sub(1) {
            Some(previous) => list_files(&self.dir(previous).expect("folder mode"))?,
            None => Vec::new(),
        };
        let mut changes = Vec::new();
        for path in &old_files {
            if new_files.binary_search(path).is_err() {
                changes.push(FileChange {
                    status: 'D',
                    path: path.clone(),
                    old_path: path.clone(),
                });
            }
        }
        for path in &new_files {
            let status = if old_files.binary_search(path).is_ok() {
                let (old, new) = (self.read(index - 1, path)?, self.read(index, path)?);
                if old == new {
                    continue;
                }
                'M'
            } else {
                'A'
            };
            changes.push(FileChange {
                status,
                path: path.clone(),
                old_path: path.clone(),
            });
        }
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        let changes = Arc::new(changes);
        self.computed_changes
            .lock()
            .expect("cache lock")
            .insert(index, changes.clone());
        Ok(changes)
    }

    /// The commits of `base..head`, oldest first, with git-style patches for each file.
    pub fn collect_commits(&self, base: &str, head: &str) -> Result<Vec<Commit>> {
        let range = self.range(base, head)?;
        let mut commits = Vec::with_capacity(range.len());
        for index in range {
            let revision = &self.revisions[index];
            let previous = index.checked_sub(1);
            let mut files = Vec::new();
            for change in self.changes(index)?.iter() {
                let old = match (change.status, previous) {
                    ('A', _) | (_, None) => None,
                    (_, Some(previous)) => Some(self.read_present(previous, &change.old_path)?),
                };
                let new = match change.status {
                    'D' => None,
                    _ => Some(self.read_present(index, &change.path)?),
                };
                files.push(ChangedFile {
                    path: change.path.clone(),
                    status: change.status_word().to_owned(),
                    patch: git_style_patch(
                        change,
                        old.as_deref().map(Vec::as_slice),
                        new.as_deref().map(Vec::as_slice),
                    ),
                });
            }
            commits.push(Commit {
                sha: revision.id.clone(),
                message: revision.subject.clone(),
                body: revision.body.clone(),
                author: revision.author.clone(),
                parent_sha: previous.map(|p| self.revisions[p].id.clone()),
                files,
                ..Commit::default()
            });
        }
        Ok(commits)
    }
}

/// Every file under `dir`, as sorted `/`-separated relative paths. Version-control folders
/// (`.git`, `.hg`, `.svn`) are left out.
fn list_files(dir: &Path) -> Result<Vec<String>> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
        for entry in
            std::fs::read_dir(dir).with_context(|| format!("Could not list {}", dir.display()))?
        {
            let entry = entry?;
            let name = entry.file_name();
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                if matches!(name.to_str(), Some(".git" | ".hg" | ".svn")) {
                    continue;
                }
                walk(root, &entry.path(), out)?;
            } else if file_type.is_file() {
                let relative = entry.path();
                let relative = relative.strip_prefix(root).unwrap_or(&relative);
                let parts: Vec<String> = relative
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.push(parts.join("/"));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    files.sort();
    Ok(files)
}

/// A patch for one file in the shape `git show --patch-with-raw` prints, so the `git` diff
/// engine, commit intents and model evidence read supplied revisions as they read git's.
/// (There is no `index` line, since supplied revisions have no blob ids.)
pub fn git_style_patch(change: &FileChange, old: Option<&[u8]>, new: Option<&[u8]>) -> String {
    let (old_path, new_path) = (&change.old_path, &change.path);
    let mut out = vec![format!("diff --git a/{old_path} b/{new_path}")];
    match change.status {
        'A' => out.push("new file mode 100644".into()),
        'D' => out.push("deleted file mode 100644".into()),
        'R' => {
            out.push(format!("rename from {old_path}"));
            out.push(format!("rename to {new_path}"));
        }
        'C' => {
            out.push(format!("copy from {old_path}"));
            out.push(format!("copy to {new_path}"));
        }
        _ => {}
    }
    let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
    let from = if change.status == 'A' {
        "/dev/null".to_owned()
    } else {
        format!("a/{old_path}")
    };
    let to = if change.status == 'D' {
        "/dev/null".to_owned()
    } else {
        format!("b/{new_path}")
    };
    let text = |bytes: &[u8]| -> Option<String> {
        if bytes.contains(&0) {
            None
        } else {
            String::from_utf8(bytes.to_vec()).ok()
        }
    };
    match (text(old), text(new)) {
        (Some(old), Some(new)) => {
            let hunks = unified_hunks(&old, &new);
            if !hunks.is_empty() {
                out.push(format!("--- {from}"));
                out.push(format!("+++ {to}"));
                out.push(hunks);
            }
        }
        _ => {
            if old != new {
                out.push(format!("Binary files {from} and {to} differ"));
            }
        }
    }
    out.join("\n").trim().to_owned()
}

/// Unified diff hunks with three lines of context, headed as git heads them: `@@ -a,b +c,d @@`
/// and, after it, the nearest line above the hunk that starts with a letter, `_` or `$` (git's
/// default function-name heuristic).
fn unified_hunks(old: &str, new: &str) -> String {
    let patch = diffy::DiffOptions::new().create_patch(old, new);
    let old_lines: Vec<&str> = old.lines().collect();
    let mut out = String::new();
    for hunk in patch.hunks() {
        let (old_range, new_range) = (hunk.old_range(), hunk.new_range());
        let range = |start: usize, len: usize| match len {
            1 => format!("{start}"),
            // git starts an empty range at the line before it.
            0 => format!("{},0", start.saturating_sub(1)),
            _ => format!("{start},{len}"),
        };
        let mut header = format!(
            "@@ -{} +{} @@",
            range(old_range.start(), old_range.len()),
            range(new_range.start(), new_range.len())
        );
        let first = old_range.start().saturating_sub(1).min(old_lines.len());
        if let Some(context) = old_lines[..first].iter().rev().find(|line| {
            line.chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
        }) {
            let context = context.trim_end();
            let mut end = context.len().min(80);
            while !context.is_char_boundary(end) {
                end -= 1;
            }
            header.push(' ');
            header.push_str(&context[..end]);
        }
        out.push_str(&header);
        out.push('\n');
        for line in hunk.lines() {
            let (prefix, content) = match line {
                diffy::Line::Context(content) => (' ', *content),
                diffy::Line::Delete(content) => ('-', *content),
                diffy::Line::Insert(content) => ('+', *content),
            };
            out.push(prefix);
            match content.strip_suffix('\n') {
                Some(content) => {
                    out.push_str(content);
                    out.push('\n');
                }
                None => {
                    out.push_str(content);
                    out.push_str("\n\\ No newline at end of file\n");
                }
            }
        }
    }
    out.trim_end_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines_split_with_shell_quoting() {
        assert_eq!(
            split_command_line(r#"hg cat -r {rev} -- {path}"#).unwrap(),
            ["hg", "cat", "-r", "{rev}", "--", "{path}"]
        );
        assert_eq!(
            split_command_line(r#"'my tool' "a b" c\ d "x\"y" 'it''s' """#).unwrap(),
            ["my tool", "a b", "c d", "x\"y", "its", ""]
        );
        assert!(split_command_line("tool 'open").is_err());
        assert!(split_command_line("tool \"open").is_err());
        // Nothing but quoting: no variables, globs or command substitution.
        assert_eq!(
            split_command_line("echo $HOME * `id` ; rm").unwrap(),
            ["echo", "$HOME", "*", "`id`", ";", "rm"]
        );
    }

    #[test]
    fn placeholders_stay_inside_their_argument() {
        let command = ReadCommand::parse("hg cat -r{rev} -- {path}").unwrap();
        let argv = command.argv_for("abc; rm -rf /", "a b/$(id) {rev}.txt");
        assert_eq!(
            argv,
            ["hg", "cat", "-rabc; rm -rf /", "--", "a b/$(id) {rev}.txt"]
        );
        assert!(ReadCommand::parse("cat {path}").is_err(), "needs {{rev}}");
        assert!(ReadCommand::parse("show {rev}").is_err(), "needs {{path}}");
        assert!(
            ReadCommand::parse("{rev} {path}").is_err(),
            "program placeholder"
        );
        assert!(ReadCommand::parse("").is_err());
        assert_eq!(substitute("{x}{rev}{", "r", "p"), "{x}r{");
    }

    #[test]
    fn paths_must_stay_inside_the_revision() {
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "a/./b", "a\\b"] {
            assert!(check_relative_path(bad, "t").is_err(), "{bad:?}");
        }
        check_relative_path("src/a b.py", "t").unwrap();
    }

    /// Generated patches match `git diff` hunk for hunk.
    #[test]
    fn patches_match_git() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        git(&["init", "-q"]);
        let cases = [
            ("", "a\nb\n"),
            ("a\nb\n", ""),
            ("a\nb\nc\n", "a\nB\nc\n"),
            (
                "def f():\n    x = 1\n    y = 2\n    z = 3\n    w = 4\n    v = 5\n    u = 6\n",
                "def f():\n    x = 1\n    y = 2\n    z = 3\n    w = 4\n    v = 50\n    u = 6\n",
            ),
            ("one\ntwo", "one\ntwo\nthree\n"),
            (
                "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n",
                "1\n2\nx\n4\n5\n6\n7\n8\n9\n10\ny\n12\n",
            ),
        ];
        for (old, new) in cases {
            std::fs::write(dir.path().join("old"), old).unwrap();
            std::fs::write(dir.path().join("new"), new).unwrap();
            let expected = Command::new("git")
                .args(["diff", "--no-index", "--no-color", "old", "new"])
                .current_dir(dir.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap();
            let expected = String::from_utf8(expected.stdout).unwrap();
            let expected: Vec<&str> = expected
                .lines()
                .skip_while(|line| !line.starts_with("@@"))
                .collect();
            let ours = unified_hunks(old, new);
            assert_eq!(
                ours.lines().collect::<Vec<_>>(),
                expected,
                "{old:?} -> {new:?}"
            );
        }
    }

    #[test]
    fn patch_headers_follow_git() {
        let change = |status, old: &str, path: &str| FileChange {
            status,
            path: path.into(),
            old_path: old.into(),
        };
        let added = git_style_patch(&change('A', "x.py", "x.py"), None, Some(b"a\n"));
        assert_eq!(
            added,
            "diff --git a/x.py b/x.py\nnew file mode 100644\n--- /dev/null\n+++ b/x.py\n@@ -0,0 +1 @@\n+a"
        );
        let removed = git_style_patch(&change('D', "x.py", "x.py"), Some(b"a\n"), None);
        assert!(removed
            .contains("deleted file mode 100644\n--- a/x.py\n+++ /dev/null\n@@ -1 +0,0 @@\n-a"));
        let renamed = git_style_patch(&change('R', "o.py", "n.py"), Some(b"a\n"), Some(b"a\n"));
        assert_eq!(
            renamed,
            "diff --git a/o.py b/n.py\nrename from o.py\nrename to n.py"
        );
        let binary = git_style_patch(&change('M', "i.png", "i.png"), Some(b"\0a"), Some(b"\0b"));
        assert!(binary.ends_with("Binary files a/i.png and b/i.png differ"));
    }
}
