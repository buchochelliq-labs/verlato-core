//! Model-free release-note sentences (`summary_style: "prose"`).
//!
//! Without a model, an item's summary used to be the diagnostic evidence summary ("IntentumDiff
//! semantic review: additive changes only; 1 file(s) reviewed; …"). In the prose style it is a
//! release-note sentence built only from what Verlato already knows: the changeset's title
//! (conventional prefix and scope removed, the leading verb put in the past tense) and the facts in
//! the semantic evidence (renamed, removed, re-signatured and added symbols; formatting-only and
//! behaviour-preserving changes). Nothing is claimed that the title or the evidence does not say.
//! The diagnostic summary stays in the item's evidence (`evidence.diff_summary.summary`).

use crate::semantic::SemanticEvidence;
use crate::vocab::{is_test_path, parse_conventional_commit};
use regex::Regex;
use std::sync::OnceLock;

/// How an item's deterministic summary is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SummaryStyle {
    /// A release-note sentence (the default).
    #[default]
    Prose,
    /// The diagnostic evidence summary, as Verlato 0.1 wrote it.
    Evidence,
}

impl SummaryStyle {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "prose" => Some(Self::Prose),
            "evidence" => Some(Self::Evidence),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prose => "prose",
            Self::Evidence => "evidence",
        }
    }
}

/// The longest summary the prose style writes; longer ones are cut at a word boundary.
pub const MAX_PROSE_CHARS: usize = 240;
/// At most this many symbols are named per fact ("renamed `a` to `b`, `c` to `d` and 2 more").
const MAX_SYMBOLS: usize = 3;
/// The most semver-rule findings a note names (issue #25).
const MAX_MODEL_PHRASES: usize = 6;

/// Titles that say nothing about the change, so the sentence comes from the evidence instead.
const VAGUE_TITLES: &[&str] = &[
    "wip",
    "update",
    "updates",
    "updated",
    "change",
    "changes",
    "misc",
    "fix",
    "fixes",
    "stuff",
    "tmp",
    "temp",
    "cleanup",
    "clean up",
    "minor",
    "tweak",
    "tweaks",
    "refactor",
    "work in progress",
    "more changes",
    "minor changes",
    "small changes",
    "small fixes",
    "fix stuff",
    "various fixes",
    "save",
    "commit",
    "test",
    "testing",
];

/// Imperative verb → past tense, for the verbs commit subjects usually start with.
const PAST_TENSE: &[(&str, &str)] = &[
    ("add", "Added"),
    ("adjust", "Adjusted"),
    ("allow", "Allowed"),
    ("avoid", "Avoided"),
    ("bump", "Bumped"),
    ("change", "Changed"),
    ("clarify", "Clarified"),
    ("clean", "Cleaned"),
    ("correct", "Corrected"),
    ("create", "Created"),
    ("delete", "Deleted"),
    ("deprecate", "Deprecated"),
    ("describe", "Described"),
    ("disable", "Disabled"),
    ("document", "Documented"),
    ("drop", "Dropped"),
    ("enable", "Enabled"),
    ("ensure", "Ensured"),
    ("explain", "Explained"),
    ("expose", "Exposed"),
    ("extend", "Extended"),
    ("extract", "Extracted"),
    ("fix", "Fixed"),
    ("format", "Formatted"),
    ("handle", "Handled"),
    ("implement", "Implemented"),
    ("improve", "Improved"),
    ("increase", "Increased"),
    ("introduce", "Introduced"),
    ("make", "Made"),
    ("move", "Moved"),
    ("optimise", "Optimised"),
    ("optimize", "Optimized"),
    ("prevent", "Prevented"),
    ("reduce", "Reduced"),
    ("refactor", "Refactored"),
    ("reformat", "Reformatted"),
    ("remove", "Removed"),
    ("rename", "Renamed"),
    ("replace", "Replaced"),
    ("resolve", "Resolved"),
    ("restore", "Restored"),
    ("revert", "Reverted"),
    ("rewrite", "Rewrote"),
    ("simplify", "Simplified"),
    ("speed", "Sped"),
    ("split", "Split"),
    ("tidy", "Tidied"),
    ("update", "Updated"),
    ("upgrade", "Upgraded"),
    ("use", "Used"),
    ("validate", "Validated"),
    // Verbs fix commits often start with: without them `fix: reject ...` would read "Fixed reject ...".
    ("accept", "Accepted"),
    ("cache", "Cached"),
    ("cap", "Capped"),
    ("catch", "Caught"),
    ("check", "Checked"),
    ("decode", "Decoded"),
    ("encode", "Encoded"),
    ("escape", "Escaped"),
    ("guard", "Guarded"),
    ("hide", "Hid"),
    ("ignore", "Ignored"),
    ("limit", "Limited"),
    ("log", "Logged"),
    ("migrate", "Migrated"),
    ("normalise", "Normalised"),
    ("normalize", "Normalized"),
    ("parse", "Parsed"),
    ("raise", "Raised"),
    ("register", "Registered"),
    ("reject", "Rejected"),
    ("reset", "Reset"),
    ("retry", "Retried"),
    ("return", "Returned"),
    ("skip", "Skipped"),
    ("sort", "Sorted"),
    ("stop", "Stopped"),
    ("strip", "Stripped"),
    ("trim", "Trimmed"),
    ("warn", "Warned"),
];

