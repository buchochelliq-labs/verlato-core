//! IntentumDiff semantic evidence: per-commit digests, group aggregation, verdicts and the
//! deterministic summary. Ports `verlato/core/semantic.py`; the engine call itself lives in
//! `engine.rs`.
//!
//! Only structural metadata and definition names are kept. Source bodies, literal values and
//! the engine's raw change descriptions are never stored, so digests are safe to show in the
//! editor and to place in model prompts. The one exception is a field's type (`varchar(255)`),
//! kept bounded in `model_changes` for languages with a semver ruleset (`crate::rules`).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::vocab::is_test_path;

pub const DIFF_ENGINE_CHOICES: &[&str] = &["intentumdiff", "git"];
pub const DEFAULT_DIFF_ENGINE: &str = "intentumdiff";
pub const SEMANTIC_DIGEST_VERSION: &str = "v6";
pub const DEFAULT_SEMANTIC_CACHE_PATH: &str = ".verlato_semantic_cache.json";
pub const GROUP_KINDS: &[&str] = &[
    "MEANINGFUL_CHANGE",
    "REFACTORING",
    "MOVED_CODE",
    "IGNORED_STYLE",
    "NOISE_SUPPRESSED",
];
const MAX_SYMBOLS_PER_FILE: usize = 24;
const MAX_EVIDENCE_SYMBOLS: usize = 12;
/// The most semver-rule findings an evidence block keeps.
const MAX_MODEL_CHANGES: usize = 24;
pub const MAX_CROSS_FILE: usize = 12;
pub const MAX_REASON_CHARS: usize = 240;

pub fn normalize_diff_engine(value: &str) -> &'static str {
    match value.trim().to_lowercase().as_str() {
        "git" | "legacy" | "text" | "patch" => "git",
        _ => "intentumdiff",
    }
}

/// CLI request > `VERLATO_DIFF_ENGINE` > config > default.
pub fn resolve_diff_engine(configured: Option<&str>, requested: Option<&str>) -> &'static str {
    let env = std::env::var("VERLATO_DIFF_ENGINE")
        .ok()
        .filter(|v| !v.trim().is_empty());
    normalize_diff_engine(
        requested
            .map(str::to_owned)
            .or(env)
            .or(configured.map(str::to_owned))
            .as_deref()
            .unwrap_or(DEFAULT_DIFF_ENGINE),
    )
}

pub fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

// ---------------------------------------------------------------------------
// digest model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolChange {
    pub name: String,
    pub change: String,
    pub file: String,
    #[serde(default)]
    pub node_type: String,
    #[serde(default)]
    pub old_name: Option<String>,
    #[serde(default)]
    pub refactoring_kind: Option<String>,
    /// Who can see the symbol (`crate::visibility`): `exported`, `public`, `private`, `local`,
    /// `internal`, `data`, or empty when unknown. Since digest `v5`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub visibility: String,
}

/// A semver-rule finding for a declarative file (`crate::rules`, issue #24): a definition that
/// was renamed, removed, added, changed type or became required, and the release level its
/// language's ruleset gives that.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModelChange {
    /// The qualified definition (`users.email`, `aws_instance.web`), its new name if renamed.
    pub symbol: String,
    /// `renamed`, `removed`, `added`, `type_changed` or `made_required`.
    pub change: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_symbol: Option<String>,
    /// The type before and after a type change (bounded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The rule that fired: `removed`, `renamed`, `added_required`, `made_required`,
    /// `type_narrowed`, `type_changed`, `type_widened`, `added_optional` or `added`.
    pub rule: String,
    /// The release level the ruleset gives the rule: `major`, `minor`, `patch` or `none`.
    pub bump: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileSemantics {
    pub path: String,
    pub old_path: String,
    #[serde(default)]
    pub language: String,
    #[serde(default = "modified")]
    pub lifecycle: String,
    #[serde(default)]
    pub group_counts: BTreeMap<String, u64>,
    #[serde(default)]
    pub meaningful_change_types: BTreeMap<String, u64>,
    #[serde(default)]
    pub style_only: bool,
    #[serde(default)]
    pub has_semantic_changes: bool,
    #[serde(default)]
    pub is_fallback: bool,
    #[serde(default)]
    pub refactorings: Vec<String>,
    #[serde(default)]
    pub symbols: Vec<SymbolChange>,
    #[serde(default)]
    pub guardrails: Vec<BTreeMap<String, String>>,
    #[serde(default)]
    pub parse_errors: Vec<String>,
    /// IntentumDiff's review-level changes (the semantic diff LLM prompts use instead of raw
    /// patches); same shape as the Python `semantic_diff_entries`.
    #[serde(default)]
    pub changes: Vec<Value>,
    /// Findings of the file language's semver ruleset (`crate::rules`). Since digest `v6`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_changes: Vec<ModelChange>,
}

fn modified() -> String {
    "modified".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnreviewedFile {
    pub path: String,
    pub reason: String,
    #[serde(default = "unreviewed")]
    pub kind: String,
}

fn unreviewed() -> String {
    "unreviewed".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommitSemantics {
    pub sha: String,
    pub parent_sha: Option<String>,
    #[serde(default = "engine_name")]
    pub engine: String,
    #[serde(default)]
    pub engine_version: String,
    #[serde(default = "digest_version")]
    pub digest_version: String,
    #[serde(default)]
    pub files: Vec<FileSemantics>,
    #[serde(default)]
    pub unreviewed: Vec<UnreviewedFile>,
    #[serde(default)]
    pub cross_file: Vec<Value>,
    #[serde(default)]
    pub cross_file_error: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

fn engine_name() -> String {
    "intentumdiff".to_owned()
}
fn digest_version() -> String {
    SEMANTIC_DIGEST_VERSION.to_owned()
}

impl CommitSemantics {
    pub fn new(sha: &str, parent_sha: Option<&str>, engine_version: &str) -> Self {
        Self {
            sha: sha.to_owned(),
            parent_sha: parent_sha.map(str::to_owned),
            engine: engine_name(),
            engine_version: engine_version.to_owned(),
            digest_version: digest_version(),
            files: Vec::new(),
            unreviewed: Vec::new(),
            cross_file: Vec::new(),
            cross_file_error: None,
            error: None,
        }
    }
}

// ---------------------------------------------------------------------------
// digest extraction from an engine review (JSON)
// ---------------------------------------------------------------------------

fn identifier() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z_$@][\w$@.:\-]{0,119}$").unwrap())
}

fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn node_name(node: &Value) -> String {
    str_field(node, "label").trim().to_owned()
}

/// The name a definition is reported under. Terraform blocks are labelled with their block
/// type and labels (`resource aws_instance web`); they are named by the address Terraform
/// itself uses (`aws_instance.web`, `data.aws_ami.base`, `module.net`, `var.region`,
/// `output.ip`), so they qualify as symbols. Every other label is used as it is.
fn definition_name(language: &str, node: &Value) -> String {
    let label = node_name(node);
    if !crate::visibility::is_hcl(language) {
        return label;
    }
    crate::visibility::terraform_address(&label).unwrap_or(label)
}

/// The old and new definition of a MODIFICATION that changed a definition's name, keeping its
/// node type.
fn relabelled_definition<'a>(language: &str, change: &'a Value) -> Option<(&'a Value, &'a Value)> {
    if str_field(change, "change_type") != "MODIFICATION" {
        return None;
    }
    let old = change.get("old_node").filter(|n| n.is_object())?;
    let new = change.get("new_node").filter(|n| n.is_object())?;
    (is_definition(language, Some(old))
        && is_definition(language, Some(new))
        && str_field(old, "node_type") == str_field(new, "node_type")
        && definition_name(language, old) != definition_name(language, new))
    .then_some((old, new))
}

/// IntentumDiff attaches privacy-safe NodeFacts only to definition nodes; data-format nodes
/// whose label is their node type or an index (`pair`, `[5]`) are not named symbols.
fn is_definition(language: &str, node: Option<&Value>) -> bool {
    let Some(node) = node.filter(|n| n.is_object()) else {
        return false;
    };
    if !node.get("facts").is_some_and(Value::is_object) {
        return false;
    }
    let name = definition_name(language, node);
    identifier().is_match(&name) && name != str_field(node, "node_type")
}

fn param_count(node: Option<&Value>) -> Option<i64> {
    node?.get("facts")?.get("param_count")?.as_i64()
}

fn change_type_group(change_type: &str) -> &'static str {
    match change_type {
        "MOVE" | "MOVE_TO_MODULE" => "MOVED_CODE",
        "REFACTORING" | "CROSS_FILE_RENAME" | "SPLIT_MODULE" => "REFACTORING",
        "STYLE_ONLY" => "IGNORED_STYLE",
        "REORDER" => "NOISE_SUPPRESSED",
        _ => "MEANINGFUL_CHANGE",
    }
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    if !values.iter().any(|v| v == value) {
        values.push(value.to_owned());
    }
}

