//! Release-note fragments (Changesets/Towncrier style): small Markdown files in
//! `changelog.d/` that override or extend the inferred summary of the change they name, or add
//! a standalone entry.
//!
//! ```text
//! changelog.d/export-csv.md         changelog.d/12.fixed.md   (Towncrier-style name:
//! ---                                Handle empty exports.     PR 12, section "fixed")
//! section: added
//! pr: 12
//! commit: 3f2a9c1
//! breaking: false
//! mode: replace        # or append
//! ---
//! Export a board as CSV.
//! ```

use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Map;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use crate::changelog::FragmentConsume;
use crate::classifier::semver_for_kind;
use crate::models::{ChangeItem, Classification, Content, Evidence, SourceRef};
use crate::vocab::{build_checksum, normalize_change_kind, CHECKSUM_VERSION};

pub const FRAGMENT_SIGNAL: &str = "fragment:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FragmentMode {
    /// The fragment's text is the summary.
    Replace,
    /// The fragment's text follows the inferred summary.
    Append,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fragment {
    /// Path relative to the repository root, with `/` separators.
    pub path: String,
    pub section: Option<String>,
    pub pr: Option<i64>,
    pub commit: Option<String>,
    pub breaking: bool,
    pub mode: FragmentMode,
    pub text: String,
}

const IGNORED: &[&str] = &["readme.md", "template.md"];

/// Parse one fragment file. `path` is reported in errors and recorded on the items it touches.
pub fn parse(path: &str, file_name: &str, source: &str) -> Result<Fragment> {
    let mut fragment = Fragment {
        path: path.to_owned(),
        section: None,
        pr: None,
        commit: None,
        breaking: false,
        mode: FragmentMode::Replace,
        text: String::new(),
    };
    // Towncrier-style names: "<pr>.<section>.md", "<name>.<section>.md", "+<name>.<section>.md".
    let stem = file_name.strip_suffix(".md").unwrap_or(file_name);
    let parts: Vec<&str> = stem.split('.').collect();
    if parts.len() >= 2 {
        if let Some(kind) = normalize_change_kind(parts[parts.len() - 1]) {
            fragment.section = Some(kind.to_owned());
        }
        if let Ok(pr) = parts[0].parse::<i64>() {
            fragment.pr = Some(pr);
        }
    }
    let source = source.replace("\r\n", "\n");
    let body = match source.strip_prefix("---\n") {
        Some(rest) => {
            // `---` right after the opening one is an empty front matter.
            let (front, after) = match rest.strip_prefix("---") {
                Some(after) => ("", after),
                None => {
                    let end = rest.find("\n---").with_context(|| {
                        format!("Invalid fragment {path}: front matter is not closed with \"---\"")
                    })?;
                    (&rest[..end], &rest[end + 4..])
                }
            };
            for line in front.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let (key, value) = line.split_once(':').with_context(|| {
                    format!("Invalid fragment {path}: expected \"key: value\", got {line:?}")
                })?;
                let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
                match key.trim() {
                    "section" | "kind" | "type" => {
                        fragment.section = Some(
                            normalize_change_kind(value)
                                .with_context(|| {
                                    format!("Invalid fragment {path}: unknown section {value:?}")
                                })?
                                .to_owned(),
                        );
                    }
                    "pr" => {
                        let number = value.trim_start_matches('#');
                        fragment.pr = Some(number.parse().with_context(|| {
                            format!("Invalid fragment {path}: pr must be a number, got {value:?}")
                        })?);
                    }
                    "commit" => {
                        let sha = value.to_lowercase();
                        if sha.len() < 7 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                            bail!("Invalid fragment {path}: commit must be a SHA of at least 7 hex digits, got {value:?}");
                        }
                        fragment.commit = Some(sha);
                    }
                    "breaking" => {
                        fragment.breaking = match value.to_lowercase().as_str() {
                            "true" | "yes" => true,
                            "false" | "no" => false,
                            _ => bail!("Invalid fragment {path}: breaking must be true or false, got {value:?}"),
                        };
                    }
                    "mode" => {
                        fragment.mode = match value {
                            "replace" => FragmentMode::Replace,
                            "append" => FragmentMode::Append,
                            _ => bail!("Invalid fragment {path}: mode must be \"replace\" or \"append\", got {value:?}"),
                        };
                    }
                    other => bail!("Invalid fragment {path}: unknown key {other:?} (expected section, pr, commit, breaking or mode)"),
                }
            }
            after.strip_prefix('\n').unwrap_or(after).to_owned()
        }
        None => source,
    };
    // One release-note entry: lines joined, a leading list marker dropped.
    let text = body
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let text = text
        .strip_prefix("- ")
        .or_else(|| text.strip_prefix("* "))
        .unwrap_or(&text)
        .trim()
        .to_owned();
    if text.is_empty() {
        bail!("Invalid fragment {path}: it has no text");
    }
    fragment.text = text;
    Ok(fragment)
}