fn pr_ref() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\s*\(#\d+\)").unwrap())
}

/// The ` [area]` / ` [scope]` the grouper appends to the title of each part of a split PR.
fn split_suffix() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\s\[([\w./-]+)\]$").unwrap())
}

fn merge_title() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i)^merge (pull request #\d+ from \S+|branch '[^']*'|remote-tracking branch)")
            .unwrap()
    })
}

/// What the sentence is built from.
pub struct ProseInput<'a> {
    /// The PR title, or the first commit's subject.
    pub title: &'a str,
    /// The PR number when the changeset maps to a PR (the renderer prints it as `(PR #n)`).
    pub pr_number: Option<i64>,
    /// The item's final change kind (`added`, `fixed`, `breaking`, ...).
    pub kind: &'a str,
    pub semantic: Option<&'a SemanticEvidence>,
    /// The changed files and their statuses (`added`, `modified`, `deleted`, `renamed`): the
    /// fallback facts when the title is vague and there is no semantic evidence.
    pub files: &'a [(String, String)],
    /// The PR description, when known (GitHub API): its first sentence follows the title.
    pub body: &'a str,
}

/// The release-note sentence for one item.
pub fn release_note(input: &ProseInput<'_>) -> String {
    let mut title = input.title.trim().to_owned();
    // A split PR's part: "Title [backend]" reads "Title (backend)".
    let part = split_suffix().captures(&title).map(|c| c[1].to_owned());
    if part.is_some() {
        title = split_suffix().replace(&title, "").into_owned();
    }
    if input.pr_number.is_some() {
        // The renderer prints the PR number as "(PR #n)".
        title = pr_ref().replace_all(&title, "").trim().to_owned();
    }
    let conventional = parse_conventional_commit(&title);
    let (description, commit_type, explicit_breaking) = match &conventional {
        Some(c) => (
            c.description.trim().to_owned(),
            Some(c.kind.as_str()),
            c.breaking,
        ),
        None => (title.clone(), None, false),
    };
    let breaking = explicit_breaking || input.kind == "breaking";
    let vague = is_vague(&description) || is_vague(&title) || merge_title().is_match(&title);

    // A PR's title says what it does: the symbols it added are evidence, not release-note text
    // (they stay in the item's evidence). Possible breaks are still named.
    let titled_pr = input.pr_number.is_some() && !vague;
    let mut facts = Facts::from(
        input.semantic,
        &description,
        !titled_pr && (vague || commit_type == Some("feat") || input.kind == "added"),
        !titled_pr,
    );
    facts.breaking = breaking;
    let mut sentences: Vec<String> = Vec::new();
    // The PR description's first sentence: added after the title only where the whole line
    // still fits, so it never pushes a (possible) breaking-change warning out of it.
    let mut detail: Option<String> = None;
    if vague {
        if let Some(clause) = facts.clause() {
            sentences.push(sentence(&clause));
        } else if facts.style_only {
            sentences.push("Formatting changes only.".into());
        } else if facts.refactor_only {
            sentences.push("Behaviour-preserving refactoring only.".into());
        } else if let Some(clause) = file_clause(input.files) {
            sentences.push(sentence(&clause));
        } else {
            sentences.push(sentence(&lead(&description, commit_type)));
        }
    } else {
        let mut first = lead(&description, commit_type);
        if let Some(part) = &part {
            first.push_str(&format!(" ({part})"));
        }
        if facts.style_only && !facts.has_symbols() {
            first.push_str(" (formatting only)");
        } else if facts.refactor_only && !facts.has_symbols() {
            first.push_str(" (no behaviour change)");
        }
        sentences.push(sentence(&first));
        if titled_pr {
            detail = first_sentence(input.body).filter(|d| !same_text(d, &first));
        }
        if let Some(clause) = facts.clause() {
            sentences.push(sentence(&clause));
        }
    }
    // A major bump the semver rules decided is explained by the reason the rendered notes add
    // after the note ("Major bump: `users.email` type narrowed.").
    if breaking && !facts.marks_break() && !facts.rule_major {
        let first = sentences.remove(0);
        sentences.insert(0, before_period(&first, " (breaking change)"));
    } else if !breaking && facts.possible_break && !facts.marks_break() {
        let last = sentences.pop().unwrap_or_default();
        sentences.push(before_period(&last, " (possible breaking change)"));
    }
    if let Some(detail) = detail {
        let mut with_detail = sentences.clone();
        with_detail.insert(1, sentence(&detail));
        let line = with_detail.join(" ");
        if line.chars().count() <= MAX_PROSE_CHARS {
            return line;
        }
    }
    bound(&sentences.join(" "))
}