/// Reduce an engine `SemanticDiff`/`Review` JSON object to Verlato's digest.
pub fn digest_file_diff(
    review: &Value,
    path: &str,
    old_path: &str,
    lifecycle: Option<&str>,
    sources: Option<(&str, &str)>,
) -> FileSemantics {
    let empty = Vec::new();
    let changes = review
        .get("changes")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let groups = review
        .get("change_groups")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut group_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut meaningful_types: BTreeMap<String, u64> = BTreeMap::new();
    let mut refactorings: Vec<String> = Vec::new();
    let mut symbols: Vec<SymbolChange> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();

    let mut add_symbol = |symbol: SymbolChange, symbols: &mut Vec<SymbolChange>| {
        let identity = if symbol.change == "renamed" {
            format!(
                "{}->{}",
                symbol.old_name.clone().unwrap_or_default(),
                symbol.name
            )
        } else {
            symbol.name.clone()
        };
        let key = (symbol.change.clone(), identity);
        if seen.contains(&key) || symbols.len() >= MAX_SYMBOLS_PER_FILE {
            return;
        }
        seen.push(key);
        symbols.push(symbol);
    };

    for group in groups {
        let kind = str_field(group, "kind").to_owned();
        *group_counts.entry(kind.clone()).or_default() += 1;
        let group_refactoring = str_field(group, "refactoring_kind");
        if !group_refactoring.is_empty() {
            push_unique(&mut refactorings, group_refactoring);
        }
        if kind != "MEANINGFUL_CHANGE" {
            continue;
        }
        for index in group
            .get("raw_change_indices")
            .and_then(Value::as_array)
            .unwrap_or(&empty)
        {
            if let Some(change) = index.as_u64().and_then(|i| changes.get(i as usize)) {
                *meaningful_types
                    .entry(str_field(change, "change_type").to_owned())
                    .or_default() += 1;
            }
        }
    }

    if groups.is_empty() && !changes.is_empty() {
        // Whole-file additions/deletions carry raw changes without review-level groups.
        for change in changes {
            let change_type = str_field(change, "change_type");
            let kind = change_type_group(change_type);
            *group_counts.entry(kind.to_owned()).or_default() += 1;
            if kind == "MEANINGFUL_CHANGE" {
                *meaningful_types.entry(change_type.to_owned()).or_default() += 1;
            }
        }
    }

    let language = str_field(review, "language");
    for change in changes {
        let change_type = str_field(change, "change_type");
        let old_node = change.get("old_node").filter(|n| n.is_object());
        let new_node = change.get("new_node").filter(|n| n.is_object());
        let refactoring_kind = str_field(change, "refactoring_kind");
        let symbol = |name: String,
                      change: &str,
                      node: &Value,
                      old_name: Option<String>,
                      refactoring: Option<String>| {
            // A removed definition is read in the old source, the others in the new one.
            let source = sources.map(|(old, new)| if change == "removed" { old } else { new });
            let visibility = match source {
                Some(source) => crate::visibility::of(language, &name, Some(node), source),
                None if crate::visibility::is_data_language(language) => {
                    crate::visibility::of_data(language, Some(node))
                }
                None => "",
            };
            SymbolChange {
                name,
                change: change.into(),
                file: path.into(),
                node_type: str_field(node, "node_type").into(),
                old_name,
                refactoring_kind: refactoring,
                visibility: visibility.into(),
            }
        };
        let name = |node: &Value| definition_name(language, node);
        if change_type == "ADDITION" && is_definition(language, new_node) {
            let node = new_node.unwrap();
            add_symbol(symbol(name(node), "added", node, None, None), &mut symbols);
        } else if change_type == "DELETION" && is_definition(language, old_node) {
            let node = old_node.unwrap();
            add_symbol(
                symbol(name(node), "removed", node, None, None),
                &mut symbols,
            );
        } else if let (true, Some(old), Some(new)) =
            (refactoring_kind.starts_with("RENAME"), old_node, new_node)
        {
            if name(old) != name(new) {
                add_symbol(
                    symbol(
                        name(new),
                        "renamed",
                        new,
                        Some(name(old)),
                        Some(refactoring_kind.into()),
                    ),
                    &mut symbols,
                );
            }
        } else if let Some((old, new)) = relabelled_definition(language, change) {
            // The engine pairs a definition whose name changed as one MODIFICATION when it
            // recognises no RENAME refactoring (declarative blocks such as a data-model column;
            // issue #23). A definition of the same kind under a new name is a rename: whatever
            // used the old name breaks.
            add_symbol(
                symbol(name(new), "renamed", new, Some(name(old)), None),
                &mut symbols,
            );
        } else if refactoring_kind == "CHANGE_SIGNATURE" && is_definition(language, new_node) {
            let node = new_node.unwrap();
            add_symbol(
                symbol(
                    name(node),
                    signature_change_kind(old_node, new_node, sources),
                    node,
                    None,
                    Some(refactoring_kind.into()),
                ),
                &mut symbols,
            );
        }
    }

    let guardrails = review
        .get("guardrail_violations")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
        .iter()
        .map(|violation| {
            let file = str_field(violation, "file");
            BTreeMap::from([
                (
                    "rule_id".to_owned(),
                    str_field(violation, "rule_id").to_owned(),
                ),
                (
                    "severity".to_owned(),
                    str_field(violation, "severity").to_owned(),
                ),
                (
                    "file".to_owned(),
                    if file.is_empty() {
                        path.to_owned()
                    } else {
                        file.to_owned()
                    },
                ),
                (
                    "semantic_path".to_owned(),
                    str_field(violation, "semantic_path").to_owned(),
                ),
                (
                    "message".to_owned(),
                    truncate_chars(str_field(violation, "message"), MAX_REASON_CHARS),
                ),
            ])
        })
        .collect();
    let semantic_changes = semantic_diff_entries(changes, groups, sources);
    let metadata_lifecycle = review
        .get("metadata")
        .and_then(|m| m.get("file_lifecycle"))
        .and_then(Value::as_str);
    FileSemantics {
        path: path.into(),
        old_path: old_path.into(),
        language: str_field(review, "language").into(),
        lifecycle: metadata_lifecycle
            .or(lifecycle)
            .unwrap_or("modified")
            .into(),
        group_counts,
        meaningful_change_types: meaningful_types,
        style_only: review
            .get("is_style_only")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        has_semantic_changes: review
            .get("has_semantic_changes")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_fallback: review
            .get("is_fallback")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        refactorings,
        symbols,
        guardrails,
        parse_errors: review
            .get("parse_errors")
            .and_then(Value::as_array)
            .unwrap_or(&empty)
            .iter()
            .take(5)
            .map(|e| truncate_chars(e.as_str().unwrap_or(&e.to_string()), MAX_REASON_CHARS))
            .collect(),
        changes: semantic_changes,
        model_changes: Vec::new(),
    }
}

/// A commit-index cross-file change in Verlato's digest shape (the fields the retired Python
/// implementation recorded). File-root `module` definitions are not symbols: core 0.0.3 still
/// pairs them across files and prefixes top-level names with `module.` (core #311).
pub fn digest_cross_file_change(change: &Value) -> Option<Value> {
    let kind = str_field(change, "symbol_kind");
    let kind = if kind.is_empty() {
        str_field(change, "node_type")
    } else {
        kind
    };
    if kind == "module" {
        return None;
    }
    let name = str_field(change, "symbol_name");
    let name = name.strip_prefix("module.").unwrap_or(name);
    Some(json!({
        "change_type": str_field(change, "change_type"),
        "symbol_name": name,
        "symbol_kind": kind,
        "old_file": str_field(change, "old_file"),
        "new_file": str_field(change, "new_file"),
        "confidence": change.get("confidence").and_then(Value::as_f64).unwrap_or(0.0),
    }))
}

const MAX_SEMANTIC_ENTRIES_PER_FILE: usize = 40;
const MAX_SEMANTIC_EDITS_PER_ENTRY: usize = 4;
const MAX_SEMANTIC_DETAIL_CHARS: usize = 160;
/// Source text of an added or deleted node (`after`/`before`), whitespace-collapsed.
const MAX_SEMANTIC_SNIPPET_CHARS: usize = 120;

