//! The IntentumDiff engine, linked in-process through its supported Rust API
//! (`intentumdiff_rust_core::api::review_sources`). No Python is involved.
//!
//! For every commit the engine reviews `parent..sha` file by file: the changed paths come from
//! `git diff --raw`, both blob versions are read with one `git cat-file --batch`, and each file
//! is reviewed in parallel. Files the engine cannot review are recorded with the engine's
//! reason instead of failing the commit. Digests are cached per commit.

use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

use crate::git::Git;
#[cfg(feature = "intentumdiff")]
use crate::git::RawChange;
use crate::history::History;
use crate::models::Commit;
use crate::semantic::{
    cache_from_env, CommitSemantics, SemanticCache, UnreviewedFile, MAX_REASON_CHARS,
};
#[cfg(feature = "intentumdiff")]
use crate::semantic::{digest_file_diff, truncate_chars};

/// The engine revision this build links (pinned in Cargo.toml).
pub const ENGINE_REVISION: &str = "05bbdab9445f88996754cc39d41a43ac5186af0f";

pub fn engine_version() -> String {
    format!("intentumdiff-core@{}", &ENGINE_REVISION[..12])
}

pub const WASM_DIR_HINT: &str = "Set VERLATO_INTENTUMDIFF_WASM_DIR (or INTENTUMDIFF_WASM_DIR) to a directory containing \
     parser_manifest.json and the parser .wasm components, or place a `wasm/` directory next to the verlato \
     executable. `scripts/fetch_intentumdiff_parsers.sh` downloads the pinned parser bundle. To use legacy \
     text-patch evidence instead, set diff_engine to \"git\" (VERLATO_DIFF_ENGINE=git).";

/// Locate the IntentumDiff parser bundle (`parser_manifest.json` + `*.wasm`).
pub fn resolve_wasm_dir() -> Result<PathBuf> {
    let has_manifest = |dir: &Path| dir.join("parser_manifest.json").is_file();
    let mut searched = Vec::new();
    for var in ["VERLATO_INTENTUMDIFF_WASM_DIR", "INTENTUMDIFF_WASM_DIR"] {
        if let Ok(dir) = std::env::var(var) {
            if !dir.is_empty() {
                let dir = PathBuf::from(dir);
                if has_manifest(&dir) {
                    return Ok(dir);
                }
                bail!(
                    "{var}={} has no parser_manifest.json. {WASM_DIR_HINT}",
                    dir.display()
                );
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            for candidate in [
                bin_dir.join("wasm"),
                bin_dir.join("../share/verlato/wasm"),
                bin_dir.join("../../wasm"),
            ] {
                if has_manifest(&candidate) {
                    return Ok(candidate);
                }
                searched.push(candidate.display().to_string());
            }
        }
    }
    bail!(
        "Verlato is powered by the IntentumDiff semantic engine, but its parser bundle was not found (searched: {}). {WASM_DIR_HINT}",
        searched.join(", ")
    )
}

pub fn engine_linked() -> bool {
    cfg!(feature = "intentumdiff")
}

pub struct Engine {
    /// Where revisions' changes and file contents are read from.
    history: History,
    repo_root: PathBuf,
    #[cfg_attr(not(feature = "intentumdiff"), allow(dead_code))]
    wasm_dir: PathBuf,
    cache: Option<SemanticCache>,
    parallelism: usize,
    options: EngineOptions,
    /// The parser bundle's fingerprint, part of every cache key (computed on first use).
    bundle: std::sync::OnceLock<String>,
    /// Per-language semver rulesets (`semver_rules`, issue #24), applied to every reviewed
    /// file whose language has one.
    rules: crate::rules::SemverRules,
}

/// Engine settings beyond the cache and parallelism (`verlato.json`, overridden by environment).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EngineOptions {
    /// Commit-wide cross-file move/rename detection (`semantic_cross_file`,
    /// `VERLATO_SEMANTIC_CROSS_FILE`).
    pub cross_file: bool,
    /// Raised size limit for very large files, in tree nodes (`semantic_max_nodes`,
    /// `VERLATO_SEMANTIC_MAX_NODES`); `None` keeps the engine's defaults.
    pub max_nodes: Option<usize>,
}