/// The fragments in `directory` (relative to `root`), sorted by file name. A missing directory
/// has none.
pub fn load(root: &Path, directory: &str) -> Result<Vec<Fragment>> {
    let dir = root.join(directory);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| {
            n.ends_with(".md")
                && !n.starts_with('.')
                && !IGNORED.contains(&n.to_lowercase().as_str())
        })
        .collect();
    names.sort();
    names
        .iter()
        .map(|name| {
            let rel = format!("{}/{name}", directory.trim_end_matches('/'));
            let source = std::fs::read_to_string(dir.join(name))
                .with_context(|| format!("Unable to read fragment {rel}"))?;
            parse(&rel, name, &source)
        })
        .collect()
}

fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?']) {
        text.to_owned()
    } else {
        format!("{text}.")
    }
}

fn set_kind(item: &mut ChangeItem, kind: &str) {
    // A breaking change stays one: a fragment can't file it somewhere it would go unnoticed.
    if item.classification.kind == "breaking" && kind != "breaking" {
        return;
    }
    item.classification.kind = kind.to_owned();
    item.classification.semver = semver_for_kind(kind).into();
}

fn standalone(fragment: &Fragment, base: &str, head: &str) -> ChangeItem {
    let kind = if fragment.breaking {
        "breaking".to_owned()
    } else {
        fragment.section.clone().unwrap_or_else(|| "changed".into())
    };
    let title: String = fragment.text.chars().take(80).collect();
    let commit_shas: Vec<String> = fragment.commit.iter().cloned().collect();
    let area = "general".to_owned();
    let checksum = build_checksum(fragment.pr, &commit_shas, &title, &area);
    let id = hex::encode(Sha256::digest(format!("fragment:{}", fragment.path)));
    ChangeItem {
        id: format!("fr_{}", &id[..12]),
        source: SourceRef {
            pr_number: fragment.pr,
            commit_shas,
            base_ref: base.into(),
            head_ref: head.into(),
        },
        classification: Classification {
            semver: semver_for_kind(&kind).into(),
            kind,
            area,
            audience: "external".into(),
        },
        content: Content {
            title,
            summary: sentence(&fragment.text),
        },
        evidence: Evidence {
            commit_signals: vec![format!("{FRAGMENT_SIGNAL}{}", fragment.path)],
            diff_summary: Map::new(),
            ..Evidence::default()
        },
        confidence: 1.0,
        published: false,
        published_in: None,
        checksum,
        checksum_version: CHECKSUM_VERSION.into(),
        lineage_releases: Vec::new(),
        status: "ready".into(),
        reviewed_by: None,
        reviewed_at: None,
        edited_summary: None,
        summary_provenance: None,
        hidden: false,
    }
}

/// Apply `fragments` to the detected items: a fragment naming an item's PR (or one of its
/// commits) replaces or extends its summary and may set its section; any other fragment
/// becomes a standalone item.
pub fn apply(items: &mut Vec<ChangeItem>, fragments: &[Fragment], base: &str, head: &str) {
    let mut replaced: Vec<usize> = Vec::new();
    for fragment in fragments {
        let target = fragment
            .pr
            .and_then(|pr| items.iter().position(|i| i.source.pr_number == Some(pr)))
            .or_else(|| {
                fragment.commit.as_deref().and_then(|sha| {
                    items.iter().position(|i| {
                        i.source
                            .commit_shas
                            .iter()
                            .any(|s| s.to_lowercase().starts_with(sha))
                    })
                })
            });
        let Some(index) = target else {
            items.push(standalone(fragment, base, head));
            continue;
        };
        let item = &mut items[index];
        let text = sentence(&fragment.text);
        if fragment.mode == FragmentMode::Replace && !replaced.contains(&index) {
            item.content.summary = text;
            replaced.push(index);
        } else {
            let summary = sentence(&item.content.summary);
            item.content.summary = format!("{summary} {text}");
        }
        if let Some(kind) = &fragment.section {
            set_kind(item, kind);
        }
        if fragment.breaking {
            set_kind(item, "breaking");
        }
        item.evidence
            .commit_signals
            .push(format!("{FRAGMENT_SIGNAL}{}", fragment.path));
    }
}