/// Lines of a source file, split like Python's `bytes.splitlines` (`\n`, `\r\n`, `\r`).
pub(crate) fn source_lines(content: &str) -> Vec<&[u8]> {
    let bytes = content.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => {
                lines.push(&bytes[start..index]);
                start = index + 1;
            }
            b'\r' => {
                lines.push(&bytes[start..index]);
                if bytes.get(index + 1) == Some(&b'\n') {
                    index += 1;
                }
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    if start < bytes.len() {
        lines.push(&bytes[start..]);
    }
    lines
}

/// Whitespace-collapsed source text of `node` (engine positions are 0-based lines and UTF-8
/// byte columns), bounded to `MAX_SEMANTIC_SNIPPET_CHARS`.
fn node_source(node: Option<&Value>, lines: &[&[u8]]) -> Option<String> {
    node_text(node, lines, Some(MAX_SEMANTIC_SNIPPET_CHARS))
}

pub(crate) fn node_text(
    node: Option<&Value>,
    lines: &[&[u8]],
    limit: Option<usize>,
) -> Option<String> {
    let position = node?.get("position")?;
    let field = |key: &str| {
        position
            .get(key)
            .and_then(Value::as_u64)
            .map(|v| v as usize)
    };
    let (start_line, start_col) = (field("start_line")?, field("start_col")?);
    let (end_line, end_col) = (field("end_line")?, field("end_col")?);
    if start_line > end_line || end_line >= lines.len() {
        return None;
    }
    let slice = |line: &[u8], from: usize, to: usize| -> Vec<u8> {
        let to = to.min(line.len());
        line.get(from.min(to)..to).unwrap_or_default().to_vec()
    };
    let raw = if start_line == end_line {
        slice(lines[start_line], start_col, end_col)
    } else {
        let mut parts = vec![slice(lines[start_line], start_col, usize::MAX)];
        parts.extend(lines[start_line + 1..end_line].iter().map(|l| l.to_vec()));
        parts.push(slice(lines[end_line], 0, end_col));
        parts.join(&b'\n')
    };
    let text = String::from_utf8_lossy(&raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return None;
    }
    if let Some(limit) = limit {
        if text.chars().count() > limit {
            let cut: String = text.chars().take(limit - 3).collect();
            return Some(format!("{}...", cut.trim_end()));
        }
    }
    Some(text)
}

const MAX_PARAMETER_SCAN_CHARS: usize = 4000;

/// The whitespace-collapsed parameters of a definition's first parameter list, read from its
/// source text (`def f(a, b=1)`, `function f(a: number, b?: number)`).
fn parameter_list(definition: &str) -> Option<Vec<String>> {
    let open = definition.find('(')?;
    let mut pieces: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    // Open generic type-argument brackets (`List<T>`), tracked apart from `(`/`[`/`{` because `<`
    // and `>` are also operators (`limit=1 < 2`, `x << 1`, `->`, `=>`).
    let mut angles = 0usize;
    // Whether the current parameter has reached its default value (`=` outside any brackets).
    let mut in_default = false;
    let mut previous = ' ';
    let mut quote: Option<char> = None;
    let collapse = |piece: &str| piece.split_whitespace().collect::<Vec<_>>().join(" ");
    for ch in definition[open + 1..]
        .chars()
        .take(MAX_PARAMETER_SCAN_CHARS)
    {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        let after = previous;
        if !ch.is_whitespace() {
            previous = ch;
        }
        match ch {
            '"' | '\'' | '`' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            // A type argument list follows a type name; in a default value `<` is an operator.
            '<' if !in_default && (after.is_alphanumeric() || after == '_') => {
                depth += 1;
                angles += 1;
            }
            '>' if angles > 0 && after != '-' && after != '=' => {
                depth = depth.saturating_sub(1);
                angles -= 1;
            }
            // The `=` of an arrow type (`cb: (a: T) => U`) did not start a default value.
            '>' if after == '=' && depth == 0 => in_default = false,
            '=' if depth == 0 => in_default = true,
            ')' | ']' | '}' if depth == 0 => {
                pieces.push(current);
                return Some(
                    pieces
                        .iter()
                        .map(|p| collapse(p))
                        .filter(|p| !p.is_empty())
                        .collect(),
                );
            }
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                pieces.push(std::mem::take(&mut current));
                in_default = false;
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    None
}

/// A parameter callers may omit: it has a default (`x=1`, `x: int = 1`), is declared optional
/// (`x?: T`), or collects the remaining arguments (`*args`, `**kw`, `...rest`).
fn is_omittable_parameter(parameter: &str) -> bool {
    let name = parameter
        .split([':', '='])
        .next()
        .unwrap_or_default()
        .trim();
    parameter.starts_with('*')
        || parameter.starts_with("...")
        || name.ends_with('?')
        || parameter.contains('=')
}

fn fact(node: Option<&Value>, key: &str) -> Option<i64> {
    node?.get("facts")?.get(key)?.as_i64()
}

/// Classify an engine `CHANGE_SIGNATURE` (core #297). It is `extended` (compatible) only when
/// the required-parameter count is unchanged and every new parameter is omittable and appended
/// after the existing ones, so existing calls bind the same arguments; any other change of the
/// parameter shape is a `signature` change.
fn signature_change_kind(
    old: Option<&Value>,
    new: Option<&Value>,
    sources: Option<(&str, &str)>,
) -> &'static str {
    let required =
        |node: Option<&Value>| Some(fact(node, "param_count")? - fact(node, "default_count")?);
    let (Some(old_required), Some(new_required)) = (required(old), required(new)) else {
        return "signature";
    };
    let (Some(old_count), Some(new_count)) = (param_count(old), param_count(new)) else {
        return "signature";
    };
    if new_count <= old_count {
        return "signature";
    }
    let Some((old_source, new_source)) = sources else {
        return "signature";
    };
    let parameters = |node: Option<&Value>, source: &str| {
        let lines = source_lines(source);
        parameter_list(&node_text(node, &lines, None)?)
    };
    let (Some(old_params), Some(new_params)) =
        (parameters(old, old_source), parameters(new, new_source))
    else {
        return "signature";
    };
    // Variadic parameters can't take new parameters after them positionally: an extension
    // keeps the old list as an exact prefix, and the required count only grows by catch-alls.
    let appended = new_params.len() > old_params.len()
        && new_params[..old_params.len()] == old_params[..]
        && new_params[old_params.len()..]
            .iter()
            .all(|p| is_omittable_parameter(p));
    let added_variadic = new_params[old_params.len().min(new_params.len())..]
        .iter()
        .filter(|p| p.starts_with('*') || p.starts_with("..."))
        .count() as i64;
    if appended && new_required - added_variadic <= old_required {
        "extended"
    } else {
        "signature"
    }
}

fn semantic_group(kind: &str) -> Option<&'static str> {
    match kind {
        "MEANINGFUL_CHANGE" => Some("meaningful"),
        "REFACTORING" => Some("refactoring"),
        "MOVED_CODE" => Some("moved"),
        _ => None,
    }
}

fn identifier_or_null(value: &str, node_type: &str) -> Value {
    let text = value.trim();
    if identifier().is_match(text) && text != node_type {
        json!(text)
    } else {
        Value::Null
    }
}

fn node_identifier(node: Option<&Value>) -> Value {
    match node {
        Some(node) => identifier_or_null(&node_name(node), str_field(node, "node_type")),
        None => Value::Null,
    }
}

fn change_detail(change: &Value) -> String {
    let text_diff = str_field(change, "text_diff");
    let raw = if text_diff.is_empty() {
        str_field(change, "description")
    } else {
        text_diff
    };
    truncate_chars(
        &raw.split_whitespace().collect::<Vec<_>>().join(" "),
        MAX_SEMANTIC_DETAIL_CHARS,
    )
}

fn edit_of(change: &Value) -> Value {
    let old_node = change.get("old_node").filter(|n| n.is_object());
    let new_node = change.get("new_node").filter(|n| n.is_object());
    let node = new_node.or(old_node);
    let mut edit = json!({
        "change": str_field(change, "change_type"),
        "node": node.map(|n| str_field(n, "node_type")).unwrap_or(""),
        "name": node_identifier(node),
        "detail": change_detail(change),
    });
    if old_node.is_some() && new_node.is_some() {
        let old_name = node_identifier(old_node);
        if !old_name.is_null() && old_name != edit["name"] {
            edit["old_name"] = old_name;
        }
    }
    edit
}

fn object_node<'a>(change: &'a Value, key: &str) -> Option<&'a Value> {
    change.get(key).filter(|n| n.is_object())
}

/// IntentumDiff's review-level changes as compact semantic-diff entries (ports
/// `semantic_diff_entries` in `verlato/core/semantic.py`).
pub fn semantic_diff_entries(
    changes: &[Value],
    groups: &[Value],
    sources: Option<(&str, &str)>,
) -> Vec<Value> {
    let (old_lines, new_lines) = match sources {
        Some((old, new)) => (Some(source_lines(old)), Some(source_lines(new))),
        None => (None, None),
    };
    let mut entries = Vec::new();
    for group in groups {
        let Some(group_name) = semantic_group(str_field(group, "kind")) else {
            continue;
        };
        let labels_of = |key: &str| {
            group
                .get(key)
                .and_then(Value::as_array)
                .filter(|l| !l.is_empty())
                .cloned()
        };
        let labels = labels_of("new_labels")
            .or_else(|| labels_of("old_labels"))
            .unwrap_or_default();
        let old_labels = labels_of("old_labels").unwrap_or_default();
        let mut edits = Vec::new();
        for index in group
            .get("raw_change_indices")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let Some(change) = index.as_u64().and_then(|i| changes.get(i as usize)) else {
                continue;
            };
            let mut edit = edit_of(change);
            // IntentumDiff describes a modified statement as `old -> new` (core #300), but an
            // added or deleted definition only by its kind and name: attach its source text.
            if group_name == "meaningful" {
                let side = |key: &str, lines: &Option<Vec<&[u8]>>| {
                    lines
                        .as_deref()
                        .and_then(|lines| node_source(object_node(change, key), lines))
                };
                match str_field(change, "change_type") {
                    "ADDITION" => {
                        if let Some(after) = side("new_node", &new_lines) {
                            edit["after"] = json!(after);
                        }
                    }
                    "DELETION" => {
                        if let Some(before) = side("old_node", &old_lines) {
                            edit["before"] = json!(before);
                        }
                    }
                    _ => {}
                }
            }
            edits.push(edit);
            if edits.len() >= MAX_SEMANTIC_EDITS_PER_ENTRY {
                break;
            }
        }
        let first_label = |labels: &[Value]| {
            labels
                .first()
                .and_then(Value::as_str)
                .map(|l| identifier_or_null(l, ""))
                .unwrap_or(Value::Null)
        };
        let symbol = first_label(&labels);
        let old_symbol = first_label(&old_labels);
        let refactoring = str_field(group, "refactoring_kind");
        entries.push(json!({
            "group": group_name,
            "old_symbol": if !old_symbol.is_null() && old_symbol != symbol { old_symbol } else { Value::Null },
            "symbol": symbol,
            "refactoring": if refactoring.is_empty() { Value::Null } else { json!(refactoring) },
            "edits": edits,
        }));
        if entries.len() >= MAX_SEMANTIC_ENTRIES_PER_FILE {
            break;
        }
    }
    if groups.is_empty() {
        for change in changes.iter().take(MAX_SEMANTIC_ENTRIES_PER_FILE) {
            entries.push(json!({
                "group": "meaningful",
                "symbol": null,
                "old_symbol": null,
                "refactoring": null,
                "edits": [edit_of(change)],
            }));
        }
    }
    entries
}

// ---------------------------------------------------------------------------
// group-level evidence
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticEvidence {
    pub engine: String,
    pub engine_version: String,
    pub verdict: String,
    pub complete: bool,
    pub files_reviewed: usize,
    pub files_unreviewed: usize,
    pub group_counts: BTreeMap<String, u64>,
    pub languages: Vec<String>,
    pub style_only_files: Vec<String>,
    pub refactor_only_files: Vec<String>,
    pub meaningful_files: Vec<String>,
    pub added_symbols: Vec<String>,
    pub removed_symbols: Vec<String>,
    pub renamed_symbols: Vec<String>,
    pub signature_changes: Vec<String>,
    pub refactorings: Vec<String>,
    pub cross_file: Vec<Value>,
    pub guardrails: Vec<BTreeMap<String, String>>,
    pub unreviewed: Vec<BTreeMap<String, String>>,
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub summary: String,
    /// Definitions whose only signature change is added optional (defaulted) parameters.
    #[serde(default)]
    pub extended_signatures: Vec<String>,
    /// Removed, renamed, re-signatured and extended entries no caller can see (locals, private
    /// and non-exported symbols, document headings, data keys): never possible API breaks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub non_api_symbols: Vec<String>,
    /// Semver-rule findings for declarative files (issue #24), highest level first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_changes: Vec<ModelChange>,
    /// The highest release level any finding implies (`major`, `minor`, `patch`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_bump: Option<String>,
}

impl SemanticEvidence {
    /// Public-looking symbols removed, renamed or re-signatured outside tests. A file with
    /// semver-rule findings is left out: its ruleset has decided what those changes mean.
    pub fn api_break_candidates(&self) -> Vec<String> {
        self.removed_symbols
            .iter()
            .chain(&self.renamed_symbols)
            .chain(&self.signature_changes)
            .filter(|entry| !self.non_api_symbols.contains(entry))
            .filter(|entry| !self.ruled(entry))
            .filter(|entry| {
                let (symbol, path) = entry.split_once(" in ").unwrap_or((entry.as_str(), ""));
                let bare = symbol
                    .rsplit(" -> ")
                    .next()
                    .unwrap_or("")
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .trim();
                !bare.is_empty()
                    && !bare.starts_with('_')
                    && !(!path.is_empty() && is_test_path(path))
            })
            .cloned()
            .collect()
    }

    /// Whether an evidence entry (`name in path`) is in a file with semver-rule findings.
    pub fn ruled(&self, entry: &str) -> bool {
        let path = entry.rsplit_once(" in ").map_or("", |(_, path)| path);
        !path.is_empty() && self.model_changes.iter().any(|c| c.file == path)
    }