impl EngineOptions {
    /// Apply the environment overrides to the configured values.
    pub fn resolve(cross_file: bool, max_nodes: Option<usize>) -> EngineOptions {
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let cross_file = env("VERLATO_SEMANTIC_CROSS_FILE")
            .map(|v| {
                matches!(
                    v.trim().to_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
            .unwrap_or(cross_file);
        let max_nodes = match env("VERLATO_SEMANTIC_MAX_NODES") {
            Some(v) => v.trim().parse::<usize>().ok().filter(|n| *n > 0),
            None => max_nodes,
        };
        EngineOptions {
            cross_file,
            max_nodes,
        }
    }
}

/// What reviewing one commit range produced.
#[cfg_attr(not(feature = "intentumdiff"), allow(dead_code))]
#[derive(Default)]
struct RangeReview {
    files: Vec<crate::semantic::FileSemantics>,
    unreviewed: Vec<UnreviewedFile>,
    cross_file: Vec<serde_json::Value>,
    cross_file_error: Option<String>,
}

/// Engine bytes allowed per tree node when `max_nodes` is raised: the serialized tree takes
/// roughly 170 bytes per node, so the byte limits must grow with the node limit.
#[cfg(feature = "intentumdiff")]
const BYTES_PER_NODE: usize = 512;
/// Languages left out of the cross-file symbol index.
#[cfg(feature = "intentumdiff")]
const NON_CODE_LANGUAGES: &[&str] = &[
    "markdown",
    "mdx",
    "asciidoc",
    "latex",
    "json",
    "yaml",
    "toml",
    "ini",
    "xml",
    "html",
    "css",
    "scss",
    "text",
    "plaintext",
    "po",
    "gitignore",
    "csv",
    "generic",
];
/// The engine's default byte limits (16 MiB); raised limits never go below them.
#[cfg(feature = "intentumdiff")]
const DEFAULT_ENGINE_BYTE_LIMIT: usize = 16 * 1024 * 1024;

pub type Progress<'a> = &'a (dyn Fn(usize, usize, &str) + Sync);

impl Engine {
    /// Build the engine for a repository, failing with an actionable message when it is not
    /// linked into this build or its parser bundle is missing.
    pub fn new(
        repo: &Path,
        cache_path: &str,
        parallelism: Option<usize>,
        options: EngineOptions,
    ) -> Result<Engine> {
        if !engine_linked() {
            bail!(
                "This verlato build does not include the IntentumDiff engine (built without the `intentumdiff` \
                 feature). Rebuild with default features, or set diff_engine to \"git\"."
            );
        }
        let wasm_dir = resolve_wasm_dir()?;
        let git = Git::new(repo);
        let repo_root = git
            .run(&["rev-parse", "--show-toplevel"])
            .map(|p| PathBuf::from(p.trim()))
            .unwrap_or_else(|_| repo.to_path_buf());
        Ok(Engine {
            history: History::Git(git),
            repo_root,
            wasm_dir,
            cache: cache_from_env(cache_path),
            parallelism: resolve_parallelism(parallelism),
            options,
            bundle: std::sync::OnceLock::new(),
            rules: crate::rules::SemverRules::off(),
        })
    }

    /// Read revisions from `history` instead of the repository's git. A supplied history's
    /// revision ids are not content addresses (a Mercurial local revision number or a snapshot
    /// name can come back with other content), so its digests are not cached.
    pub fn with_history(mut self, history: History) -> Self {
        if !history.is_git() {
            self.cache = None;
        }
        self.history = history;
        self
    }

    /// Apply these semver rulesets to the files the engine reviews.
    pub fn with_rules(mut self, rules: crate::rules::SemverRules) -> Self {
        self.rules = rules;
        self
    }

    /// Digests depend on everything that changes what is reviewed: the engine build, the parser
    /// bundle (which files have a parser, node labels, which nodes are definitions) and the
    /// options. All of it is in the key, so a cached digest is only reused when it is still right.
    fn cache_key(&self, parent: Option<&str>, sha: &str) -> String {
        let bundle = self
            .bundle
            .get_or_init(|| bundle_fingerprint(&self.wasm_dir));
        let mut scope = format!("#p{bundle}");
        if self.options.cross_file {
            scope.push_str("+xf");
        }
        if let Some(nodes) = self.options.max_nodes {
            scope.push_str(&format!("+n{nodes}"));
        }
        // Rule findings are stored in the digests: changed rules must re-review.
        if self.rules.any() {
            scope.push_str(&format!("+r{}", self.rules.fingerprint()));
        }
        format!(
            "{}..{sha}@{}{scope}",
            parent.unwrap_or("root"),
            engine_version()
        )
    }

    /// Attach a digest to every commit (cached commits are not re-reviewed).
    pub fn annotate(&self, commits: &mut [Commit], progress: Progress<'_>) {
        use rayon::prelude::*;
        let total = commits.len();
        let done = std::sync::atomic::AtomicUsize::new(0);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(self.parallelism)
            .build();
        let work = |commit: &mut Commit| {
            let key = self.cache_key(commit.parent_sha.as_deref(), &commit.sha);
            let digest = match self.cache.as_ref().and_then(|c| c.get(&key)) {
                Some(cached) => cached,
                None => {
                    let digest = self.review_commit(commit);
                    if let (Some(cache), None) = (&self.cache, &digest.error) {
                        cache.put(&key, &digest);
                    }
                    digest
                }
            };
            commit.semantics = Some(digest);
            let current = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            progress(current, total, &commit.sha);
        };
        match pool {
            Ok(pool) => pool.install(|| commits.par_iter_mut().for_each(work)),
            Err(_) => commits.iter_mut().for_each(work),
        }
        if let Some(cache) = &self.cache {
            cache.flush();
        }
    }

    pub fn review_commit(&self, commit: &Commit) -> CommitSemantics {
        let mut digest =
            CommitSemantics::new(&commit.sha, commit.parent_sha.as_deref(), &engine_version());
        // The root commit is compared with the empty tree: every file it holds is an addition.
        match self.review_range(commit.parent_sha.as_deref(), &commit.sha) {
            Ok(review) => {
                digest.files = review.files;
                digest.unreviewed = review.unreviewed;
                digest.cross_file = review.cross_file;
                digest.cross_file_error = review.cross_file_error;
            }
            Err(error) => {
                digest.error = Some(error.to_string().chars().take(MAX_REASON_CHARS).collect())
            }
        }
        digest
    }

    #[cfg(not(feature = "intentumdiff"))]
    fn review_range(&self, _parent: Option<&str>, _sha: &str) -> Result<RangeReview> {
        bail!("IntentumDiff engine not linked")
    }

    #[cfg(feature = "intentumdiff")]
    fn review_range(&self, parent: Option<&str>, sha: &str) -> Result<RangeReview> {
        use intentumdiff_rust_core::api::review_sources;
        use rayon::prelude::*;

        let changes: Vec<RawChange> = self.history.raw_changes(parent, sha)?;
        let blobs = self.history.read_change_sides(parent, sha, &changes)?;
        let options = self.review_options();

        enum Outcome {
            Reviewed(Box<crate::semantic::FileSemantics>),
            Unreviewed(UnreviewedFile),
            Skipped,
        }
        // The text sources of every reviewable change, for the cross-file index.
        let sources: Vec<Option<(String, String)>> = changes
            .iter()
            .enumerate()
            .map(|(index, change)| {
                let text = |blob: &Option<Vec<u8>>, present: bool| -> Option<String> {
                    if !present {
                        return Some(String::new());
                    }
                    let bytes = blob.as_ref()?;
                    if bytes.contains(&0) {
                        return None;
                    }
                    String::from_utf8(bytes.clone()).ok()
                };
                let (old_present, new_present) = (change.status != 'A', change.status != 'D');
                Some((
                    text(&blobs[index * 2], old_present)?,
                    text(&blobs[index * 2 + 1], new_present)?,
                ))
            })
            .collect();
        let outcomes: Vec<Outcome> = changes
            .par_iter()
            .enumerate()
            .map(|(index, change)| {
                // Binary blobs and gitlinks are not text sources; the engine skips them too.
                let Some((old, new)) = &sources[index] else {
                    return Outcome::Skipped;
                };
                let new_present = change.status != 'D';
                let filename = if new_present {
                    &change.new_path
                } else {
                    &change.old_path
                };
                let lifecycle = match change.status {
                    'A' => "added",
                    'D' => "deleted",
                    _ => "modified",
                };
                let reviewed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    review_sources(
                        &self.repo_root,
                        &self.wasm_dir,
                        filename,
                        old,
                        new,
                        &options,
                    )
                }));
                match reviewed {
                    // The engine could not explain this file's change (core #252): never report
                    // it as a clean review.
                    Ok(Ok(review)) if review.completeness.as_deref() == Some("incomplete") => {
                        Outcome::Unreviewed(UnreviewedFile {
                            path: filename.clone(),
                            kind: "incomplete".into(),
                            reason: truncate_chars(
                                review
                                    .incomplete
                                    .as_ref()
                                    .map(|i| i.message.as_str())
                                    .unwrap_or("IntentumDiff could not explain this change"),
                                MAX_REASON_CHARS,
                            ),
                        })
                    }
                    Ok(Ok(review)) => match serde_json::to_value(&review) {
                        Ok(value) => {
                            let mut file = digest_file_diff(
                                &value,
                                filename,
                                &change.old_path,
                                Some(lifecycle),
                                Some((old, new)),
                            );
                            self.apply_rules(&mut file, change, old, new);
                            Outcome::Reviewed(Box::new(file))
                        }
                        Err(error) => Outcome::Unreviewed(UnreviewedFile {
                            path: filename.clone(),
                            kind: "pipeline_error".into(),
                            reason: truncate_chars(&error.to_string(), MAX_REASON_CHARS),
                        }),
                    },
                    Ok(Err(error)) => Outcome::Unreviewed(UnreviewedFile {
                        path: filename.clone(),
                        kind: unreviewed_kind(&error).into(),
                        reason: truncate_chars(&error.to_string(), MAX_REASON_CHARS),
                    }),
                    Err(_) => Outcome::Unreviewed(UnreviewedFile {
                        path: filename.clone(),
                        kind: "pipeline_error".into(),
                        reason: "IntentumDiff engine panicked while reviewing this file".into(),
                    }),
                }
            })
            .collect();
        let mut files = Vec::new();
        let mut unreviewed = Vec::new();
        for outcome in outcomes {
            match outcome {
                Outcome::Reviewed(file) => files.push(*file),
                Outcome::Unreviewed(file) => unreviewed.push(file),
                Outcome::Skipped => {}
            }
        }
        let mut review = RangeReview {
            files,
            unreviewed,
            ..RangeReview::default()
        };
        if self.options.cross_file {
            self.attach_cross_file(&changes, &sources, &mut review);
        }
        Ok(review)
    }