/// The fragment paths recorded on an item.
pub fn paths_of(signals: &[String]) -> Vec<String> {
    signals
        .iter()
        .filter_map(|s| s.strip_prefix(FRAGMENT_SIGNAL))
        .map(str::to_owned)
        .collect()
}

/// Delete or archive the fragments a release used (`changelog.fragments.on_apply`). Returns
/// the paths it handled.
pub fn consume(
    root: &Path,
    directory: &str,
    paths: &[String],
    mode: FragmentConsume,
    version: &str,
) -> Result<Vec<String>> {
    if mode == FragmentConsume::Keep {
        return Ok(Vec::new());
    }
    let release: String = version
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let mut done = Vec::new();
    for path in paths {
        let source = root.join(path);
        if !source.is_file() {
            continue;
        }
        match mode {
            FragmentConsume::Delete => std::fs::remove_file(&source)
                .with_context(|| format!("Unable to delete fragment {path}"))?,
            FragmentConsume::Archive => {
                let dir: PathBuf = root.join(directory).join("archive").join(&release);
                std::fs::create_dir_all(&dir)?;
                let name = source.file_name().context("fragment without a file name")?;
                std::fs::rename(&source, dir.join(name))
                    .with_context(|| format!("Unable to archive fragment {path}"))?;
            }
            FragmentConsume::Keep => {}
        }
        done.push(path.clone());
    }
    Ok(done)
}

/// Options of `fragment new` / `fragment.new`.
#[derive(Debug, Default, Clone)]
pub struct NewFragment {
    pub text: String,
    pub section: Option<String>,
    pub pr: Option<i64>,
    pub commit: Option<String>,
    pub breaking: bool,
    pub append: bool,
    pub name: Option<String>,
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
    {
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word.to_lowercase());
    }
    if out.is_empty() {
        "change".into()
    } else {
        out
    }
}