const MAX_BODY_SENTENCE_CHARS: usize = 160;

/// The first sentence of a PR description's first paragraph of prose: headings, lists, quotes,
/// tables, code, images and HTML comments are skipped. `None` when it is too short or too long
/// to stand next to the title.
pub fn first_sentence(body: &str) -> Option<String> {
    static COMMENT: OnceLock<Regex> = OnceLock::new();
    let comment = COMMENT.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
    let body = comment.replace_all(body, "");
    let mut paragraph: Vec<&str> = Vec::new();
    let mut in_code = false;
    for line in body.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let structural = line.starts_with('#')
            || line.starts_with(['-', '*', '+', '>', '|', '!', '<'])
            || line.chars().next().is_some_and(|c| c.is_ascii_digit()) && line.contains(". ");
        if line.is_empty() || structural {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        paragraph.push(line);
    }
    let text = paragraph.join(" ");
    let end = text
        .char_indices()
        .find(|(i, c)| {
            matches!(c, '.' | '!' | '?')
                && text[i + 1..].chars().next().is_none_or(char::is_whitespace)
        })
        .map(|(i, _)| i + 1)
        .unwrap_or(text.len());
    let sentence = text[..end].trim();
    let words = sentence.split_whitespace().count();
    (words >= 3 && sentence.chars().count() <= MAX_BODY_SENTENCE_CHARS).then(|| sentence.to_owned())
}

/// Whether two sentences say the same, ignoring case and punctuation.
fn same_text(a: &str, b: &str) -> bool {
    let normal = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    normal(a) == normal(b)
}

/// "updated `src/app.py`; added `docs/x.md`" from the changed files.
fn file_clause(files: &[(String, String)]) -> Option<String> {
    let mut parts = Vec::new();
    for (status, verb) in [
        ("added", "added"),
        ("modified", "updated"),
        ("deleted", "removed"),
        ("renamed", "renamed"),
    ] {
        let paths: Vec<String> = files
            .iter()
            .filter(|(_, s)| s == status)
            .map(|(path, _)| format!("`{path}`"))
            .collect();
        if !paths.is_empty() {
            parts.push(format!("{verb} {}", enumerate(&paths)));
        }
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn is_vague(description: &str) -> bool {
    let normal = description
        .trim()
        .trim_end_matches(['.', '!'])
        .to_lowercase();
    if normal.is_empty() || VAGUE_TITLES.contains(&normal.as_str()) {
        return true;
    }
    // A work-in-progress marker says the title isn't a description yet ("wip settings",
    // "WIP: settings", "[wip] settings", "tmp fix").
    let first = normal
        .split(|c: char| c.is_whitespace() || c == ':')
        .find(|word| !word.is_empty())
        .unwrap_or_default()
        .trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')'));
    matches!(first, "wip" | "tmp" | "temp")
}

/// The description as a past-tense clause: "add export endpoint" → "Added export endpoint".
fn lead(description: &str, commit_type: Option<&str>) -> String {
    let description = description.trim().trim_end_matches('.');
    let (first, rest) = match description.split_once(char::is_whitespace) {
        Some((first, rest)) => (first, rest.trim_start()),
        None => (description, ""),
    };
    let word = first.to_lowercase();
    let join = |head: &str| {
        if rest.is_empty() {
            head.to_owned()
        } else {
            format!("{head} {rest}")
        }
    };
    if commit_type == Some("fix") && (word == "handle" || word == "handles") && !rest.is_empty() {
        return format!("Fixed handling of {rest}");
    }
    if (word == "support" || word == "supports") && !rest.is_empty() {
        return format!("Added support for {rest}");
    }
    if let Some(past) = past_tense(&word) {
        return join(past);
    }
    match commit_type {
        Some("feat") if !looks_past(&word) => format!("Added {}", lower_first(description)),
        Some("fix") if !looks_past(&word) => format!("Fixed {}", lower_first(description)),
        _ => upper_first(description),
    }
}