    /// Apply the file language's semver ruleset, comparing the definitions of both revisions
    /// as the bundle's parser reads them. A revision that cannot be parsed leaves the engine's
    /// symbols to go on.
    #[cfg(feature = "intentumdiff")]
    fn apply_rules(
        &self,
        file: &mut crate::semantic::FileSemantics,
        change: &RawChange,
        old: &str,
        new: &str,
    ) {
        let Some(ruleset) = self.rules.for_language(&file.language) else {
            return;
        };
        let config = serde_json::to_string(&self.review_options()).unwrap_or_else(|_| "{}".into());
        let wasm_dir = self.wasm_dir.to_string_lossy().into_owned();
        // A missing side (an added or deleted file) is the empty tree of the language.
        let parse = |path: &str, content: &str| -> Option<serde_json::Value> {
            let parsed = std::panic::catch_unwind(|| {
                intentumdiff_rust_core::parse_to_tree(path, content, &config, &wasm_dir)
            })
            .ok()?
            .ok()?;
            let mut parsed: serde_json::Value = serde_json::from_str(&parsed).ok()?;
            Some(parsed["tree"].take()).filter(|t| t.is_object())
        };
        let path = file.path.clone();
        let old_path = if change.old_path.is_empty() {
            path.clone()
        } else {
            change.old_path.clone()
        };
        let old_content = if change.status == 'A' { "" } else { old };
        let new_content = if change.status == 'D' { "" } else { new };
        match (parse(&old_path, old_content), parse(&path, new_content)) {
            (Some(old_tree), Some(new_tree)) => crate::rules::apply(
                ruleset,
                file,
                Some((&old_tree, old_content, &new_tree, new_content)),
            ),
            _ => crate::rules::apply(ruleset, file, None),
        }
    }