    /// The semver-rule findings that set the given release level.
    pub fn deciding_model_changes(&self, level: &str) -> Vec<&ModelChange> {
        self.model_changes
            .iter()
            .filter(|c| c.bump == level)
            .collect()
    }
}

/// Aggregate per-commit digests into one evidence block restricted to `paths`.
/// Returns `None` when no commit carries a digest (the git engine was used).
pub fn build_semantic_evidence<'a>(
    digests: impl IntoIterator<Item = &'a CommitSemantics>,
    paths: Option<&[String]>,
) -> Option<SemanticEvidence> {
    let digests: Vec<&CommitSemantics> = digests.into_iter().collect();
    if digests.is_empty() {
        return None;
    }
    let owned = |path: &str, old_path: &str| match paths {
        None => true,
        Some(filter) => filter
            .iter()
            .any(|p| p == path || (!old_path.is_empty() && p == old_path)),
    };

    let mut group_counts: BTreeMap<String, u64> =
        GROUP_KINDS.iter().map(|k| ((*k).to_owned(), 0)).collect();
    let mut meaningful_types: BTreeMap<String, u64> = BTreeMap::new();
    let mut reviewed: indexmap::IndexMap<String, &FileSemantics> = indexmap::IndexMap::new();
    let mut unreviewed_files: indexmap::IndexMap<String, &UnreviewedFile> =
        indexmap::IndexMap::new();
    let (mut added, mut removed, mut renamed, mut signatures) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut extended: Vec<String> = Vec::new();
    let mut non_api: Vec<String> = Vec::new();
    // Files whose definitions changed parameter shape: the engine files that under REFACTORING
    // (core #297), but it changes how callers use the file.
    let mut signature_files: Vec<String> = Vec::new();
    let mut refactorings: Vec<String> = Vec::new();
    let mut cross_file: Vec<Value> = Vec::new();
    let mut guardrails: Vec<BTreeMap<String, String>> = Vec::new();
    let (mut errors, mut notes) = (Vec::new(), Vec::new());
    let mut file_meaningful: HashMap<String, u64> = HashMap::new();
    let mut file_structural: HashMap<String, u64> = HashMap::new();
    let mut file_style: HashMap<String, bool> = HashMap::new();
    let mut model_changes: Vec<ModelChange> = Vec::new();

    for digest in &digests {
        let short: String = digest.sha.chars().take(12).collect();
        if let Some(error) = &digest.error {
            errors.push(format!("{short}: {error}"));
        }
        if let Some(note) = &digest.cross_file_error {
            notes.push(format!("{short}: cross-file analysis: {note}"));
        }
        for file in &digest.files {
            if !owned(&file.path, &file.old_path) {
                continue;
            }
            reviewed.insert(file.path.clone(), file);
            for (kind, count) in &file.group_counts {
                *group_counts.entry(kind.clone()).or_default() += count;
            }
            for (kind, count) in &file.meaningful_change_types {
                *meaningful_types.entry(kind.clone()).or_default() += count;
            }
            let count = |k: &str| file.group_counts.get(k).copied().unwrap_or(0);
            *file_meaningful.entry(file.path.clone()).or_default() += count("MEANINGFUL_CHANGE");
            *file_structural.entry(file.path.clone()).or_default() +=
                count("REFACTORING") + count("MOVED_CODE");
            let style = file.style_only || !file.has_semantic_changes;
            let entry = file_style.entry(file.path.clone()).or_insert(true);
            *entry = *entry && style;
            for symbol in &file.symbols {
                let label = format!("{} in {}", symbol.name, symbol.file);
                if crate::visibility::is_hidden(&symbol.visibility) {
                    let entry = match symbol.change.as_str() {
                        "renamed" => format!(
                            "{} -> {} in {}",
                            symbol.old_name.as_deref().unwrap_or("?"),
                            symbol.name,
                            symbol.file
                        ),
                        _ => label.clone(),
                    };
                    push_unique(&mut non_api, &entry);
                }
                match symbol.change.as_str() {
                    "added" => push_unique(&mut added, &label),
                    "removed" => push_unique(&mut removed, &label),
                    "renamed" => push_unique(
                        &mut renamed,
                        &format!(
                            "{} -> {} in {}",
                            symbol.old_name.as_deref().unwrap_or("?"),
                            symbol.name,
                            symbol.file
                        ),
                    ),
                    "signature" => {
                        push_unique(&mut signatures, &label);
                        push_unique(&mut signature_files, &file.path);
                    }
                    "extended" => {
                        push_unique(&mut extended, &label);
                        push_unique(&mut signature_files, &file.path);
                    }
                    _ => {}
                }
            }
            for change in &file.model_changes {
                if !model_changes.contains(change) {
                    model_changes.push(change.clone());
                }
            }
            for kind in &file.refactorings {
                push_unique(&mut refactorings, kind);
            }
            for violation in &file.guardrails {
                let mut violation = violation.clone();
                if violation.get("file").is_none_or(String::is_empty) {
                    violation.insert("file".into(), file.path.clone());
                }
                guardrails.push(violation);
            }
        }
        for item in &digest.unreviewed {
            // Every revision counts: a path reviewed in one commit but not another is still
            // partially unreviewed, so the group must not be reported as complete.
            if owned(&item.path, "") {
                unreviewed_files.insert(item.path.clone(), item);
            }
        }
        for change in &digest.cross_file {
            let old_file = str_field(change, "old_file");
            let new_file = str_field(change, "new_file");
            if (owned(old_file, "") || owned(new_file, "")) && cross_file.len() < MAX_CROSS_FILE {
                cross_file.push(change.clone());
            }
        }
    }

    let churn: Vec<String> = added
        .iter()
        .filter(|a| removed.contains(a))
        .cloned()
        .collect();
    added.retain(|a| !churn.contains(a));
    removed.retain(|r| !churn.contains(r));

    let mut meaningful_files: Vec<String> = file_meaningful
        .iter()
        .filter(|(p, c)| **c > 0 || signature_files.contains(p))
        .map(|(p, _)| p.clone())
        .collect();
    meaningful_files.sort();
    let mut refactor_only_files: Vec<String> = reviewed
        .keys()
        .filter(|p| {
            file_meaningful.get(*p).copied().unwrap_or(0) == 0
                && file_structural.get(*p).copied().unwrap_or(0) > 0
                && !signature_files.contains(*p)
        })
        .cloned()
        .collect();
    refactor_only_files.sort();
    let mut style_only_files: Vec<String> = reviewed
        .keys()
        .filter(|p| {
            file_meaningful.get(*p).copied().unwrap_or(0) == 0
                && file_structural.get(*p).copied().unwrap_or(0) == 0
                && file_style.get(*p).copied().unwrap_or(false)
        })
        .cloned()
        .collect();
    style_only_files.sort();

    let structural =
        group_counts["REFACTORING"] + group_counts["MOVED_CODE"] + cross_file.len() as u64;
    let verdict = verdict(
        reviewed.len(),
        group_counts["MEANINGFUL_CHANGE"],
        structural,
        &meaningful_types,
        &removed,
        &signatures,
        !extended.is_empty(),
    );
    // Only removals, renames and signature changes can be API breaks, and optional parameters
    // are only news for callers (churned entries are gone).
    non_api.retain(|entry| {
        removed.contains(entry)
            || renamed.contains(entry)
            || signatures.contains(entry)
            || extended.contains(entry)
    });
    let mut languages: Vec<String> = reviewed
        .values()
        .map(|f| f.language.clone())
        .filter(|l| !l.is_empty())
        .collect();
    languages.sort();
    languages.dedup();
    let truncate = |mut v: Vec<String>| {
        v.truncate(MAX_EVIDENCE_SYMBOLS);
        v
    };
    // A definition added and removed again within the range never reached a release.
    let churned: Vec<(String, String)> = model_changes
        .iter()
        .filter(|c| c.change == "removed")
        .filter(|r| {
            model_changes
                .iter()
                .any(|a| a.change == "added" && a.symbol == r.symbol && a.file == r.file)
        })
        .map(|c| (c.symbol.clone(), c.file.clone()))
        .collect();
    model_changes.retain(|c| {
        !(matches!(c.change.as_str(), "added" | "removed")
            && churned.contains(&(c.symbol.clone(), c.file.clone())))
    });
    // Highest level first; a stable order within a level.
    model_changes.sort_by(|a, b| {
        crate::rules::level_rank(&b.bump)
            .cmp(&crate::rules::level_rank(&a.bump))
            .then_with(|| a.cmp(b))
    });
    model_changes.truncate(MAX_MODEL_CHANGES);
    let rule_bump = model_changes
        .first()
        .map(|c| c.bump.clone())
        .filter(|level| crate::rules::level_rank(level) > 0);
    let mut evidence = SemanticEvidence {
        engine: "intentumdiff".into(),
        engine_version: digests
            .iter()
            .map(|d| d.engine_version.clone())
            .find(|v| !v.is_empty())
            .unwrap_or_default(),
        verdict: verdict.into(),
        complete: unreviewed_files.is_empty() && digests.iter().all(|d| d.error.is_none()),
        files_reviewed: reviewed.len(),
        files_unreviewed: unreviewed_files.len(),
        group_counts: group_counts.into_iter().filter(|(_, c)| *c > 0).collect(),
        languages,
        style_only_files,
        refactor_only_files,
        meaningful_files,
        added_symbols: truncate(added),
        removed_symbols: truncate(removed),
        renamed_symbols: truncate(renamed),
        extended_signatures: truncate(
            extended
                .into_iter()
                .filter(|e| !signatures.contains(e))
                .collect(),
        ),
        non_api_symbols: non_api,
        signature_changes: truncate(signatures),
        refactorings,
        cross_file,
        guardrails,
        unreviewed: unreviewed_files
            .values()
            .map(|u| {
                BTreeMap::from([
                    ("path".to_owned(), u.path.clone()),
                    ("kind".to_owned(), u.kind.clone()),
                    ("reason".to_owned(), u.reason.clone()),
                ])
            })
            .collect(),
        errors,
        notes,
        summary: String::new(),
        model_changes,
        rule_bump,
    };
    evidence.summary = render_semantic_summary(&evidence);
    Some(evidence)
}