fn past_tense(word: &str) -> Option<&'static str> {
    let lookup = |w: &str| {
        PAST_TENSE
            .iter()
            .find(|(base, _)| *base == w)
            .map(|(_, p)| *p)
    };
    lookup(word)
        .or_else(|| {
            word.strip_suffix("ies")
                .and_then(|stem| lookup(&format!("{stem}y")))
        })
        .or_else(|| word.strip_suffix("es").and_then(lookup))
        .or_else(|| word.strip_suffix('s').and_then(lookup))
}

fn looks_past(word: &str) -> bool {
    word.ends_with("ed") || PAST_TENSE.iter().any(|(_, p)| p.eq_ignore_ascii_case(word))
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn lower_first(text: &str) -> String {
    // Leave acronyms and identifiers ("API", "CSV", "`foo`") as written.
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase() => a
            .to_lowercase()
            .chain(std::iter::once(b))
            .chain(chars)
            .collect(),
        _ => text.to_owned(),
    }
}

/// A clause as a sentence: capitalised and ending in a full stop.
fn sentence(clause: &str) -> String {
    let clause = upper_first(clause.trim());
    if clause.ends_with(['.', '!', '?']) {
        clause
    } else {
        format!("{clause}.")
    }
}

/// `text` with `insert` placed before its final full stop.
fn before_period(text: &str, insert: &str) -> String {
    match text.strip_suffix('.') {
        Some(stem) => format!("{stem}{insert}."),
        None => format!("{text}{insert}"),
    }
}

fn bound(text: &str) -> String {
    if text.chars().count() <= MAX_PROSE_CHARS {
        return text.to_owned();
    }
    let cut: String = text.chars().take(MAX_PROSE_CHARS - 1).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches([',', ';', ' ']))
}

/// The facts from the semantic evidence worth a release note.
#[derive(Default)]
struct Facts {
    /// Semver-rule findings, as note phrases: "changed the type of `users.email` from
    /// `varchar(512)` to `varchar(255)`" (issues #24, #25).
    model: Vec<String>,
    /// The semver rules made the item major: the rendered notes give the reason.
    rule_major: bool,
    renamed: Vec<String>,
    removed: Vec<String>,
    signature: Vec<String>,
    extended: Vec<String>,
    added: Vec<String>,
    possible_break: bool,
    /// The item is a breaking change: its API-break candidates are marked as breaking, not as
    /// possibly breaking (issue #25).
    breaking: bool,
    style_only: bool,
    refactor_only: bool,
}