    #[cfg(feature = "intentumdiff")]
    fn review_options(&self) -> intentumdiff_rust_core::api::ReviewOptions {
        let mut options = intentumdiff_rust_core::api::ReviewOptions::default();
        if let Some(nodes) = self.options.max_nodes {
            // A larger tree also needs room in the parser-output and tree byte limits.
            let bytes = nodes
                .saturating_mul(BYTES_PER_NODE)
                .max(DEFAULT_ENGINE_BYTE_LIMIT);
            options.max_nodes = Some(nodes);
            options
                .settings
                .insert("max_cst_bytes".into(), serde_json::json!(bytes));
            options
                .settings
                .insert("max_plugin_output_bytes".into(), serde_json::json!(bytes));
        }
        options
    }

    /// Commit-wide cross-file analysis (symbols moved or renamed between files). Each changed
    /// file's sides are parsed with the engine's parsers and handed to its commit index, which
    /// keeps going when a file can't be indexed and reports that file instead (core #298).
    #[cfg(feature = "intentumdiff")]
    fn attach_cross_file(
        &self,
        changes: &[RawChange],
        sources: &[Option<(String, String)>],
        review: &mut RangeReview,
    ) {
        use intentumdiff_rust_core::{c_abi::dispatch, parse_to_tree};
        use rayon::prelude::*;
        use serde_json::{json, Value};

        let config = self.review_options();
        let config = serde_json::to_string(&config).unwrap_or_else(|_| "{}".into());
        let wasm_dir = self.wasm_dir.to_string_lossy().into_owned();
        let files: Vec<Value> = changes
            .par_iter()
            .zip(sources.par_iter())
            .filter_map(|(change, source)| {
                let (old, new) = source.as_ref()?;
                let side = |present: bool, path: &str, content: &str| -> Option<(Value, Value, String)> {
                    if !present {
                        return Some((Value::Null, Value::Null, String::new()));
                    }
                    match parse_to_tree(path, content, &config, &wasm_dir) {
                        Ok(parsed) => {
                            let mut parsed: Value = serde_json::from_str(&parsed).ok()?;
                            let language = parsed["language"].as_str().unwrap_or("").to_owned();
                            Some((parsed["tree"].take(), Value::Null, language))
                        }
                        // Files without a parser take no part in symbol matching.
                        Err(error) if error.contains("no bundled parser") => None,
                        Err(error) => Some((Value::Null, json!(error), String::new())),
                    }
                };
                let (old_tree, old_error, old_language) =
                    side(change.status != 'A', &change.old_path, old)?;
                let (new_tree, new_error, new_language) =
                    side(change.status != 'D', &change.new_path, new)?;
                let language = if new_language.is_empty() { old_language } else { new_language };
                // Like the retired Python implementation, only code takes part in symbol
                // matching: documents, data and tests repeat names without moving them.
                let path = if change.status == 'D' { &change.old_path } else { &change.new_path };
                if NON_CODE_LANGUAGES.contains(&language.to_lowercase().as_str())
                    || crate::vocab::is_test_path(&path.to_lowercase())
                {
                    return None;
                }
                Some(json!({
                    "old_filename": if change.status == 'A' { Value::Null } else { json!(change.old_path) },
                    "new_filename": if change.status == 'D' { Value::Null } else { json!(change.new_path) },
                    "language": language,
                    "old_tree": old_tree,
                    "new_tree": new_tree,
                    "old_error": old_error,
                    "new_error": new_error,
                }))
            })
            .collect();
        if files.is_empty() {
            return;
        }
        let envelope: Value = match std::panic::catch_unwind(|| {
            dispatch(
                "commit_cross_file_index",
                &[json!(Value::Array(files).to_string())],
            )
        }) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or(Value::Null),
            Err(_) => {
                review.cross_file_error =
                    Some("IntentumDiff engine panicked in cross-file analysis".into());
                return;
            }
        };
        if envelope["ok"] != json!(true) {
            let message = envelope["error"]
                .as_str()
                .unwrap_or("cross-file analysis failed");
            review.cross_file_error = Some(truncate_chars(message, MAX_REASON_CHARS));
            return;
        }
        let result = &envelope["result"];
        review.cross_file = result["cross_file_changes"]
            .as_array()
            .map(|changes| {
                changes
                    .iter()
                    .filter_map(crate::semantic::digest_cross_file_change)
                    .take(crate::semantic::MAX_CROSS_FILE)
                    .collect()
            })
            .unwrap_or_default();
        let excluded: Vec<String> = result["index_errors"]
            .as_array()
            .map(|errors| {
                errors
                    .iter()
                    .map(|error| {
                        let file = ["new_filename", "old_filename", "file"]
                            .iter()
                            .find_map(|key| error[*key].as_str().filter(|s| !s.is_empty()))
                            .unwrap_or("?");
                        match error["code"].as_str().or(error["kind"].as_str()) {
                            Some(code) => format!("{file} ({code})"),
                            None => file.to_owned(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !excluded.is_empty() {
            review.cross_file_error = Some(truncate_chars(
                &format!("excluded from cross-file index: {}", excluded.join(", ")),
                MAX_REASON_CHARS,
            ));
        }
    }
}

/// The prefix IntentumDiff gives a parser component's in-band error (`plugin returned error
/// (new): Empty semantic tree`). The C ABI types it as `plugin_parse_error` (core #314); the Rust
/// API returns it as `ReviewError::Unsupported` with this text.
#[cfg(feature = "intentumdiff")]
const PLUGIN_PARSE_ERROR: &str = "plugin returned error (";

/// How an engine error is recorded for an unreviewed file: a file over the engine's size
/// limits is `too_large` (raise `semantic_max_nodes`); a file the parser could not read (usually
/// incomplete or invalid syntax) is `parse_error`; neither is a missing parser.
#[cfg(feature = "intentumdiff")]
fn unreviewed_kind(error: &intentumdiff_rust_core::api::ReviewError) -> &'static str {
    use intentumdiff_rust_core::api::ReviewError;
    let text = error.to_string();
    if text.contains("too large") || text.contains("limit is") {
        return "too_large";
    }
    if text.contains(PLUGIN_PARSE_ERROR) {
        return "parse_error";
    }
    match error {
        ReviewError::Unsupported(_) => "no_parser",
        _ => "pipeline_error",
    }
}

/// Worker threads for uncached commit reviews (`VERLATO_SEMANTIC_PARALLELISM`, default min(4, cpus)).
pub fn resolve_parallelism(configured: Option<usize>) -> usize {
    let env = std::env::var("VERLATO_SEMANTIC_PARALLELISM")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok());
    let value = env.or(configured).filter(|v| *v > 0).unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(4)
    });
    value.clamp(1, 16)
}

/// A short fingerprint of a parser bundle: SHA-256 over `parser_manifest.json` and every `.wasm`
/// in the directory (names and contents, in name order). Any added, removed or rebuilt parser
/// changes it. A missing or unreadable bundle gets a fixed marker, so keys stay stable.
pub fn bundle_fingerprint(dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut names: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.file_name().and_then(|n| n.to_str()) == Some("parser_manifest.json")
                        || p.extension().and_then(|e| e.to_str()) == Some("wasm")
                })
                .collect()
        })
        .unwrap_or_default();
    if names.is_empty() {
        return "none".into();
    }
    names.sort();
    let mut bundle = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    for path in names {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let mut file_hash = Sha256::new();
        if let Ok(mut file) = std::fs::File::open(&path) {
            loop {
                match file.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => file_hash.update(&buffer[..n]),
                }
            }
        }
        bundle.update(name.as_bytes());
        bundle.update([0]);
        bundle.update(file_hash.finalize());
    }
    hex::encode(bundle.finalize())[..12].to_owned()
}