fn verdict(
    reviewed: usize,
    meaningful: u64,
    structural: u64,
    meaningful_types: &BTreeMap<String, u64>,
    removed: &[String],
    signatures: &[String],
    extended: bool,
) -> &'static str {
    if reviewed == 0 {
        return "unreviewed";
    }
    // The engine files a parameter-shape change under REFACTORING (core #297), but it is not
    // behavior-preserving: a signature change is behavioral, an appended optional parameter
    // additive.
    if meaningful == 0 && !signatures.is_empty() {
        return "behavioral";
    }
    if meaningful == 0 && extended {
        return "additive";
    }
    if meaningful == 0 && structural == 0 {
        return "style-only";
    }
    if meaningful == 0 {
        return "refactor-only";
    }
    let non_additive = meaningful_types
        .iter()
        .any(|(kind, count)| kind != "ADDITION" && *count > 0);
    if !non_additive && removed.is_empty() && signatures.is_empty() {
        "additive"
    } else {
        "behavioral"
    }
}

fn verdict_text(verdict: &str) -> &str {
    match verdict {
        "style-only" => "formatting/style-only (no semantic change)",
        "refactor-only" => "behavior-preserving refactoring/moves only",
        "additive" => "additive changes only",
        "behavioral" => "behavioral changes",
        "unreviewed" => "not semantically reviewed",
        other => other,
    }
}

fn group_label(kind: &str) -> &str {
    match kind {
        "MEANINGFUL_CHANGE" => "meaningful",
        "REFACTORING" => "refactoring",
        "MOVED_CODE" => "moved",
        "IGNORED_STYLE" => "style",
        "NOISE_SUPPRESSED" => "noise",
        other => other,
    }
}

fn symbol_list(entries: &[String]) -> String {
    let limit = 5;
    let names: Vec<&str> = entries
        .iter()
        .take(limit)
        .map(|e| e.split(" in ").next().unwrap_or(e))
        .collect();
    let mut text = names.join(", ");
    if entries.len() > limit {
        text.push_str(&format!(" (+{} more)", entries.len() - limit));
    }
    text
}