impl Facts {
    /// `name_additions`: name the added symbols. `additions_with_others`: also name them next
    /// to other symbol facts (a removal with the addition that replaced it).
    fn from(
        semantic: Option<&SemanticEvidence>,
        description: &str,
        name_additions: bool,
        additions_with_others: bool,
    ) -> Self {
        let Some(semantic) = semantic else {
            return Self::default();
        };
        let mentioned = |name: &str| {
            let name = name.to_lowercase();
            description
                .to_lowercase()
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| word == name)
        };
        let public = |entries: &[String]| -> Vec<(String, String)> {
            entries
                .iter()
                // Locals, private and non-exported symbols, headings and data keys are not
                // release-note facts.
                .filter(|entry| !semantic.non_api_symbols.contains(entry))
                // A file with semver-rule findings is described by them.
                .filter(|entry| !semantic.ruled(entry))
                .filter_map(|entry| {
                    let (symbol, path) = entry.split_once(" in ").unwrap_or((entry.as_str(), ""));
                    let bare = symbol.rsplit('.').next().unwrap_or("").trim();
                    let private = bare.starts_with('_') || bare.is_empty();
                    (!private && !(!path.is_empty() && is_test_path(path)))
                        .then(|| (symbol.trim().to_owned(), path.to_owned()))
                })
                .collect()
        };
        let names = |entries: &[String]| -> Vec<String> {
            public(entries)
                .into_iter()
                .map(|(symbol, _)| symbol)
                .collect()
        };
        let renamed = public(&semantic.renamed_symbols)
            .into_iter()
            .map(|(symbol, _)| match symbol.split_once(" -> ") {
                Some((old, new)) => format!("`{}` to `{}`", old.trim(), new.trim()),
                None => format!("`{symbol}`"),
            })
            .collect::<Vec<_>>();
        // Additions are named for features, vague titles, and next to other symbol facts (so a
        // removal is not reported without the addition that replaced it).
        let other_facts = !semantic.renamed_symbols.is_empty()
            || !semantic.removed_symbols.is_empty()
            || !semantic.signature_changes.is_empty()
            || !semantic.extended_signatures.is_empty();
        let added = if name_additions || (additions_with_others && other_facts) {
            names(&semantic.added_symbols)
                .into_iter()
                .filter(|name| !mentioned(name.rsplit('.').next().unwrap_or(name)))
                .map(|name| format!("`{name}`"))
                .collect()
        } else {
            Vec::new()
        };
        let quote = |list: Vec<String>| list.into_iter().map(|n| format!("`{n}`")).collect();
        let mut findings: Vec<&crate::semantic::ModelChange> =
            semantic.model_changes.iter().collect();
        findings.sort_by_key(|c| crate::rules::note_order(c));
        let mut model: Vec<String> = findings
            .iter()
            .take(MAX_MODEL_PHRASES)
            .map(|c| crate::rules::change_phrase(c))
            .collect();
        if findings.len() > MAX_MODEL_PHRASES {
            let more = findings.len() - MAX_MODEL_PHRASES;
            if let Some(last) = model.last_mut() {
                last.push_str(&format!(" and {more} more"));
            }
        }
        Self {
            model,
            rule_major: semantic.rule_bump.as_deref() == Some("major"),
            possible_break: !semantic.api_break_candidates().is_empty(),
            breaking: false,
            renamed,
            removed: quote(names(&semantic.removed_symbols)),
            signature: quote(names(&semantic.signature_changes)),
            // Optional parameters are news for callers, not for the readers of a PR's line.
            extended: if additions_with_others {
                quote(names(&semantic.extended_signatures))
            } else {
                Vec::new()
            },
            added,
            style_only: semantic.verdict == "style-only",
            refactor_only: semantic.verdict == "refactor-only",
        }
    }

    fn has_symbols(&self) -> bool {
        !(self.model.is_empty()
            && self.renamed.is_empty()
            && self.removed.is_empty()
            && self.signature.is_empty()
            && self.extended.is_empty()
            && self.added.is_empty())
    }

    /// "renamed `a` to `b`; changed the signature of `c` (possible breaking change); added `d`".
    /// A possible API break is marked on the facts that can break callers (renames, removals,
    /// signature changes), not on the compatible ones after them.
    fn clause(&self) -> Option<String> {
        let part = |verb: &str, list: &[String]| {
            (!list.is_empty()).then(|| format!("{verb} {}", enumerate(list)))
        };
        let model = self.model.clone();
        let mut parts: Vec<String> = [
            part("renamed", &self.renamed),
            part("removed", &self.removed),
            part("changed the signature of", &self.signature),
        ]
        .into_iter()
        .flatten()
        .collect();
        if self.marks_break() {
            if let Some(last) = parts.last_mut() {
                last.push_str(if self.breaking {
                    " (breaking change)"
                } else {
                    " (possible breaking change)"
                });
            }
        }
        parts.extend(
            [
                part("added optional parameters to", &self.extended),
                part("added", &self.added),
            ]
            .into_iter()
            .flatten(),
        );
        // The semver-rule findings come first: they decided the release level.
        let parts: Vec<String> = model.into_iter().chain(parts).collect();
        (!parts.is_empty()).then(|| parts.join("; "))
    }

    /// Whether `clause` carries the possible-break marker itself.
    fn marks_break(&self) -> bool {
        self.possible_break
            && !(self.renamed.is_empty() && self.removed.is_empty() && self.signature.is_empty())
    }
}