/// `verlato doctor engine` payload.
pub fn engine_info(
    diff_engine: &str,
    cache_path: &str,
    options: EngineOptions,
) -> serde_json::Value {
    let resolved = resolve_wasm_dir();
    let available = diff_engine == "git" || (engine_linked() && resolved.is_ok());
    serde_json::json!({
        "engine": diff_engine,
        "available": available,
        "version": if diff_engine == "git" { serde_json::Value::Null } else { serde_json::json!(engine_version()) },
        "error": if diff_engine == "git" || available {
            serde_json::Value::Null
        } else if !engine_linked() {
            serde_json::json!("This verlato build does not include the IntentumDiff engine.")
        } else {
            serde_json::json!(resolved.as_ref().err().map(|e| e.to_string()))
        },
        "intentumdiff_version": if engine_linked() { serde_json::json!(engine_version()) } else { serde_json::Value::Null },
        "runtime": "rust",
        "parser_bundle_fingerprint": resolved.as_ref().ok().filter(|_| diff_engine != "git").map(|p| bundle_fingerprint(p)),
        "parser_bundle": resolved.ok().map(|p| p.display().to_string()),
        "configured": diff_engine,
        "semantic_cache_path": std::env::var("VERLATO_SEMANTIC_CACHE_PATH").unwrap_or_else(|_| cache_path.to_owned()),
        "semantic_cross_file": options.cross_file,
    })
}