/// Deterministic, privacy-safe rendering of the evidence (matches the Python text).
pub fn render_semantic_summary(evidence: &SemanticEvidence) -> String {
    let mut parts = vec![
        format!(
            "IntentumDiff semantic review: {}",
            verdict_text(&evidence.verdict)
        ),
        format!(
            "{} file(s) reviewed{}",
            evidence.files_reviewed,
            if evidence.files_unreviewed > 0 {
                format!(", {} unreviewed", evidence.files_unreviewed)
            } else {
                String::new()
            }
        ),
    ];
    let groups: Vec<String> = GROUP_KINDS
        .iter()
        .filter_map(|kind| {
            evidence
                .group_counts
                .get(*kind)
                .filter(|c| **c > 0)
                .map(|c| format!("{}:{c}", group_label(kind)))
        })
        .collect();
    if !groups.is_empty() {
        parts.push(format!("groups: {}", groups.join(", ")));
    }
    for (label, entries) in [
        ("added", &evidence.added_symbols),
        ("removed", &evidence.removed_symbols),
        ("renamed", &evidence.renamed_symbols),
        ("signature changed", &evidence.signature_changes),
        (
            "optional parameters added (compatible)",
            &evidence.extended_signatures,
        ),
        (
            "possible API break (public symbol removed, renamed or re-signatured; callers may need updating)",
            &evidence.api_break_candidates(),
        ),
    ] {
        if !entries.is_empty() {
            parts.push(format!("{label}: {}", symbol_list(entries)));
        }
    }
    if !evidence.model_changes.is_empty() {
        let findings: Vec<String> = evidence
            .model_changes
            .iter()
            .take(5)
            .map(|c| {
                format!(
                    "{} ({})",
                    crate::rules::reason_phrase(c).replace('`', ""),
                    c.bump
                )
            })
            .collect();
        let more = evidence.model_changes.len().saturating_sub(5);
        let mut text = findings.join(", ");
        if more > 0 {
            text.push_str(&format!(" (+{more} more)"));
        }
        parts.push(format!(
            "semver rules: {}{text}",
            evidence
                .rule_bump
                .as_deref()
                .map(|level| format!("{level}; "))
                .unwrap_or_default()
        ));
    }
    if !evidence.cross_file.is_empty() {
        let moved: Vec<String> = evidence
            .cross_file
            .iter()
            .take(4)
            .map(|c| {
                format!(
                    "{} ({})",
                    str_field(c, "symbol_name"),
                    str_field(c, "change_type").to_lowercase().replace('_', " ")
                )
            })
            .collect();
        parts.push(format!("cross-file: {}", moved.join(", ")));
    }
    if !evidence.style_only_files.is_empty() {
        parts.push(format!(
            "style-only files: {}",
            evidence
                .style_only_files
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !evidence.guardrails.is_empty() {
        let mut rules: Vec<String> = evidence
            .guardrails
            .iter()
            .map(|g| {
                format!(
                    "{} ({})",
                    g.get("rule_id").cloned().unwrap_or_default(),
                    g.get("severity").cloned().unwrap_or_default()
                )
            })
            .collect();
        rules.sort();
        rules.dedup();
        rules.truncate(3);
        parts.push(format!("guardrails: {}", rules.join(", ")));
    }
    parts.join("; ")
}

/// Compact block for model-facing evidence payloads (Python `semantic_prompt_payload`).
pub fn semantic_prompt_payload(evidence: &SemanticEvidence) -> Value {
    let names = |entries: &[String]| -> Vec<String> {
        entries
            .iter()
            .map(|e| e.split(" in ").next().unwrap_or(e).to_owned())
            .collect()
    };
    let mut rules: Vec<String> = evidence
        .guardrails
        .iter()
        .filter_map(|g| g.get("rule_id").cloned())
        .collect();
    rules.sort();
    rules.dedup();
    let mut value = json!({
        "engine": evidence.engine,
        "engine_version": evidence.engine_version,
        "verdict": evidence.verdict,
        "complete": evidence.complete,
        "group_counts": evidence.group_counts,
        "added_symbols": names(&evidence.added_symbols),
        "removed_symbols": names(&evidence.removed_symbols),
        "renamed_symbols": names(&evidence.renamed_symbols),
        "signature_changes": names(&evidence.signature_changes),
        "extended_signatures": names(&evidence.extended_signatures),
        "api_break_candidates": names(&evidence.api_break_candidates()),
        "refactorings": evidence.refactorings,
        "style_only_files": evidence.style_only_files,
        "guardrail_rules": rules,
        "summary": evidence.summary,
    });
    if !evidence.model_changes.is_empty() {
        value["model_changes"] = json!(evidence.model_changes);
        value["rule_bump"] = json!(evidence.rule_bump);
    }
    value
}

// ---------------------------------------------------------------------------
// cache
// ---------------------------------------------------------------------------

/// JSON cache of commit digests keyed by `parent..sha@engine-version` (shared format with the
/// Python implementation; keys differ because the engine versions differ).
pub struct SemanticCache {
    path: Option<PathBuf>,
    entries: Mutex<Option<Map<String, Value>>>,
    dirty: Mutex<bool>,
}

impl SemanticCache {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            entries: Mutex::new(None),
            dirty: Mutex::new(false),
        }
    }

    fn load(&self) -> std::sync::MutexGuard<'_, Option<Map<String, Value>>> {
        let mut guard = self.entries.lock().unwrap();
        if guard.is_none() {
            let mut entries = Map::new();
            if let Some(path) = &self.path {
                if let Ok(text) = std::fs::read_to_string(path) {
                    if let Ok(raw) = serde_json::from_str::<Value>(&text) {
                        if raw.get("digest_version").and_then(Value::as_str)
                            == Some(SEMANTIC_DIGEST_VERSION)
                        {
                            if let Some(stored) = raw.get("entries").and_then(Value::as_object) {
                                entries = stored.clone();
                            }
                        }
                    }
                }
            }
            *guard = Some(entries);
        }
        guard
    }

    pub fn get(&self, key: &str) -> Option<CommitSemantics> {
        let guard = self.load();
        serde_json::from_value(guard.as_ref()?.get(key)?.clone()).ok()
    }

    pub fn put(&self, key: &str, digest: &CommitSemantics) {
        let mut guard = self.load();
        if let (Some(entries), Ok(value)) = (guard.as_mut(), serde_json::to_value(digest)) {
            entries.insert(key.to_owned(), value);
            *self.dirty.lock().unwrap() = true;
        }
    }

    pub fn flush(&self) {
        let Some(path) = &self.path else { return };
        if !*self.dirty.lock().unwrap() {
            return;
        }
        let guard = self.load();
        let payload = json!({"digest_version": SEMANTIC_DIGEST_VERSION, "entries": guard.as_ref().cloned().unwrap_or_default()});
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
        if std::fs::write(&tmp, payload.to_string()).is_ok() && std::fs::rename(&tmp, path).is_ok()
        {
            *self.dirty.lock().unwrap() = false;
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

pub fn cache_from_env(configured: &str) -> Option<SemanticCache> {
    let path =
        std::env::var("VERLATO_SEMANTIC_CACHE_PATH").unwrap_or_else(|_| configured.to_owned());
    if path.is_empty() || path.eq_ignore_ascii_case("off") {
        None
    } else {
        Some(SemanticCache::new(Some(Path::new(&path).to_path_buf())))
    }
}

// ---------------------------------------------------------------------------
// semantic diff records (what LLM prompts receive instead of raw patches)
// ---------------------------------------------------------------------------

/// Edit fields that can contain source content: kept only at the detailed privacy level.
const SOURCE_EDIT_KEYS: &[&str] = &["detail", "before", "after"];

/// IntentumDiff's semantic diff for a change group: one record per (commit, file), plus the
/// files the engine could not review (ports `build_semantic_diff`).
pub fn build_semantic_diff<'a>(
    digests: impl IntoIterator<Item = &'a CommitSemantics>,
    paths: Option<&[String]>,
) -> Vec<Value> {
    let owned = |path: &str, old_path: &str| match paths {
        None => true,
        Some(paths) => {
            paths.iter().any(|p| p == path)
                || (!old_path.is_empty() && paths.iter().any(|p| p == old_path))
        }
    };
    let mut records = Vec::new();
    for digest in digests {
        let short: String = digest.sha.chars().take(12).collect();
        for file in &digest.files {
            if !owned(&file.path, &file.old_path) {
                continue;
            }
            let mut record = Map::new();
            record.insert("path".into(), json!(file.path));
            record.insert("commit".into(), json!(short));
            record.insert("language".into(), json!(file.language));
            record.insert("lifecycle".into(), json!(file.lifecycle));
            record.insert(
                "style_only".into(),
                json!(file.style_only || !file.has_semantic_changes),
            );
            record.insert("group_counts".into(), json!(file.group_counts));
            record.insert("changes".into(), json!(file.changes));
            if !file.old_path.is_empty() && file.old_path != file.path {
                record.insert("old_path".into(), json!(file.old_path));
            }
            if !file.guardrails.is_empty() {
                let mut rules: Vec<String> = file
                    .guardrails
                    .iter()
                    .map(|g| g.get("rule_id").cloned().unwrap_or_else(|| "None".into()))
                    .collect();
                rules.sort();
                rules.dedup();
                record.insert("guardrails".into(), json!(rules));
            }
            records.push(Value::Object(record));
        }
        for item in &digest.unreviewed {
            if owned(&item.path, "") {
                records.push(json!({
                    "path": item.path,
                    "commit": short,
                    "unreviewed": item.kind,
                    "reason": item.reason,
                }));
            }
        }
    }
    records
}

fn present(value: &Value) -> bool {
    !matches!(value, Value::Null) && value.as_str() != Some("")
}

/// Apply the privacy detail level (ports `semantic_diff_for_prompt`): `detailed` keeps the
/// engine's change descriptions and source snippets; otherwise only structure and names remain.
pub fn semantic_diff_for_prompt(records: &[Value], detailed: bool) -> Vec<Value> {
    records
        .iter()
        .map(|record| {
            let Some(object) = record.as_object() else {
                return record.clone();
            };
            let mut copy: Map<String, Value> = object
                .iter()
                .filter(|(k, _)| k.as_str() != "changes")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if let Some(changes) = object.get("changes").and_then(Value::as_array) {
                let prepared: Vec<Value> = changes
                    .iter()
                    .map(|entry| {
                        let empty = Map::new();
                        let entry = entry.as_object().unwrap_or(&empty);
                        let edits: Vec<Value> = entry
                            .get("edits")
                            .and_then(Value::as_array)
                            .map(|edits| {
                                edits
                                    .iter()
                                    .map(|edit| {
                                        let kept: Map<String, Value> = edit
                                            .as_object()
                                            .map(|e| {
                                                e.iter()
                                                    .filter(|(k, v)| {
                                                        present(v)
                                                            && (detailed
                                                                || !SOURCE_EDIT_KEYS
                                                                    .contains(&k.as_str()))
                                                    })
                                                    .map(|(k, v)| (k.clone(), v.clone()))
                                                    .collect()
                                            })
                                            .unwrap_or_default();
                                        Value::Object(kept)
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        let mut header: Map<String, Value> = entry
                            .iter()
                            .filter(|(k, v)| k.as_str() != "edits" && present(v))
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect();
                        header.insert("edits".into(), Value::Array(edits));
                        Value::Object(header)
                    })
                    .collect();
                copy.insert("changes".into(), Value::Array(prepared));
            }
            Value::Object(copy)
        })
        .collect()
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn render_edit(edit: &Value, detailed: bool) -> String {
    let mut text = text_of(edit, "change").to_lowercase();
    let node = text_of(edit, "node");
    if !node.is_empty() {
        text.push(' ');
        text.push_str(node);
    }
    let (name, old_name) = (text_of(edit, "name"), text_of(edit, "old_name"));
    if !old_name.is_empty() && !name.is_empty() {
        text.push_str(&format!(" {old_name} -> {name}"));
    } else if !name.is_empty() {
        text.push_str(&format!(" {name}"));
    }
    let (before, after, detail) = (
        text_of(edit, "before"),
        text_of(edit, "after"),
        text_of(edit, "detail"),
    );
    if detailed && !after.is_empty() {
        text.push_str(&format!(" (added `{after}`)"));
    } else if detailed && !before.is_empty() {
        text.push_str(&format!(" (removed `{before}`)"));
    } else if detailed && !detail.is_empty() {
        text.push_str(&format!(" [{detail}]"));
    }
    text
}

/// Prompt-friendly text rendering of a semantic diff (ports `render_semantic_diff`).
pub fn render_semantic_diff(records: &[Value], detailed: bool, max_chars: Option<usize>) -> String {
    let mut lines: Vec<String> = Vec::new();
    for record in records {
        let path = text_of(record, "path");
        let commit = text_of(record, "commit");
        if present(record.get("unreviewed").unwrap_or(&Value::Null)) {
            lines.push(format!(
                "{path} @{commit}: not semantically reviewed ({})",
                text_of(record, "unreviewed")
            ));
            continue;
        }
        let old_path = text_of(record, "old_path");
        let rename = if old_path.is_empty() {
            String::new()
        } else {
            format!(" (renamed from {old_path})")
        };
        let language = Some(text_of(record, "language"))
            .filter(|l| !l.is_empty())
            .unwrap_or("text");
        let lifecycle = match record.get("lifecycle") {
            Some(Value::String(s)) => s.clone(),
            _ => "None".into(),
        };
        lines.push(format!(
            "{path}{rename} ({language}, {lifecycle}) @{commit}:"
        ));
        let changes = record
            .get("changes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for entry in &changes {
            let mut header = text_of(entry, "group").to_owned();
            let refactoring = text_of(entry, "refactoring");
            if !refactoring.is_empty() {
                header.push_str(&format!(" {refactoring}"));
            }
            let (symbol, old_symbol) = (text_of(entry, "symbol"), text_of(entry, "old_symbol"));
            if !old_symbol.is_empty() && !symbol.is_empty() {
                header.push_str(&format!(": {old_symbol} -> {symbol}"));
            } else if !symbol.is_empty() {
                header.push_str(&format!(" in {symbol}"));
            }
            let edits: Vec<String> = entry
                .get("edits")
                .and_then(Value::as_array)
                .map(|edits| edits.iter().map(|e| render_edit(e, detailed)).collect())
                .unwrap_or_default();
            if edits.is_empty() {
                lines.push(format!("  - {header}"));
            } else {
                lines.push(format!("  - {header}: {}", edits.join("; ")));
            }
        }
        let count = |kind: &str| {
            record
                .get("group_counts")
                .and_then(|c| c.get(kind))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        let ignored: Vec<String> = ["IGNORED_STYLE", "NOISE_SUPPRESSED"]
            .iter()
            .filter(|k| count(k) > 0)
            .map(|k| format!("{}:{}", group_label(k), count(k)))
            .collect();
        if !ignored.is_empty() {
            lines.push(format!(
                "  - ignored as formatting/noise ({})",
                ignored.join(", ")
            ));
        }
        if changes.is_empty() && ignored.is_empty() {
            let style_only = record
                .get("style_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            lines.push(
                if style_only {
                    "  - no semantic change"
                } else {
                    "  - changed (no structural detail)"
                }
                .into(),
            );
        }
        if let Some(rules) = record.get("guardrails").and_then(Value::as_array) {
            if !rules.is_empty() {
                let rules: Vec<&str> = rules.iter().filter_map(Value::as_str).collect();
                lines.push(format!(
                    "  - protected-config guardrails: {}",
                    rules.join(", ")
                ));
            }
        }
    }
    let text = lines.join("\n");
    match max_chars {
        Some(max) if text.chars().count() > max => {
            let head: String = text.chars().take(max).collect();
            let cut = match head.rfind('\n') {
                Some(index) => head[..index].to_owned(),
                None => head,
            };
            let remaining = text[cut.len()..].matches('\n').count();
            format!("{cut}\n... ({remaining} more semantic diff line(s) omitted)")
        }
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(label: &str, node_type: &str, params: Option<i64>, definition: bool) -> Value {
        let facts = if definition {
            json!({"param_count": params})
        } else {
            Value::Null
        };
        json!({"label": label, "node_type": node_type, "facts": facts})
    }

    #[test]
    fn digest_symbols_signatures_renames() {
        let review = json!({
            "language": "python",
            "changes": [
                {"change_type": "REFACTORING", "refactoring_kind": "CHANGE_SIGNATURE", "old_node": node("greet", "function_definition", Some(1), true), "new_node": node("greet", "function_definition", Some(2), true)},
                {"change_type": "DELETION", "old_node": node("gone", "function_definition", Some(1), true), "new_node": null},
                {"change_type": "ADDITION", "new_node": node("fresh", "function_definition", Some(2), true), "old_node": null},
                {"change_type": "REFACTORING", "refactoring_kind": "RENAME_SYMBOL", "old_node": node("bar", "function_definition", Some(2), true), "new_node": node("baz", "function_definition", Some(2), true)},
                {"change_type": "ADDITION", "new_node": node("[5]", "pair", None, true), "old_node": null},
                {"change_type": "ADDITION", "new_node": node("pair", "pair", None, true), "old_node": null},
                {"change_type": "REFACTORING", "refactoring_kind": "CHANGE_SIGNATURE", "old_node": node("fetch", "function_definition", Some(2), true), "new_node": node("fetch", "function_definition", Some(1), true)}
            ],
            "change_groups": [
                {"kind": "REFACTORING", "raw_change_indices": [0], "refactoring_kind": "CHANGE_SIGNATURE"},
                {"kind": "REFACTORING", "raw_change_indices": [6], "refactoring_kind": "CHANGE_SIGNATURE"},
                {"kind": "MEANINGFUL_CHANGE", "raw_change_indices": [1]},
                {"kind": "MEANINGFUL_CHANGE", "raw_change_indices": [2]},
                {"kind": "REFACTORING", "raw_change_indices": [3], "refactoring_kind": "RENAME_SYMBOL"},
                {"kind": "IGNORED_STYLE", "raw_change_indices": []}
            ]
        });
        let digest = digest_file_diff(&review, "src/app.py", "src/app.py", None, None);
        let found: Vec<(String, String)> = digest
            .symbols
            .iter()
            .map(|s| (s.change.clone(), s.name.clone()))
            .collect();
        for expected in [
            ("added", "fresh"),
            ("removed", "gone"),
            // Without the source an added parameter can't be shown to be appended and optional.
            ("signature", "greet"),
            ("signature", "fetch"),
            ("renamed", "baz"),
        ] {
            assert!(
                found.contains(&(expected.0.into(), expected.1.into())),
                "{expected:?} in {found:?}"
            );
        }
        assert!(!found.iter().any(|(_, n)| n == "[5]" || n == "pair"));
        assert_eq!(digest.group_counts.get("MEANINGFUL_CHANGE"), Some(&2));
        assert_eq!(
            digest.refactorings,
            vec!["CHANGE_SIGNATURE".to_owned(), "RENAME_SYMBOL".to_owned()]
        );
    }

    fn file(path: &str, counts: &[(&str, u64)], style_only: bool) -> FileSemantics {
        FileSemantics {
            path: path.into(),
            old_path: path.into(),
            language: "python".into(),
            group_counts: counts.iter().map(|(k, v)| ((*k).into(), *v)).collect(),
            style_only,
            has_semantic_changes: !style_only,
            ..FileSemantics::default()
        }
    }

    #[test]
    fn verdicts_and_summary() {
        let mut digest = CommitSemantics::new("abc", Some("p"), "x");
        digest
            .files
            .push(file("a.py", &[("IGNORED_STYLE", 2)], true));
        let evidence = build_semantic_evidence([&digest], None).unwrap();
        assert_eq!(evidence.verdict, "style-only");
        assert_eq!(evidence.summary, "IntentumDiff semantic review: formatting/style-only (no semantic change); 1 file(s) reviewed; groups: style:2; style-only files: a.py");

        let mut digest = CommitSemantics::new("abc", Some("p"), "x");
        let mut f = file("src/api.py", &[("MEANINGFUL_CHANGE", 1)], false);
        f.meaningful_change_types.insert("DELETION".into(), 1);
        f.symbols.push(SymbolChange {
            name: "public_fn".into(),
            change: "removed".into(),
            file: "src/api.py".into(),
            node_type: String::new(),
            old_name: None,
            refactoring_kind: None,
            visibility: String::new(),
        });
        f.symbols.push(SymbolChange {
            name: "_private".into(),
            change: "removed".into(),
            file: "src/api.py".into(),
            node_type: String::new(),
            old_name: None,
            refactoring_kind: None,
            visibility: String::new(),
        });
        digest.files.push(f);
        digest.unreviewed.push(UnreviewedFile {
            path: "x.bin".into(),
            reason: "binary".into(),
            kind: "no_parser".into(),
        });
        let evidence = build_semantic_evidence([&digest], None).unwrap();
        assert_eq!(evidence.verdict, "behavioral");
        assert!(!evidence.complete);
        assert_eq!(
            evidence.api_break_candidates(),
            vec!["public_fn in src/api.py".to_owned()]
        );
        let scoped = build_semantic_evidence([&digest], Some(&["x.bin".to_owned()])).unwrap();
        assert_eq!(scoped.verdict, "unreviewed");
    }

    #[test]
    fn unreviewed_revision_is_not_hidden_by_another_reviewed_revision() {
        let mut style = CommitSemantics::new("s1", Some("p0"), "x");
        style
            .files
            .push(file("src/app.py", &[("IGNORED_STYLE", 1)], true));
        let mut failed = CommitSemantics::new("f1", Some("s1"), "x");
        failed.unreviewed.push(UnreviewedFile {
            path: "src/app.py".into(),
            reason: "boom".into(),
            kind: "pipeline_error".into(),
        });
        let evidence = build_semantic_evidence([&style, &failed], None).unwrap();
        assert!(!evidence.complete);
        assert_eq!(evidence.files_unreviewed, 1);
    }

    #[test]
    fn signature_changes_are_not_behavior_preserving_refactorings() {
        let evidence_for = |change: &str| {
            let mut digest = CommitSemantics::new("c1", Some("p0"), "x");
            let mut api = file("src/api.py", &[("REFACTORING", 1)], false);
            api.symbols.push(SymbolChange {
                name: "fetch".into(),
                change: change.into(),
                file: "src/api.py".into(),
                node_type: "function_definition".into(),
                old_name: None,
                refactoring_kind: Some("CHANGE_SIGNATURE".into()),
                visibility: String::new(),
            });
            digest.files.push(api);
            build_semantic_evidence([&digest], None).unwrap()
        };
        let breaking = evidence_for("signature");
        assert_eq!(breaking.verdict, "behavioral");
        assert_eq!(breaking.meaningful_files, vec!["src/api.py".to_owned()]);
        assert!(breaking.refactor_only_files.is_empty());
        assert_eq!(
            breaking.api_break_candidates(),
            vec!["fetch in src/api.py".to_owned()]
        );
        let compatible = evidence_for("extended");
        assert_eq!(compatible.verdict, "additive");
        assert!(compatible.refactor_only_files.is_empty());
        assert!(compatible.api_break_candidates().is_empty());
    }

    #[test]
    fn entries_use_engine_details_and_keep_real_moves() {
        let changes = vec![
            json!({"change_type": "MODIFICATION", "old_node": node("start", "assignment", None, false), "new_node": node("start", "assignment", None, false), "text_diff": "start = page * per_page + 1 -> start = page * per_page"}),
            json!({"change_type": "DELETION", "old_node": node("binary_operator", "binary_operator", None, false), "new_node": null, "description": "Delete binary_operator('page * per_page + 1')"}),
            json!({"change_type": "MOVE", "old_node": node("helper", "function_definition", Some(1), true), "new_node": node("helper", "function_definition", Some(1), true)}),
        ];
        let groups = vec![
            json!({"kind": "MEANINGFUL_CHANGE", "raw_change_indices": [0, 1], "new_labels": ["paginate"]}),
            json!({"kind": "MOVED_CODE", "raw_change_indices": [2], "new_labels": ["helper"]}),
        ];
        let entries = semantic_diff_entries(&changes, &groups, None);
        assert_eq!(entries.len(), 2);
        let edits = entries[0]["edits"].as_array().unwrap();
        assert_eq!(
            edits[0]["detail"],
            "start = page * per_page + 1 -> start = page * per_page"
        );
        assert_eq!(
            edits[1]["detail"],
            "Delete binary_operator('page * per_page + 1')"
        );
        assert!(edits[0].get("before").is_none());
        // Moves are the engine's call now (core #299): a real move is kept.
        assert_eq!(entries[1]["group"], "moved");
    }

    #[test]
    fn added_and_deleted_nodes_carry_their_source_text() {
        let at = |label: &str, node_type: &str, line: u64, end: u64| {
            let mut n = node(label, node_type, None, false);
            n["position"] =
                json!({"start_line": line, "start_col": 0, "end_line": line + 1, "end_col": end});
            n
        };
        let old = "def gone(x):\n    return x\n";
        let new = "def handle(req):\n    return req\n";
        let changes = vec![
            json!({"change_type": "ADDITION", "new_node": at("handle", "function_definition", 0, 14), "old_node": null, "description": "Insert -> function_definition('handle')"}),
            json!({"change_type": "DELETION", "old_node": at("gone", "function_definition", 0, 12), "new_node": null}),
            json!({"change_type": "MODIFICATION", "old_node": at("x", "return_statement", 1, 12), "new_node": at("req", "return_statement", 1, 14), "text_diff": "return x -> return req"}),
        ];
        let groups = vec![json!({"kind": "MEANINGFUL_CHANGE", "raw_change_indices": [0, 1, 2]})];
        let entries = semantic_diff_entries(&changes, &groups, Some((old, new)));
        let edits = entries[0]["edits"].as_array().unwrap();
        assert_eq!(edits[0]["after"], "def handle(req): return req");
        assert_eq!(edits[1]["before"], "def gone(x): return x");
        // Modifications use the engine's own `old -> new` text (core #300).
        assert!(edits[2].get("before").is_none() && edits[2].get("after").is_none());
        assert_eq!(edits[2]["detail"], "return x -> return req");
        let rendered = render_semantic_diff(
            &[
                json!({"path": "m.py", "commit": "abc", "language": "python", "lifecycle": "modified", "changes": entries}),
            ],
            true,
            None,
        );
        assert!(
            rendered.contains("(added `def handle(req): return req`)"),
            "{rendered}"
        );
        assert!(rendered.contains("[return x -> return req]"), "{rendered}");
    }

    #[test]
    fn parameter_lists_tell_generics_from_operators() {
        let params = |source: &str| parameter_list(source).unwrap();
        // Generic type arguments keep their commas.
        assert_eq!(
            params("function f(a: Map<string, number>, b?: Array<Set<T>>) {"),
            ["a: Map<string, number>", "b?: Array<Set<T>>"]
        );
        // `<`, `<<` and `>` in default values are operators.
        assert_eq!(
            params("def fetch(limit=1 < 2, mask=1 << 3, big=a > b, offset=0):"),
            ["limit=1 < 2", "mask=1 << 3", "big=a > b", "offset=0"]
        );
        // Arrow types do not start a default value or close a bracket.
        assert_eq!(
            params("function f(cb: (a: T) => Promise<A, B>, d = 1) {"),
            ["cb: (a: T) => Promise<A, B>", "d = 1"]
        );
        assert_eq!(
            params("fn f(a: Vec<u8>, b: impl Fn(u8) -> Option<u8>) -> u8 {"),
            ["a: Vec<u8>", "b: impl Fn(u8) -> Option<u8>"]
        );
    }

    #[test]
    fn signature_changes_are_extended_only_for_appended_omittable_parameters() {
        let definition = |label: &str, source: &str, count: i64, defaults: i64| {
            let first = source.lines().next().unwrap();
            json!({"label": label, "node_type": "function_definition",
                   "facts": {"param_count": count, "default_count": defaults},
                   "position": {"start_line": 0, "start_col": 0, "end_line": 0, "end_col": first.len()}})
        };
        let kind = |old: &str, new: &str, counts: (i64, i64, i64, i64)| {
            let review = json!({
                "changes": [{"change_type": "REFACTORING", "refactoring_kind": "CHANGE_SIGNATURE",
                             "old_node": definition("fetch", old, counts.0, counts.1),
                             "new_node": definition("fetch", new, counts.2, counts.3)}],
                "change_groups": [{"kind": "REFACTORING", "raw_change_indices": [0], "refactoring_kind": "CHANGE_SIGNATURE"}],
            });
            digest_file_diff(&review, "m.py", "m.py", None, Some((old, new))).symbols[0]
                .change
                .clone()
        };
        let old = "def fetch(limit, page=1):\n    return limit\n";
        // An optional parameter appended after the existing ones.
        assert_eq!(
            kind(old, "def fetch(limit, page=1, offset=0):\n", (2, 1, 3, 2)),
            "extended"
        );
        // A new required parameter.
        assert_eq!(
            kind(old, "def fetch(limit, page=1, *, offset):\n", (2, 1, 3, 1)),
            "signature"
        );
        assert_eq!(
            kind(old, "def fetch(limit, page, offset=0):\n", (2, 1, 3, 1)),
            "signature"
        );
        // An optional parameter inserted before an existing positional one rebinds calls.
        assert_eq!(
            kind(
                old,
                "def fetch(offset=0, limit=10, page=1):\n",
                (2, 1, 3, 3)
            ),
            "signature"
        );
        // Catch-alls are omittable.
        assert_eq!(
            kind(old, "def fetch(limit, page=1, **kw):\n", (2, 1, 3, 1)),
            "extended"
        );
        // The engine counts Python's bare `*` separator as a parameter (core #332); keyword-only
        // parameters after it are still classified by whether they can be omitted.
        assert_eq!(
            kind(
                "def fetch(limit):\n",
                "def fetch(limit, *, offset=0):\n",
                (1, 0, 3, 1)
            ),
            "extended"
        );
        assert_eq!(
            kind(
                "def fetch(limit):\n",
                "def fetch(limit, *, offset):\n",
                (1, 0, 3, 0)
            ),
            "signature"
        );
        // `<` in a default value is a comparison, not a generic bracket.
        assert_eq!(
            kind(
                "def fetch(limit=1 < 2):\n",
                "def fetch(limit=1 < 2, offset=0):\n",
                (1, 1, 2, 2)
            ),
            "extended"
        );
        // A removed parameter.
        assert_eq!(kind(old, "def fetch(limit):\n", (2, 1, 1, 0)), "signature");
        // TypeScript optional parameters.
        let ts = "export function fetch(limit: number): number {\n";
        assert_eq!(
            kind(
                ts,
                "export function fetch(limit: number, page?: number): number {\n",
                (1, 0, 2, 1)
            ),
            "extended"
        );
        assert_eq!(
            kind(
                ts,
                "export function fetch(limit: number, page: Map<string, number>): number {\n",
                (1, 0, 2, 0)
            ),
            "signature"
        );
    }

    fn evidence_for(review: &Value, path: &str) -> SemanticEvidence {
        let mut commit = CommitSemantics::new("abc", Some("def"), "test");
        commit
            .files
            .push(digest_file_diff(review, path, path, None, None));
        build_semantic_evidence([&commit], None).unwrap()
    }

    /// Issue #23: Terraform blocks are named by address, so renamed, added and removed
    /// resources are symbols, and renames are possible API breaks.
    #[test]
    fn terraform_blocks_are_addressable_symbols() {
        let block = |label: &str| node(label, "block", None, true);
        let review = json!({
            "language": "hcl",
            "changes": [
                {"change_type": "REFACTORING", "refactoring_kind": "RENAME_SYMBOL", "old_node": block("resource aws_instance web"), "new_node": block("resource aws_instance app")},
                {"change_type": "REFACTORING", "refactoring_kind": "RENAME_SYMBOL", "old_node": block("variable region"), "new_node": block("variable zone")},
                {"change_type": "ADDITION", "old_node": null, "new_node": block("resource aws_s3_bucket logs")},
                {"change_type": "DELETION", "old_node": block("output ip"), "new_node": null},
                {"change_type": "ADDITION", "old_node": null, "new_node": block("provider aws")},
                {"change_type": "DELETION", "old_node": block("lifecycle"), "new_node": null}
            ],
            "change_groups": [
                {"kind": "REFACTORING", "raw_change_indices": [0, 1], "refactoring_kind": "RENAME_SYMBOL"},
                {"kind": "MEANINGFUL_CHANGE", "raw_change_indices": [2, 3, 4, 5]}
            ]
        });
        let digest = digest_file_diff(&review, "main.tf", "main.tf", None, None);
        let found: Vec<(&str, &str, Option<&str>, &str)> = digest
            .symbols
            .iter()
            .map(|s| {
                (
                    s.change.as_str(),
                    s.name.as_str(),
                    s.old_name.as_deref(),
                    s.visibility.as_str(),
                )
            })
            .collect();
        assert_eq!(
            found,
            vec![
                (
                    "renamed",
                    "aws_instance.app",
                    Some("aws_instance.web"),
                    "addressable"
                ),
                ("renamed", "var.zone", Some("var.region"), "addressable"),
                ("added", "aws_s3_bucket.logs", None, "addressable"),
                ("removed", "output.ip", None, "addressable"),
                ("removed", "lifecycle", None, "data"),
            ]
        );
        let evidence = evidence_for(&review, "main.tf");
        assert_eq!(
            evidence.api_break_candidates(),
            vec![
                "output.ip in main.tf",
                "aws_instance.web -> aws_instance.app in main.tf",
                "var.region -> var.zone in main.tf",
            ]
        );
        assert_eq!(evidence.non_api_symbols, vec!["lifecycle in main.tf"]);
        assert!(evidence.summary.contains("possible API break"));
    }

    #[test]
    fn terraform_addresses() {
        for (label, address) in [
            ("resource aws_instance web", Some("aws_instance.web")),
            (
                "resource \"aws_instance\" \"web\"",
                Some("aws_instance.web"),
            ),
            ("data aws_ami base", Some("data.aws_ami.base")),
            ("module net", Some("module.net")),
            ("variable region", Some("var.region")),
            ("output ip", Some("output.ip")),
            ("provider aws", None),
            ("locals", None),
            ("resource aws_instance", None),
        ] {
            assert_eq!(
                crate::visibility::terraform_address(label).as_deref(),
                address,
                "{label}"
            );
        }
    }

    /// Issue #23: a MODIFICATION that changes a definition's name (a data-model column the
    /// engine does not classify as a RENAME) is a rename, and a possible API break.
    #[test]
    fn relabelled_definition_is_a_rename() {
        let column = |label: &str| node(label, "block", None, true);
        let review = json!({
            "language": "mfl",
            "changes": [
                {"change_type": "MODIFICATION", "old_node": column("kernel.users.display_name"), "new_node": column("kernel.users.full_name")},
                {"change_type": "MODIFICATION", "old_node": column("kernel.users.email"), "new_node": column("kernel.users.email")},
                {"change_type": "MODIFICATION", "old_node": column("kernel.users.id"), "new_node": node("kernel.users.key", "attribute", None, true)},
                {"change_type": "MODIFICATION", "old_node": node("a", "expression", None, false), "new_node": node("b", "expression", None, false)},
                {"change_type": "ADDITION", "old_node": null, "new_node": column("kernel.tenants.region")}
            ],
            "change_groups": [
                {"kind": "MEANINGFUL_CHANGE", "raw_change_indices": [0, 1, 2, 3, 4]}
            ]
        });
        let evidence = evidence_for(&review, "physical/kernel.mfl");
        assert_eq!(
            evidence.renamed_symbols,
            vec!["kernel.users.display_name -> kernel.users.full_name in physical/kernel.mfl"]
        );
        assert_eq!(
            evidence.api_break_candidates(),
            evidence.renamed_symbols,
            "a renamed column is a possible API break"
        );
        assert_eq!(
            evidence.added_symbols,
            vec!["kernel.tenants.region in physical/kernel.mfl"]
        );
    }

    /// #24: rule findings are gathered over the range, highest level first; a definition
    /// added and removed again within it is no finding; the evidence names the level.
    #[test]
    fn rule_findings_are_aggregated_over_the_range() {
        let change = |symbol: &str, change: &str, rule: &str, bump: &str| ModelChange {
            symbol: symbol.into(),
            change: change.into(),
            file: "main.tf".into(),
            old_symbol: None,
            before: None,
            after: None,
            rule: rule.into(),
            bump: bump.into(),
        };
        let with = |sha: &str, changes: Vec<ModelChange>, symbols: Vec<SymbolChange>| {
            let mut digest = CommitSemantics::new(sha, Some("p"), "x");
            let mut tf = file("main.tf", &[("MEANINGFUL_CHANGE", 1)], false);
            tf.language = "hcl".into();
            tf.model_changes = changes;
            tf.symbols = symbols;
            digest.files.push(tf);
            digest
        };
        let removed_symbol = SymbolChange {
            name: "output.ip".into(),
            change: "removed".into(),
            file: "main.tf".into(),
            node_type: "block".into(),
            old_name: None,
            refactoring_kind: None,
            visibility: "addressable".into(),
        };
        let first = with(
            "c1",
            vec![
                change("aws_s3_bucket.tmp", "added", "added", "minor"),
                change("aws_s3_bucket.logs", "added", "added", "minor"),
            ],
            Vec::new(),
        );
        let second = with(
            "c2",
            vec![
                change("aws_s3_bucket.tmp", "removed", "removed", "minor"),
                change("output.ip", "removed", "removed", "major"),
            ],
            vec![removed_symbol],
        );
        let evidence = build_semantic_evidence([&first, &second], None).unwrap();
        let found: Vec<(&str, &str)> = evidence
            .model_changes
            .iter()
            .map(|c| (c.symbol.as_str(), c.rule.as_str()))
            .collect();
        assert_eq!(
            found,
            vec![("output.ip", "removed"), ("aws_s3_bucket.logs", "added")]
        );
        assert_eq!(evidence.rule_bump.as_deref(), Some("major"));
        // The ruleset decided the removal: it is not also a possible API break.
        assert_eq!(evidence.removed_symbols, vec!["output.ip in main.tf"]);
        assert!(evidence.api_break_candidates().is_empty());
        assert!(
            evidence.summary.contains(
                "semver rules: major; output.ip removed (major), aws_s3_bucket.logs added (minor)"
            ),
            "{}",
            evidence.summary
        );
        let input = semantic_prompt_payload(&evidence);
        assert_eq!(input["rule_bump"], "major");
        assert_eq!(input["model_changes"][0]["symbol"], "output.ip");

        // No findings: no rule level, and the evidence and model input are unchanged.
        let plain = build_semantic_evidence([&with("c3", Vec::new(), Vec::new())], None).unwrap();
        assert!(plain.rule_bump.is_none());
        assert!(!serde_json::to_value(&plain)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("model_changes"));
        assert!(semantic_prompt_payload(&plain)
            .get("model_changes")
            .is_none());
        // Findings at level `none` set no level.
        let none = with(
            "c4",
            vec![change("var.zone", "added", "added", "none")],
            Vec::new(),
        );
        assert!(build_semantic_evidence([&none], None)
            .unwrap()
            .rule_bump
            .is_none());
    }
}