/// "`a`", "`a` and `b`", "`a`, `b` and `c`", "`a`, `b`, `c` and 2 more".
fn enumerate(list: &[String]) -> String {
    let shown: Vec<&str> = list.iter().take(MAX_SYMBOLS).map(String::as_str).collect();
    let more = list.len().saturating_sub(MAX_SYMBOLS);
    match (shown.as_slice(), more) {
        ([only], 0) => (*only).to_owned(),
        (items, 0) => {
            let (last, head) = items.split_last().expect("at least two items");
            format!("{} and {last}", head.join(", "))
        }
        (items, more) => format!("{} and {more} more", items.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(verdict: &str) -> SemanticEvidence {
        SemanticEvidence {
            engine: "intentumdiff".into(),
            engine_version: "test".into(),
            verdict: verdict.into(),
            complete: true,
            files_reviewed: 1,
            files_unreviewed: 0,
            group_counts: Default::default(),
            languages: vec!["python".into()],
            style_only_files: Vec::new(),
            refactor_only_files: Vec::new(),
            meaningful_files: Vec::new(),
            added_symbols: Vec::new(),
            removed_symbols: Vec::new(),
            renamed_symbols: Vec::new(),
            signature_changes: Vec::new(),
            refactorings: Vec::new(),
            cross_file: Vec::new(),
            guardrails: Vec::new(),
            unreviewed: Vec::new(),
            errors: Vec::new(),
            notes: Vec::new(),
            summary: String::new(),
            extended_signatures: Vec::new(),
            non_api_symbols: Vec::new(),
            model_changes: Vec::new(),
            rule_bump: None,
        }
    }

    fn note(title: &str, kind: &str, semantic: Option<&SemanticEvidence>) -> String {
        release_note(&ProseInput {
            title,
            pr_number: None,
            kind,
            semantic,
            files: &[],
            body: "",
        })
    }

    #[test]
    fn conventional_titles_become_past_tense_sentences() {
        let mut added = evidence("additive");
        added.added_symbols = vec!["export in api/export.py".into()];
        assert_eq!(
            note("feat(api): add export endpoint", "added", Some(&added)),
            "Added export endpoint."
        );
        assert_eq!(
            note("fix(api): handle empty export", "fixed", None),
            "Fixed handling of empty export."
        );
        assert_eq!(
            note("docs: explain export", "documentation", None),
            "Explained export."
        );
        assert_eq!(note("Add more tests", "tests", None), "Added more tests.");
        assert_eq!(note("feat: CSV export", "added", None), "Added CSV export.");
        assert_eq!(
            note("fix: crash on empty input", "fixed", None),
            "Fixed crash on empty input."
        );
        assert_eq!(
            note("feat: supports dark mode", "added", None),
            "Added support for dark mode."
        );
        assert_eq!(note("chore: Bumps deps", "changed", None), "Bumped deps.");
        assert_eq!(
            note("fix: reject tasks with empty titles", "fixed", None),
            "Rejected tasks with empty titles."
        );
        assert_eq!(
            note("fix: retries on timeout", "fixed", None),
            "Retried on timeout."
        );
    }

    #[test]
    fn breaking_changes_are_marked() {
        assert_eq!(
            note("refactor!: drop legacy greet", "breaking", None),
            "Dropped legacy greet (breaking change)."
        );
        let mut renamed = evidence("behavioral");
        renamed.renamed_symbols = vec!["open_tasks -> pending in tasks.py".into()];
        assert_eq!(
            note("wip", "changed", Some(&renamed)),
            "Renamed `open_tasks` to `pending` (possible breaking change)."
        );
        assert_eq!(
            note("Update task helpers", "changed", Some(&renamed)),
            "Updated task helpers. Renamed `open_tasks` to `pending` (possible breaking change)."
        );
    }

    /// Issue #25: on a breaking item the marker sits on the findings that break callers, not
    /// on the compatible addition after them, and it is not hedged.
    #[test]
    fn breaking_items_mark_their_breaking_findings() {
        let mut model = evidence("additive");
        model.renamed_symbols =
            vec!["users.display_name -> users.full_name in physical/kernel.mfl".into()];
        model.added_symbols = vec!["users.nickname in physical/kernel.mfl".into()];
        assert_eq!(
            note("wip", "breaking", Some(&model)),
            "Renamed `users.display_name` to `users.full_name` (breaking change); added \
             `users.nickname`."
        );
        assert_eq!(
            note("feat!: rename the display name", "breaking", Some(&model)),
            "Renamed the display name. Renamed `users.display_name` to `users.full_name` \
             (breaking change); added `users.nickname`."
        );
        // Not breaking: the same findings stay possible breaks.
        assert_eq!(
            note("wip", "added", Some(&model)),
            "Renamed `users.display_name` to `users.full_name` (possible breaking change); added \
             `users.nickname`."
        );
        // Breaking without findings that break callers: the lead sentence carries the marker.
        let mut added = evidence("additive");
        added.added_symbols = vec!["users.nickname in physical/kernel.mfl".into()];
        assert_eq!(
            note("wip", "breaking", Some(&added)),
            "Added `users.nickname` (breaking change)."
        );
    }

    #[test]
    fn evidence_facts_are_named_and_bounded() {
        let mut mixed = evidence("behavioral");
        mixed.signature_changes = vec!["render in web/ui.ts".into()];
        mixed.added_symbols = vec!["handle in server/handler.py".into()];
        mixed.extended_signatures = vec!["greet in src/app.py".into()];
        mixed.removed_symbols = vec![
            "_private in src/app.py".into(),
            "helper in tests/test_a.py".into(),
        ];
        assert_eq!(
            note("Big change across areas (#12)", "changed", Some(&mixed)),
            "Big change across areas (#12). Changed the signature of `render` (possible breaking \
             change); added optional parameters to `greet`; added `handle`."
        );
        // A feature names the symbols it adds unless the title already does.
        assert_eq!(
            note("feat: request routing", "added", Some(&mixed)),
            "Added request routing. Changed the signature of `render` (possible breaking change); \
             added optional parameters to `greet`; added `handle`."
        );
        let mut many = evidence("additive");
        many.added_symbols = (1..=5).map(|i| format!("f{i} in m.py")).collect();
        assert_eq!(
            note("wip", "added", Some(&many)),
            "Added `f1`, `f2`, `f3` and 2 more."
        );
        let long = format!("feat: {}", "very long words ".repeat(40));
        let out = note(&long, "added", None);
        assert!(out.chars().count() <= MAX_PROSE_CHARS, "{out}");
        assert!(out.ends_with('…'), "{out}");
    }

    #[test]
    fn verdicts_without_symbols() {
        let style = evidence("style-only");
        assert_eq!(
            note("Tidy formatting", "changed", Some(&style)),
            "Tidied formatting (formatting only)."
        );
        assert_eq!(
            note("wip", "changed", Some(&style)),
            "Formatting changes only."
        );
        let refactor = evidence("refactor-only");
        assert_eq!(
            note("Reorganise modules", "changed", Some(&refactor)),
            "Reorganise modules (no behaviour change)."
        );
        // No evidence and a vague title: the cleaned title is all there is.
        assert_eq!(note("wip", "changed", None), "Wip.");
    }

    #[test]
    fn pr_numbers_are_left_to_the_renderer() {
        let with_pr = |title: &str| {
            release_note(&ProseInput {
                title,
                pr_number: Some(12),
                kind: "changed",
                semantic: None,
                files: &[],
                body: "",
            })
        };
        assert_eq!(with_pr("Export API (#12)"), "Export API.");
        // Each part of a split PR names its area.
        assert_eq!(
            with_pr("Big change across areas (#12) [backend]"),
            "Big change across areas (backend)."
        );
        assert_eq!(
            note(
                "Merge pull request #11 from someone/feature",
                "changed",
                None
            ),
            "Merge pull request #11 from someone/feature."
        );
    }

    #[test]
    fn titled_prs_read_as_their_title_and_body() {
        let mut evidence = evidence("behavioral");
        evidence.added_symbols = vec!["setNoGitRepository in src/extension.ts".into()];
        let pr = |title: &str, body: &str, semantic: Option<&SemanticEvidence>| {
            release_note(&ProseInput {
                title,
                pr_number: Some(192),
                kind: "changed",
                semantic,
                files: &[],
                body,
            })
        };
        // The added symbols are evidence, not release-note text.
        assert_eq!(
            pr(
                "Stay quiet in folders that aren't git repositories",
                "",
                Some(&evidence)
            ),
            "Stay quiet in folders that aren't git repositories."
        );
        // The PR description's first sentence follows the title.
        assert_eq!(
            pr(
                "Stay quiet in folders that aren't git repositories",
                "<!-- template -->\n## Summary\n\nFolders that aren't git repositories no longer \
                 show an error. The Changes view offers Initialize Repository.\n\n- detail",
                Some(&evidence)
            ),
            "Stay quiet in folders that aren't git repositories. Folders that aren't git \
             repositories no longer show an error."
        );
        // A possible break is still named.
        let mut removed = evidence.clone();
        removed.removed_symbols = vec!["reviewFileScore in src/mapper.ts".into()];
        assert_eq!(
            pr(
                "Show only engine numbers in the review panel",
                "",
                Some(&removed)
            ),
            "Show only engine numbers in the review panel. Removed `reviewFileScore` (possible \
             breaking change)."
        );
        // A merge subject is no title: the evidence speaks instead.
        assert_eq!(
            pr("Merge pull request #192 from o/fix/x", "", Some(&evidence)),
            "Added `setNoGitRepository`."
        );
    }

    #[test]
    fn descriptions_never_push_out_breaking_changes() {
        let mut removed = evidence("behavioral");
        removed.removed_symbols = vec!["reviewFileScore in src/mapper.ts".into()];
        let title = format!(
            "Show only engine numbers in the review panel {}",
            "and more ".repeat(6)
        );
        let body = format!(
            "The panel now shows {}only engine numbers.",
            "the very same ".repeat(8)
        );
        let note = release_note(&ProseInput {
            title: &title,
            pr_number: Some(184),
            kind: "fixed",
            semantic: Some(&removed),
            files: &[],
            body: &body,
        });
        assert!(
            note.ends_with("Removed `reviewFileScore` (possible breaking change)."),
            "{note}"
        );
        assert!(!note.contains("The panel now shows"), "{note}");
        // The description is accepted on its own, and it still follows a title that leaves room.
        assert!(first_sentence(&body).is_some());
        let short = release_note(&ProseInput {
            title: "Show only engine numbers",
            pr_number: Some(184),
            kind: "fixed",
            semantic: Some(&removed),
            files: &[],
            body: "Scores no longer appear next to engine numbers.",
        });
        assert_eq!(
            short,
            "Show only engine numbers. Scores no longer appear next to engine numbers. Removed \
             `reviewFileScore` (possible breaking change)."
        );
    }

    #[test]
    fn first_sentences_of_pr_descriptions() {
        assert_eq!(
            first_sentence("Configure Visible Change Types works again. It failed before.")
                .as_deref(),
            Some("Configure Visible Change Types works again.")
        );
        assert_eq!(
            first_sentence("# Title\n\n```\ncode here.\n```\nSpans\ntwo lines here!\n").as_deref(),
            Some("Spans two lines here!")
        );
        // Version numbers and file names don't end the sentence.
        assert_eq!(
            first_sentence("Requires VS Code 1.74 or later, see docs/x.md for details").as_deref(),
            Some("Requires VS Code 1.74 or later, see docs/x.md for details")
        );
        assert_eq!(first_sentence("- only a list\n- of items"), None);
        assert_eq!(first_sentence("Fixes it."), None);
        assert_eq!(first_sentence(&"word ".repeat(60)), None);
        assert_eq!(first_sentence(""), None);
    }

    #[test]
    fn vague_titles_without_evidence_fall_back_to_the_files() {
        let files = vec![
            ("src/app.py".to_owned(), "modified".to_owned()),
            ("docs/a.md".to_owned(), "added".to_owned()),
            ("old.txt".to_owned(), "deleted".to_owned()),
        ];
        let input = ProseInput {
            title: "wip",
            pr_number: None,
            kind: "changed",
            semantic: None,
            files: &files,
            body: "",
        };
        assert_eq!(
            release_note(&input),
            "Added `docs/a.md`; updated `src/app.py`; removed `old.txt`."
        );
        // A title that starts with a work-in-progress marker is vague too.
        for title in ["wip settings", "WIP: settings", "[wip] settings", "tmp fix"] {
            let input = ProseInput { title, ..input };
            assert_eq!(
                release_note(&input),
                "Added `docs/a.md`; updated `src/app.py`; removed `old.txt`.",
                "{title}"
            );
        }
        // An informative title is used as written, without the file list.
        let input = ProseInput {
            title: "Refresh the landing page",
            ..input
        };
        assert_eq!(release_note(&input), "Refresh the landing page.");
    }

    #[test]
    fn styles_parse() {
        assert_eq!(SummaryStyle::parse(" Prose "), Some(SummaryStyle::Prose));
        assert_eq!(
            SummaryStyle::parse("evidence"),
            Some(SummaryStyle::Evidence)
        );
        assert_eq!(SummaryStyle::parse("other"), None);
        assert_eq!(SummaryStyle::default().as_str(), "prose");
    }

    /// Issues #24/#25: a file's semver-rule findings describe it, the type change included,
    /// and a rule-decided break is explained by the bump reason, not hedged.
    #[test]
    fn semver_rule_findings_are_written_with_their_changes() {
        let change =
            |symbol: &str, change: &str, rule: &str, bump: &str| crate::semantic::ModelChange {
                symbol: symbol.into(),
                change: change.into(),
                file: "model/app.mfl".into(),
                old_symbol: None,
                before: None,
                after: None,
                rule: rule.into(),
                bump: bump.into(),
            };
        let mut semantic = evidence("behavioral");
        semantic.renamed_symbols =
            vec!["users.display_name -> users.full_name in model/app.mfl".into()];
        semantic.added_symbols = vec!["users.nickname in model/app.mfl".into()];
        let mut renamed = change("users.full_name", "renamed", "renamed", "major");
        renamed.old_symbol = Some("users.display_name".into());
        let mut narrowed = change("users.email", "type_changed", "type_narrowed", "major");
        narrowed.before = Some("varchar(512)".into());
        narrowed.after = Some("varchar(255)".into());
        semantic.model_changes = vec![
            renamed,
            narrowed,
            change("users.nickname", "added", "added_optional", "minor"),
        ];
        semantic.rule_bump = Some("major".into());
        let expected = "Renamed `users.display_name` to `users.full_name`; changed the type of \
                        `users.email` from `varchar(512)` to `varchar(255)`; added `users.nickname`.";
        assert_eq!(note("wip", "breaking", Some(&semantic)), expected);
        assert!(semantic.api_break_candidates().is_empty());
        // A titled change keeps its title and adds the findings.
        assert_eq!(
            note("Reshape the user model", "breaking", Some(&semantic)),
            format!("Reshape the user model. {expected}")
        );
        // Code in the same change keeps the code rules.
        semantic.removed_symbols = vec!["legacy_export in api/export.py".into()];
        assert_eq!(
            note("wip", "breaking", Some(&semantic)),
            "Renamed `users.display_name` to `users.full_name`; changed the type of `users.email` \
             from `varchar(512)` to `varchar(255)`; added `users.nickname`; removed \
             `legacy_export` (breaking change)."
        );
    }
}