#[cfg(all(test, feature = "intentumdiff"))]
mod tests {
    use super::unreviewed_kind;
    use intentumdiff_rust_core::api::ReviewError;

    #[test]
    fn unreviewed_kinds_name_the_cause() {
        let unsupported = |reason: &str| ReviewError::Unsupported(reason.to_owned());
        // A parser's in-band error (core #314): the parser exists but could not read a side.
        assert_eq!(
            unreviewed_kind(&unsupported(
                "cfg/settings.yaml: plugin returned error (new): Empty semantic tree"
            )),
            "parse_error"
        );
        assert_eq!(
            unreviewed_kind(&unsupported("no parser registered for .xyz")),
            "no_parser"
        );
        assert_eq!(
            unreviewed_kind(&ReviewError::Engine(
                "tree too large: old=210000, new=210001".into()
            )),
            "too_large"
        );
        assert_eq!(
            unreviewed_kind(&ReviewError::Engine("boom".into())),
            "pipeline_error"
        );
    }
}

#[cfg(test)]
mod bundle_tests {
    use super::*;
    use crate::semantic::{CommitSemantics, SemanticCache};

    fn engine(wasm_dir: &Path, cache: &Path) -> Engine {
        Engine {
            history: History::Git(Git::new(Path::new("."))),
            repo_root: PathBuf::from("."),
            wasm_dir: wasm_dir.to_path_buf(),
            cache: Some(SemanticCache::new(Some(cache.to_path_buf()))),
            parallelism: 1,
            options: EngineOptions::default(),
            bundle: std::sync::OnceLock::new(),
            rules: crate::rules::SemverRules::off(),
        }
    }