/// Write a new fragment and return it.
pub fn create(root: &Path, directory: &str, request: &NewFragment) -> Result<Fragment> {
    let text = request.text.trim();
    if text.is_empty() {
        bail!("A fragment needs text");
    }
    let section = match request.section.as_deref() {
        Some(value) => Some(
            normalize_change_kind(value)
                .with_context(|| format!("Unknown section {value:?}"))?
                .to_owned(),
        ),
        None => None,
    };
    let mut front = Vec::new();
    if let Some(section) = &section {
        front.push(format!("section: {section}"));
    }
    if let Some(pr) = request.pr {
        front.push(format!("pr: {pr}"));
    }
    if let Some(commit) = &request.commit {
        front.push(format!("commit: {commit}"));
    }
    if request.breaking {
        front.push("breaking: true".into());
    }
    if request.append {
        front.push("mode: append".into());
    }
    let mut source = String::new();
    if !front.is_empty() {
        source.push_str(&format!("---\n{}\n---\n", front.join("\n")));
    }
    source.push_str(text);
    source.push('\n');
    let base = match &request.name {
        Some(name) => slug(name.trim_end_matches(".md")),
        None => match request.pr {
            Some(pr) => format!("pr-{pr}"),
            None => slug(text),
        },
    };
    let dir = root.join(directory);
    std::fs::create_dir_all(&dir)?;
    let mut name = format!("{base}.md");
    let mut counter = 2;
    while dir.join(&name).exists() {
        name = format!("{base}-{counter}.md");
        counter += 1;
    }
    std::fs::write(dir.join(&name), &source)?;
    let rel = format!("{}/{name}", directory.trim_end_matches('/'));
    parse(&rel, &name, &source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(pr: Option<i64>, sha: &str, kind: &str, summary: &str) -> ChangeItem {
        let mut item = standalone(
            &Fragment {
                path: "x".into(),
                section: Some(kind.into()),
                pr,
                commit: Some(sha.into()),
                breaking: false,
                mode: FragmentMode::Replace,
                text: "t".into(),
            },
            "v1",
            "HEAD",
        );
        item.id = format!("ci_{sha}");
        item.content.summary = summary.into();
        item.evidence.commit_signals.clear();
        item
    }

    #[test]
    fn front_matter_and_towncrier_names() {
        let fragment = parse(
            "changelog.d/export.md",
            "export.md",
            "---\nsection: feat\npr: #12\ncommit: 3F2A9C1\nbreaking: no\nmode: append\n---\n- Export a board\n  as CSV\n",
        )
        .unwrap();
        assert_eq!(fragment.section.as_deref(), Some("added"));
        assert_eq!(fragment.pr, Some(12));
        assert_eq!(fragment.commit.as_deref(), Some("3f2a9c1"));
        assert_eq!(fragment.mode, FragmentMode::Append);
        assert_eq!(fragment.text, "Export a board as CSV");
        let towncrier = parse(
            "changelog.d/12.fixed.md",
            "12.fixed.md",
            "Handle empty exports.\n",
        )
        .unwrap();
        assert_eq!(
            (towncrier.pr, towncrier.section.as_deref()),
            (Some(12), Some("fixed"))
        );
    }

    #[test]
    fn bad_fragments_are_explained() {
        let error = |source: &str| {
            parse("changelog.d/a.md", "a.md", source)
                .unwrap_err()
                .to_string()
        };
        assert!(error("---\nsection: nonsense\n---\nX").contains("unknown section"));
        assert!(error("---\nwho: me\n---\nX").contains("unknown key"));
        assert!(error("---\npr: twelve\n---\nX").contains("pr must be a number"));
        assert!(error("---\nsection: fixed\nX").contains("not closed"));
        assert!(error("---\n---\n\n").contains("no text"));
    }

    #[test]
    fn fragments_replace_extend_or_stand_alone() {
        let mut items = vec![
            item(Some(12), "aaaaaaa1", "changed", "Updated exports."),
            item(None, "bbbbbbb2", "fixed", "Fixed export."),
            item(
                None,
                "ccccccc3",
                "breaking",
                "Dropped legacy greet (breaking change).",
            ),
        ];
        let fragment = |path: &str, source: &str| {
            parse(path, path.rsplit('/').next().unwrap(), source).unwrap()
        };
        let fragments = vec![
            fragment("changelog.d/12.added.md", "Export a board as CSV"),
            fragment(
                "changelog.d/b.md",
                "---\ncommit: bbbbbbb\nmode: append\n---\nEmpty boards export a header row.",
            ),
            fragment(
                "changelog.d/c.md",
                "---\ncommit: ccccccc3\nsection: fixed\n---\nRemoved `greet`; use `hello`.",
            ),
            fragment(
                "changelog.d/note.md",
                "---\nsection: security\n---\nRotated the signing key.",
            ),
        ];
        apply(&mut items, &fragments, "v1", "HEAD");
        assert_eq!(items[0].content.summary, "Export a board as CSV.");
        assert_eq!(items[0].classification.kind, "added");
        assert_eq!(items[0].classification.semver, "minor");
        assert_eq!(
            paths_of(&items[0].evidence.commit_signals),
            ["changelog.d/12.added.md"]
        );
        assert_eq!(
            items[1].content.summary,
            "Fixed export. Empty boards export a header row."
        );
        // A breaking change stays breaking whatever section the fragment names.
        assert_eq!(items[2].classification.kind, "breaking");
        assert_eq!(items[2].content.summary, "Removed `greet`; use `hello`.");
        assert_eq!(items.len(), 4);
        assert!(items[3].id.starts_with("fr_"));
        assert_eq!(items[3].classification.kind, "security");
        assert_eq!(items[3].content.summary, "Rotated the signing key.");
    }

    #[test]
    fn create_load_and_consume() {
        let dir = tempfile::tempdir().unwrap();
        let first = create(
            dir.path(),
            "changelog.d",
            &NewFragment {
                text: "Export a board as CSV".into(),
                section: Some("feat".into()),
                pr: Some(12),
                ..NewFragment::default()
            },
        )
        .unwrap();
        assert_eq!(first.path, "changelog.d/pr-12.md");
        let second = create(
            dir.path(),
            "changelog.d",
            &NewFragment {
                text: "Rotated the signing key!".into(),
                ..NewFragment::default()
            },
        )
        .unwrap();
        assert_eq!(second.path, "changelog.d/rotated-the-signing-key.md");
        std::fs::write(
            dir.path().join("changelog.d/README.md"),
            "How to write fragments",
        )
        .unwrap();
        let loaded = load(dir.path(), "changelog.d").unwrap();
        assert_eq!(loaded, vec![first.clone(), second.clone()]);
        let done = consume(
            dir.path(),
            "changelog.d",
            std::slice::from_ref(&first.path),
            FragmentConsume::Archive,
            "v1.2.0",
        )
        .unwrap();
        assert_eq!(done, std::slice::from_ref(&first.path));
        assert!(dir
            .path()
            .join("changelog.d/archive/v1.2.0/pr-12.md")
            .is_file());
        consume(
            dir.path(),
            "changelog.d",
            std::slice::from_ref(&second.path),
            FragmentConsume::Delete,
            "v1.2.0",
        )
        .unwrap();
        assert!(load(dir.path(), "changelog.d").unwrap().is_empty());
    }
}