    /// #24: rule findings are stored in the digests, so the rules in effect are part of the
    /// cache key; without rules the key is unchanged.
    #[test]
    fn semver_rules_are_part_of_the_cache_key() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let off = engine(dir.path(), &cache);
        let plain = off.cache_key(Some("p"), "s");
        assert!(!plain.contains("+r"), "{plain}");

        let defaults = engine(dir.path(), &cache).with_rules(crate::rules::SemverRules::default());
        let with_defaults = defaults.cache_key(Some("p"), "s");
        assert!(with_defaults.starts_with(&plain), "{with_defaults}");
        assert!(with_defaults.contains("+r"), "{with_defaults}");
        assert_eq!(
            engine(dir.path(), &cache)
                .with_rules(crate::rules::SemverRules::default())
                .cache_key(Some("p"), "s"),
            with_defaults
        );

        let edited = crate::rules::SemverRules::from_raw(Some(&serde_json::json!({
            "hcl": {"bumps": {"type_widened": "patch"}}
        })))
        .unwrap();
        let with_edited = engine(dir.path(), &cache)
            .with_rules(edited)
            .cache_key(Some("p"), "s");
        assert_ne!(with_edited, with_defaults);
    }

    #[test]
    fn a_changed_parser_bundle_does_not_reuse_cached_digests() {
        // #22: a parser rebuilt in place (same names) must not serve the digests cached with
        // the old parser.
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("wasm");
        std::fs::create_dir(&bundle).unwrap();
        std::fs::write(
            bundle.join("parser_manifest.json"),
            r#"{"parsers":["mfl"]}"#,
        )
        .unwrap();
        std::fs::write(bundle.join("mfl_parser.wasm"), b"old parser").unwrap();
        let cache_path = dir.path().join("cache.json");

        let before = engine(&bundle, &cache_path);
        let key_before = before.cache_key(Some("p"), "s");
        let digest: CommitSemantics =
            serde_json::from_value(serde_json::json!({"sha": "s", "parent_sha": "p"})).unwrap();
        before.cache.as_ref().unwrap().put(&key_before, &digest);
        before.cache.as_ref().unwrap().flush();
        // An unchanged bundle keeps its key, so cached digests are reused.
        let same = engine(&bundle, &cache_path);
        assert_eq!(same.cache_key(Some("p"), "s"), key_before);
        assert!(same.cache.as_ref().unwrap().get(&key_before).is_some());

        std::fs::write(bundle.join("mfl_parser.wasm"), b"new parser").unwrap();
        let after = engine(&bundle, &cache_path);
        let key_after = after.cache_key(Some("p"), "s");
        assert_ne!(key_after, key_before);
        assert!(after.cache.as_ref().unwrap().get(&key_after).is_none());

        // An added parser and a changed manifest change the fingerprint too.
        let rebuilt = bundle_fingerprint(&bundle);
        std::fs::write(bundle.join("yaml_parser.wasm"), b"yaml").unwrap();
        let added = bundle_fingerprint(&bundle);
        assert_ne!(added, rebuilt);
        std::fs::write(
            bundle.join("parser_manifest.json"),
            r#"{"parsers":["mfl","yaml"]}"#,
        )
        .unwrap();
        assert_ne!(bundle_fingerprint(&bundle), added);
        // Other files in the directory don't matter.
        let now = bundle_fingerprint(&bundle);
        std::fs::write(bundle.join("README.txt"), b"notes").unwrap();
        assert_eq!(bundle_fingerprint(&bundle), now);
        assert_eq!(bundle_fingerprint(&dir.path().join("missing")), "none");
    }
}
