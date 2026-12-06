//! Per-language semver rulesets for declarative sources (schemas, data models, infrastructure).
//!
//! Code keeps the code rules: a removed or renamed public symbol is a *possible* API break that
//! a reviewer confirms. In a declarative language the compatibility rules are mechanical — a
//! renamed Terraform resource is destroyed and recreated, a renamed column breaks every query
//! that reads it — so a ruleset turns those changes into a release level (#23, #24).
//!
//! Rulesets are keyed by the language id IntentumDiff reports for a file, which for a
//! third-party parser is its plugin id (`mfl`). `semver_rules` in `verlato.json` configures
//! them; without configuration the `declarative` preset applies to [`DEFAULT_DECLARATIVE`].

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Value;

use crate::semantic::{
    definition_label, node_text, source_lines, FileSemantics, ModelChange, SymbolChange,
};

/// Release levels, lowest first.
pub const LEVELS: &[&str] = &["none", "patch", "minor", "major"];

/// Rules a ruleset can set a level for, with the `declarative` preset's levels.
pub const DECLARATIVE_BUMPS: &[(&str, &str)] = &[
    ("removed", "major"),
    ("renamed", "major"),
    ("added_required", "major"),
    ("made_required", "major"),
    ("type_narrowed", "major"),
    ("type_changed", "major"),
    ("type_widened", "minor"),
    ("added_optional", "minor"),
    ("added", "minor"),
];

/// Languages the `declarative` preset applies to without configuration. `sql` is left out: SQL
/// files are as often migrations and queries as schema definitions.
pub const DEFAULT_DECLARATIVE: &[&str] = &["hcl", "proto", "graphql"];

pub fn level_rank(level: &str) -> usize {
    LEVELS.iter().position(|l| *l == level).unwrap_or(0)
}

/// The higher of two release levels.
pub fn max_level<'a>(a: &'a str, b: &'a str) -> &'a str {
    if level_rank(b) > level_rank(a) {
        b
    } else {
        a
    }
}

/// One language's rules.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ruleset {
    /// Rule → release level.
    pub bumps: BTreeMap<String, String>,
    /// Parser node types that are definitions (tables, columns, resources, messages).
    pub definition_node_types: Vec<String>,
    /// Parser node types that are `key = value` attributes of a definition.
    pub attribute_node_types: Vec<String>,
    /// Attribute keys holding a field's type.
    pub type_attributes: Vec<String>,
    /// Attribute keys giving a field a default value (so writers need not supply it).
    pub default_attributes: Vec<String>,
    /// Attribute key → the values that make a field required.
    pub required_when: BTreeMap<String, Vec<String>>,
    /// Whether a field without a `required_when` attribute is required.
    pub required_by_default: bool,
    /// Extra widening chains, narrowest first, checked before the built-in ones.
    pub type_families: Vec<Vec<String>>,
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

impl Ruleset {
    pub fn declarative() -> Self {
        Self {
            bumps: DECLARATIVE_BUMPS
                .iter()
                .map(|(rule, level)| ((*rule).to_owned(), (*level).to_owned()))
                .collect(),
            definition_node_types: strings(&["block"]),
            attribute_node_types: strings(&["assignment", "attribute"]),
            type_attributes: strings(&["type"]),
            default_attributes: strings(&["default"]),
            required_when: [
                ("nullable", "false"),
                ("null", "false"),
                ("optional", "false"),
                ("required", "true"),
            ]
            .iter()
            .map(|(key, value)| ((*key).to_owned(), vec![(*value).to_owned()]))
            .collect(),
            required_by_default: false,
            type_families: Vec::new(),
        }
    }

    fn empty() -> Self {
        let mut ruleset = Self::declarative();
        for level in ruleset.bumps.values_mut() {
            *level = "none".into();
        }
        ruleset
    }

    /// The level a rule gives; rules the ruleset does not know give `none`.
    pub fn bump(&self, rule: &str) -> &str {
        self.bumps.get(rule).map(String::as_str).unwrap_or("none")
    }

    fn from_raw(language: &str, raw: &Value) -> Result<Option<Self>> {
        if let Some(preset) = raw.as_str() {
            return match preset.trim().to_lowercase().as_str() {
                "declarative" => Ok(Some(Self::declarative())),
                "off" | "none" => Ok(None),
                other => bail!(
                    "semver_rules.{language}: unknown preset {other:?} (expected \"declarative\", \"off\" or an object)"
                ),
            };
        }
        let object = raw.as_object().with_context(|| {
            format!("semver_rules.{language}: expected \"declarative\", \"off\" or an object")
        })?;
        let mut ruleset = match object.get("extends").map(|v| v.as_str()) {
            None | Some(Some("declarative")) => Self::declarative(),
            Some(Some("none")) => Self::empty(),
            Some(other) => bail!(
                "semver_rules.{language}.extends: expected \"declarative\" or \"none\", got {other:?}"
            ),
        };
        const KEYS: &[&str] = &[
            "extends",
            "bumps",
            "definition_node_types",
            "attribute_node_types",
            "type_attributes",
            "default_attributes",
            "required_when",
            "required_by_default",
            "type_families",
        ];
        for key in object.keys() {
            if !KEYS.contains(&key.as_str()) {
                bail!(
                    "semver_rules.{language}: unknown key {key:?} (known: {})",
                    KEYS.join(", ")
                );
            }
        }
        let string_list = |key: &str, value: &Value| -> Result<Vec<String>> {
            value
                .as_array()
                .and_then(|items| {
                    items
                        .iter()
                        .map(|i| i.as_str().map(|s| s.trim().to_owned()))
                        .collect::<Option<Vec<String>>>()
                })
                .with_context(|| {
                    format!("semver_rules.{language}.{key}: expected a list of strings")
                })
        };
        for (key, field) in [
            ("definition_node_types", &mut ruleset.definition_node_types),
            ("attribute_node_types", &mut ruleset.attribute_node_types),
        ] {
            if let Some(value) = object.get(key) {
                *field = string_list(key, value)?;
            }
        }
        // Attribute keys are compared in lower case.
        for (key, field) in [
            ("type_attributes", &mut ruleset.type_attributes),
            ("default_attributes", &mut ruleset.default_attributes),
        ] {
            if let Some(value) = object.get(key) {
                *field = string_list(key, value)?
                    .into_iter()
                    .map(|k| k.to_lowercase())
                    .collect();
            }
        }
        if let Some(value) = object.get("required_when") {
            let map = value.as_object().with_context(|| {
                format!(
                    "semver_rules.{language}.required_when: expected an object of key → [values]"
                )
            })?;
            ruleset.required_when = map
                .iter()
                .map(|(key, values)| {
                    Ok((
                        key.to_lowercase(),
                        string_list(&format!("required_when.{key}"), values)?,
                    ))
                })
                .collect::<Result<_>>()?;
        }
        if let Some(value) = object.get("required_by_default") {
            ruleset.required_by_default = value.as_bool().with_context(|| {
                format!("semver_rules.{language}.required_by_default: expected true or false")
            })?;
        }
        if let Some(value) = object.get("type_families") {
            ruleset.type_families = value
                .as_array()
                .with_context(|| {
                    format!("semver_rules.{language}.type_families: expected a list of lists")
                })?
                .iter()
                .map(|family| string_list("type_families", family))
                .collect::<Result<_>>()?;
        }
        if let Some(bumps) = object.get("bumps") {
            let bumps = bumps
                .as_object()
                .with_context(|| format!("semver_rules.{language}.bumps: expected an object"))?;
            for (rule, level) in bumps {
                if !ruleset.bumps.contains_key(rule) {
                    bail!(
                        "semver_rules.{language}.bumps: unknown rule {rule:?} (known: {})",
                        ruleset.bumps.keys().cloned().collect::<Vec<_>>().join(", ")
                    );
                }
                let level = level
                    .as_str()
                    .filter(|l| LEVELS.contains(l))
                    .with_context(|| {
                        format!(
                            "semver_rules.{language}.bumps.{rule}: expected one of {}",
                            LEVELS.join(", ")
                        )
                    })?;
                ruleset.bumps.insert(rule.clone(), level.to_owned());
            }
        }
        Ok(Some(ruleset))
    }
}

/// The rulesets of every language (`semver_rules`). A language mapped to `None` is off.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SemverRules {
    languages: BTreeMap<String, Option<Ruleset>>,
}

impl Default for SemverRules {
    fn default() -> Self {
        Self {
            languages: DEFAULT_DECLARATIVE
                .iter()
                .map(|l| ((*l).to_owned(), Some(Ruleset::declarative())))
                .collect(),
        }
    }
}

impl SemverRules {
    /// The built-in defaults with `semver_rules` from `verlato.json` laid over them.
    pub fn from_raw(raw: Option<&Value>) -> Result<Self> {
        let mut rules = Self::default();
        let Some(raw) = raw.filter(|v| !v.is_null()) else {
            return Ok(rules);
        };
        let object = raw
            .as_object()
            .context("semver_rules: expected an object keyed by language id")?;
        for (language, value) in object {
            let language = language.trim().to_lowercase();
            let ruleset = Ruleset::from_raw(&language, value)?;
            rules.languages.insert(language, ruleset);
        }
        Ok(rules)
    }

    pub fn for_language(&self, language: &str) -> Option<&Ruleset> {
        self.languages.get(&language.to_lowercase())?.as_ref()
    }

    /// A short fingerprint of the effective rulesets, part of the semantic cache key: the
    /// findings are stored in the digests, so changed rules must re-review.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let text = serde_json::to_string(self).unwrap_or_default();
        hex::encode(Sha256::digest(text.as_bytes()))[..8].to_owned()
    }
}

fn finding(ruleset: &Ruleset, symbol: &SymbolChange, rule: &str) -> ModelChange {
    ModelChange {
        symbol: symbol.name.clone(),
        change: symbol.change.clone(),
        file: symbol.file.clone(),
        old_symbol: symbol.old_name.clone(),
        before: None,
        after: None,
        rule: rule.to_owned(),
        bump: ruleset.bump(rule).to_owned(),
    }
}

/// The part of a qualified name before its own name (`users` for `users.email`), which a
/// rename keeps.
fn scope(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(head, _)| head)
}

/// Both revisions of a file, parsed: `(old tree, old source, new tree, new source)`.
pub type Revisions<'a> = (&'a Value, &'a str, &'a Value, &'a str);

/// Apply a ruleset to a file digest: pair renames the engine reports as a deletion and an
/// addition, then record the ruleset's findings in `file.model_changes`. With both revisions'
/// trees the definitions themselves are compared (removals, additions, type and nullability
/// changes); without them only the engine's symbols are used.
pub fn apply(ruleset: &Ruleset, file: &mut FileSemantics, revisions: Option<Revisions<'_>>) {
    pair_renames(file);
    drop_nested_renames(file);
    let mut changes: Vec<ModelChange> = file
        .symbols
        .iter()
        .filter(|s| s.change == "renamed")
        .map(|s| finding(ruleset, s, "renamed"))
        .collect();
    match revisions {
        Some((old_tree, old_source, new_tree, new_source)) => {
            let renames: Vec<(String, String)> = changes
                .iter()
                .filter_map(|c| Some((c.old_symbol.clone()?, c.symbol.clone())))
                .collect();
            changes.extend(compare_definitions(
                ruleset,
                &file.path,
                &definitions(ruleset, old_tree, old_source),
                &definitions(ruleset, new_tree, new_source),
                &renames,
            ));
        }
        None => {
            for symbol in &file.symbols {
                match symbol.change.as_str() {
                    "removed" => changes.push(finding(ruleset, symbol, "removed")),
                    "added" => changes.push(finding(ruleset, symbol, "added")),
                    _ => {}
                }
            }
        }
    }
    file.model_changes = changes;
}

/// A renamed table renames its columns too (their qualified names change): only the outermost
/// rename is a change.
fn drop_nested_renames(file: &mut FileSemantics) {
    let renames: Vec<(String, String)> = file
        .symbols
        .iter()
        .filter(|s| s.change == "renamed")
        .filter_map(|s| Some((s.old_name.clone()?, s.name.clone())))
        .collect();
    file.symbols.retain(|s| {
        let Some(old) = s.old_name.as_deref().filter(|_| s.change == "renamed") else {
            return true;
        };
        !renames.iter().any(|(outer_old, outer_new)| {
            old.starts_with(&format!("{outer_old}."))
                && s.name.starts_with(&format!("{outer_new}."))
        })
    });
}

/// A removed and an added definition of the same kind in the same scope, when they are the only
/// such pair, are one renamed definition: IntentumDiff reports a renamed declarative block as a
/// deletion and an addition (intentumdiff-core#339). Only declarative files are paired: in code
/// removing one function and adding another is common and not a rename.
fn pair_renames(file: &mut FileSemantics) {
    let bucket = |s: &SymbolChange| (s.node_type.clone(), scope(&s.name).to_owned());
    let mut buckets: BTreeMap<(String, String), (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (index, symbol) in file.symbols.iter().enumerate() {
        match symbol.change.as_str() {
            "removed" => buckets.entry(bucket(symbol)).or_default().0.push(index),
            "added" => buckets.entry(bucket(symbol)).or_default().1.push(index),
            _ => {}
        }
    }
    let mut drop = Vec::new();
    for (removed, added) in buckets.values() {
        if let ([old], [new]) = (removed.as_slice(), added.as_slice()) {
            let old_name = file.symbols[*old].name.clone();
            let symbol = &mut file.symbols[*new];
            symbol.change = "renamed".into();
            symbol.old_name = Some(old_name);
            symbol.refactoring_kind = Some("PAIRED".into());
            drop.push(*old);
        }
    }
    let mut index = 0;
    file.symbols.retain(|_| {
        index += 1;
        !drop.contains(&(index - 1))
    });
}

// ---------------------------------------------------------------------------
// release-note wording (#25)
// ---------------------------------------------------------------------------

const MAX_REASONS: usize = 3;

/// What happened to the definition, for a release note: "renamed `a` to `b`", "changed the type
/// of `users.email` from `varchar(512)` to `varchar(255)`", "added required `users.tenant_id`".
pub fn change_phrase(change: &ModelChange) -> String {
    let symbol = format!("`{}`", change.symbol);
    match (change.change.as_str(), change.rule.as_str()) {
        ("renamed", _) => match &change.old_symbol {
            Some(old) => format!("renamed `{old}` to {symbol}"),
            None => format!("renamed {symbol}"),
        },
        ("removed", _) => format!("removed {symbol}"),
        ("type_changed", _) => match (&change.before, &change.after) {
            (Some(before), Some(after)) => {
                format!("changed the type of {symbol} from `{before}` to `{after}`")
            }
            _ => format!("changed the type of {symbol}"),
        },
        ("made_required", _) => format!("made {symbol} required"),
        ("added", "added_required") => format!("added required {symbol}"),
        _ => format!("added {symbol}"),
    }
}

/// Why a finding sets the level: "`users.email` type narrowed".
fn reason_phrase(change: &ModelChange) -> String {
    let symbol = format!("`{}`", change.symbol);
    match change.rule.as_str() {
        "renamed" => match &change.old_symbol {
            Some(old) => format!("`{old}` renamed to {symbol}"),
            None => format!("{symbol} renamed"),
        },
        "removed" => format!("{symbol} removed"),
        "type_narrowed" => format!("{symbol} type narrowed"),
        "type_widened" => format!("{symbol} type widened"),
        "type_changed" => format!("{symbol} type changed"),
        "made_required" => format!("{symbol} made required"),
        "added_required" => format!("required field {symbol} added without a default"),
        "added_optional" => format!("optional field {symbol} added"),
        _ => format!("{symbol} added"),
    }
}

/// The reason for the release level the rules set: "Major bump: `users.display_name` renamed
/// to `users.full_name`; `users.email` type narrowed." Only the findings at that level are named.
pub fn bump_reason(changes: &[ModelChange], rule_bump: Option<&str>) -> Option<String> {
    let level = rule_bump.filter(|l| level_rank(l) > 0)?;
    let deciding: Vec<String> = changes
        .iter()
        .filter(|c| c.bump == level)
        .map(reason_phrase)
        .collect();
    if deciding.is_empty() {
        return None;
    }
    let mut text = deciding
        .iter()
        .take(MAX_REASONS)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if deciding.len() > MAX_REASONS {
        text.push_str(&format!(" and {} more", deciding.len() - MAX_REASONS));
    }
    let mut level = level.to_owned();
    level[..1].make_ascii_uppercase();
    Some(format!("{level} bump: {text}."))
}

// ---------------------------------------------------------------------------
// model rules (#24): definitions and their attributes, compared across revisions
// ---------------------------------------------------------------------------

/// Bound on a recorded attribute value (`varchar(255)`).
const MAX_VALUE_CHARS: usize = 80;

/// A definition in one revision: its qualified name, enclosing definition and attributes.
#[derive(Debug, Clone, PartialEq)]
struct Definition {
    parent: Option<String>,
    attributes: BTreeMap<String, String>,
}

/// Every definition of a parsed tree (`parse_to_tree`), by qualified name. Nested definitions
/// are named under their enclosing one (`users.email`) unless the parser already qualifies
/// them; attributes are the attribute nodes below a definition, up to the next definition.
fn definitions(ruleset: &Ruleset, tree: &Value, source: &str) -> BTreeMap<String, Definition> {
    let lines = source_lines(source);
    let mut found = BTreeMap::new();
    collect(ruleset, tree, None, &lines, &mut found, 0);
    found
}

const MAX_TREE_DEPTH: usize = 256;

fn collect(
    ruleset: &Ruleset,
    node: &Value,
    scope: Option<&str>,
    lines: &[&[u8]],
    found: &mut BTreeMap<String, Definition>,
    depth: usize,
) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    let node_type = node.get("node_type").and_then(Value::as_str).unwrap_or("");
    let children = node
        .get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if ruleset.definition_node_types.iter().any(|t| t == node_type) {
        let label = definition_label(node.get("label").and_then(Value::as_str).unwrap_or(""));
        if is_symbol(&label) {
            let name = match scope {
                Some(scope) if !label.starts_with(&format!("{scope}.")) => {
                    format!("{scope}.{label}")
                }
                _ => label,
            };
            let mut attributes = BTreeMap::new();
            for child in children {
                gather_attributes(ruleset, child, lines, &mut attributes, depth + 1);
            }
            found.entry(name.clone()).or_insert(Definition {
                parent: scope.map(str::to_owned),
                attributes,
            });
            for child in children {
                collect(ruleset, child, Some(&name), lines, found, depth + 1);
            }
            return;
        }
    }
    for child in children {
        collect(ruleset, child, scope, lines, found, depth + 1);
    }
}

/// Attribute nodes below a definition, through containers (HCL's `body`) but not into nested
/// definitions.
fn gather_attributes(
    ruleset: &Ruleset,
    node: &Value,
    lines: &[&[u8]],
    attributes: &mut BTreeMap<String, String>,
    depth: usize,
) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    let node_type = node.get("node_type").and_then(Value::as_str).unwrap_or("");
    if ruleset.definition_node_types.iter().any(|t| t == node_type) {
        return;
    }
    if ruleset.attribute_node_types.iter().any(|t| t == node_type) {
        let key = node
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if !key.is_empty() {
            if let Some(value) = attribute_value(node, lines) {
                attributes.entry(key).or_insert(value);
            }
        }
        return;
    }
    for child in node
        .get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        gather_attributes(ruleset, child, lines, attributes, depth + 1);
    }
}

/// The value of a `key = value` (or `key: value`) attribute, from its source text; without
/// positions, the label of its first child.
fn attribute_value(node: &Value, lines: &[&[u8]]) -> Option<String> {
    let from_source = node_text(Some(node), lines, None).and_then(|text| {
        let (_, value) = text.split_once('=').or_else(|| text.split_once(':'))?;
        let value = value.trim().trim_end_matches([',', ';']).trim();
        (!value.is_empty()).then(|| value.to_owned())
    });
    let value = from_source.or_else(|| {
        node.get("children")?
            .as_array()?
            .first()?
            .get("label")?
            .as_str()
            .map(str::to_owned)
    })?;
    Some(value.chars().take(MAX_VALUE_CHARS).collect())
}

fn is_symbol(name: &str) -> bool {
    !name.is_empty() && !name.contains(char::is_whitespace)
}

/// A value as compared: unquoted, lower case, without whitespace.
fn normalized(value: &str) -> String {
    value
        .trim_matches(|c| c == '"' || c == '\'')
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

impl Ruleset {
    fn type_of<'a>(&self, definition: &'a Definition) -> Option<&'a str> {
        self.type_attributes
            .iter()
            .find_map(|key| definition.attributes.get(key))
            .map(String::as_str)
    }

    /// Whether a field must be given a value by every writer: no default, and either an
    /// explicit `required_when` attribute says so or the language's fields are required by
    /// default.
    fn is_required(&self, definition: &Definition) -> bool {
        if self
            .default_attributes
            .iter()
            .any(|key| definition.attributes.contains_key(key))
        {
            return false;
        }
        for (key, values) in &self.required_when {
            if let Some(value) = definition.attributes.get(key) {
                let value = normalized(value);
                return values.iter().any(|v| normalized(v) == value);
            }
        }
        self.required_by_default
    }

    /// `type_narrowed`, `type_widened` or `type_changed` for two different types; `None` when
    /// they are the same type written differently.
    fn compare_types(&self, old: &str, new: &str) -> Option<&'static str> {
        if normalized(old) == normalized(new) {
            return None;
        }
        let (old, new) = (parse_type(old), parse_type(new));
        if old == new && !old.1.contains(&None) {
            return None;
        }
        if old.0 == new.0 {
            return Some(compare_arguments(&old.0, &old.1, &new.1));
        }
        let rank = |base: &str| {
            self.type_families
                .iter()
                .chain(BUILTIN_TYPE_FAMILIES.iter())
                .enumerate()
                .find_map(|(family, members)| {
                    members
                        .iter()
                        .position(|m| normalized(m) == base)
                        .map(|position| (family, position))
                })
        };
        match (rank(&old.0), rank(&new.0)) {
            (Some((a, x)), Some((b, y))) if a == b && x != y => Some(if y > x {
                "type_widened"
            } else {
                "type_narrowed"
            }),
            _ => Some("type_changed"),
        }
    }
}

/// Widening chains, narrowest first. Aliases are folded by `parse_type`.
static BUILTIN_TYPE_FAMILIES: std::sync::LazyLock<Vec<Vec<String>>> =
    std::sync::LazyLock::new(|| {
        [
            &["tinyint", "smallint", "mediumint", "int", "bigint"][..],
            &["int8", "int16", "int32", "int64"],
            &["uint8", "uint16", "uint32", "uint64"],
            &["float32", "float64"],
            &["real", "double"],
            &["float", "double"],
            &["char", "varchar", "text"],
            &["date", "timestamp"],
        ]
        .iter()
        .map(|family| family.iter().map(|t| (*t).to_owned()).collect())
        .collect()
    });

/// `varchar(255)` → (`varchar`, [Some(255)]); `decimal(12, 2)` → (`decimal`, [12, 2]).
/// Non-numeric arguments are `None`.
fn parse_type(value: &str) -> (String, Vec<Option<f64>>) {
    let value = normalized(value);
    let (base, arguments) = match value.split_once('(') {
        Some((base, rest)) => (base, rest.trim_end_matches(')')),
        None => (value.as_str(), ""),
    };
    let base = match base {
        "integer" | "int4" => "int",
        "int2" => "smallint",
        "character" => "char",
        "charactervarying" => "varchar",
        "doubleprecision" | "float8" => "double",
        "float4" => "real",
        other => other,
    };
    let arguments = if arguments.is_empty() {
        Vec::new()
    } else {
        arguments
            .split(',')
            .map(|a| a.parse::<f64>().ok())
            .collect()
    };
    (base.to_owned(), arguments)
}

/// Same base type with different size arguments.
fn compare_arguments(base: &str, old: &[Option<f64>], new: &[Option<f64>]) -> &'static str {
    match (old.is_empty(), new.is_empty()) {
        // `varchar(255)` → `varchar`: unbounded.
        (false, true) => return "type_widened",
        (true, false) => return "type_narrowed",
        _ => {}
    }
    let numbers = |args: &[Option<f64>]| args.iter().copied().collect::<Option<Vec<f64>>>();
    let (Some(old), Some(new)) = (numbers(old), numbers(new)) else {
        return "type_changed";
    };
    if ["decimal", "numeric", "number"].contains(&base) && old.len() <= 2 && new.len() <= 2 {
        // Precision p and scale s (default 0): the type holds p - s integer digits and s
        // fraction digits; it widens only if neither shrinks.
        let split = |v: &[f64]| (v[0], v.get(1).copied().unwrap_or(0.0));
        let ((p1, s1), (p2, s2)) = (split(&old), split(&new));
        return if p2 - s2 >= p1 - s1 && s2 >= s1 {
            "type_widened"
        } else {
            "type_narrowed"
        };
    }
    if old.len() != new.len() {
        return "type_changed";
    }
    let grows = old.iter().zip(&new).all(|(a, b)| b >= a);
    let shrinks = old.iter().zip(&new).all(|(a, b)| b <= a);
    match (grows, shrinks) {
        (true, _) => "type_widened",
        (_, true) => "type_narrowed",
        _ => "type_changed",
    }
}

fn model_change(
    ruleset: &Ruleset,
    file: &str,
    symbol: &str,
    change: &str,
    rule: &str,
) -> ModelChange {
    ModelChange {
        symbol: symbol.to_owned(),
        change: change.to_owned(),
        file: file.to_owned(),
        old_symbol: None,
        before: None,
        after: None,
        rule: rule.to_owned(),
        bump: ruleset.bump(rule).to_owned(),
    }
}

/// Rename an old-revision name the way the renames say (`users.display_name.x` follows a
/// rename of `users.display_name`).
fn renamed_name(name: &str, renames: &[(String, String)]) -> String {
    for (old, new) in renames {
        if name == old {
            return new.clone();
        }
        if let Some(rest) = name.strip_prefix(&format!("{old}.")) {
            return format!("{new}.{rest}");
        }
    }
    name.to_owned()
}

/// Compare the definitions of both revisions: removed, added (required or optional), type
/// changed and made required. Renamed definitions (and everything in them) are matched by
/// their new name, so a rename is not also a removal and an addition.
fn compare_definitions(
    ruleset: &Ruleset,
    path: &str,
    old: &BTreeMap<String, Definition>,
    new: &BTreeMap<String, Definition>,
    renames: &[(String, String)],
) -> Vec<ModelChange> {
    let old: BTreeMap<String, Definition> = old
        .iter()
        .map(|(name, definition)| {
            let mut definition = definition.clone();
            definition.parent = definition.parent.map(|p| renamed_name(&p, renames));
            (renamed_name(name, renames), definition)
        })
        .collect();
    let mut changes = Vec::new();
    for (name, definition) in &old {
        // Only the outermost removed definition: its fields went with it.
        let parent_kept = definition
            .parent
            .as_ref()
            .is_none_or(|p| new.contains_key(p));
        if !new.contains_key(name) && parent_kept {
            changes.push(model_change(ruleset, path, name, "removed", "removed"));
        }
    }
    for (name, definition) in new {
        if old.contains_key(name) {
            continue;
        }
        match &definition.parent {
            // A field of a definition that existed before: writers must now supply it if it
            // is required.
            Some(parent) if old.contains_key(parent) => {
                let rule = if ruleset.is_required(definition) {
                    "added_required"
                } else {
                    "added_optional"
                };
                changes.push(model_change(ruleset, path, name, "added", rule));
            }
            Some(_) => {}
            None => changes.push(model_change(ruleset, path, name, "added", "added")),
        }
    }
    for (name, after) in new {
        let Some(before) = old.get(name) else {
            continue;
        };
        if let (Some(old_type), Some(new_type)) = (ruleset.type_of(before), ruleset.type_of(after))
        {
            if let Some(rule) = ruleset.compare_types(old_type, new_type) {
                let mut change = model_change(ruleset, path, name, "type_changed", rule);
                change.before = Some(old_type.to_owned());
                change.after = Some(new_type.to_owned());
                changes.push(change);
            }
        }
        if after.parent.is_some() && ruleset.is_required(after) && !ruleset.is_required(before) {
            changes.push(model_change(
                ruleset,
                path,
                name,
                "made_required",
                "made_required",
            ));
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn symbol(name: &str, change: &str, old: Option<&str>) -> SymbolChange {
        SymbolChange {
            name: name.into(),
            change: change.into(),
            file: "main.tf".into(),
            node_type: "block".into(),
            old_name: old.map(str::to_owned),
            refactoring_kind: None,
        }
    }

    #[test]
    fn defaults_cover_declarative_languages_only() {
        let rules = SemverRules::default();
        assert!(rules.for_language("hcl").is_some());
        assert!(rules.for_language("HCL").is_some());
        assert!(rules.for_language("proto").is_some());
        assert!(rules.for_language("python").is_none());
        assert!(rules.for_language("mfl").is_none());
        assert!(rules.for_language("sql").is_none());
        assert_eq!(rules.for_language("hcl").unwrap().bump("renamed"), "major");
    }

    #[test]
    fn config_adds_overrides_and_turns_off() {
        let rules = SemverRules::from_raw(Some(&json!({
            "mfl": "declarative",
            "HCL": "off",
            "proto": {"bumps": {"renamed": "minor"}},
            "sql": {"extends": "none"},
        })))
        .unwrap();
        assert_eq!(rules.for_language("mfl").unwrap().bump("renamed"), "major");
        assert!(rules.for_language("hcl").is_none());
        assert_eq!(
            rules.for_language("proto").unwrap().bump("renamed"),
            "minor"
        );
        assert_eq!(rules.for_language("sql").unwrap().bump("renamed"), "none");
        assert_ne!(rules.fingerprint(), SemverRules::default().fingerprint());
        assert_eq!(
            SemverRules::from_raw(None).unwrap().fingerprint(),
            SemverRules::default().fingerprint()
        );
    }

    #[test]
    fn config_errors_name_the_problem() {
        let error = |raw: Value| SemverRules::from_raw(Some(&raw)).unwrap_err().to_string();
        assert!(error(json!({"mfl": "strict"})).contains("unknown preset"));
        assert!(error(json!({"mfl": {"bumps": {"moved": "major"}}})).contains("unknown rule"));
        assert!(error(json!({"mfl": {"bumps": {"renamed": "huge"}}})).contains("expected one of"));
        assert!(error(json!({"mfl": {"extends": "code"}})).contains("extends"));
        assert!(error(json!({"mfl": {"levels": {}}})).contains("unknown key"));
        assert!(error(json!(["mfl"])).contains("keyed by language"));
    }

    #[test]
    fn renames_become_findings() {
        let mut file = FileSemantics {
            path: "model/app.mfl".into(),
            language: "mfl".into(),
            symbols: vec![symbol(
                "users.full_name",
                "renamed",
                Some("users.display_name"),
            )],
            ..FileSemantics::default()
        };
        apply(&Ruleset::declarative(), &mut file, None);
        assert_eq!(file.model_changes.len(), 1);
        let change = &file.model_changes[0];
        assert_eq!(change.symbol, "users.full_name");
        assert_eq!(change.old_symbol.as_deref(), Some("users.display_name"));
        assert_eq!(
            (change.rule.as_str(), change.bump.as_str()),
            ("renamed", "major")
        );
    }

    #[test]
    fn a_unique_deletion_and_addition_pair_is_a_rename() {
        let mut file = FileSemantics {
            path: "main.tf".into(),
            language: "hcl".into(),
            symbols: vec![
                symbol("aws_instance.web", "removed", None),
                symbol("aws_instance.app", "added", None),
                // Another kind in the same file is not paired with them.
                symbol("aws_s3_bucket.logs", "added", None),
            ],
            ..FileSemantics::default()
        };
        apply(&Ruleset::declarative(), &mut file, None);
        let names: Vec<(&str, &str, Option<&str>)> = file
            .symbols
            .iter()
            .map(|s| (s.name.as_str(), s.change.as_str(), s.old_name.as_deref()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("aws_instance.app", "renamed", Some("aws_instance.web")),
                ("aws_s3_bucket.logs", "added", None),
            ]
        );
        assert_eq!(file.model_changes[0].bump, "major");
    }

    #[test]
    fn ambiguous_pairs_stay_removed_and_added() {
        let mut file = FileSemantics {
            path: "main.tf".into(),
            language: "hcl".into(),
            symbols: vec![
                symbol("aws_instance.a", "removed", None),
                symbol("aws_instance.b", "removed", None),
                symbol("aws_instance.c", "added", None),
            ],
            ..FileSemantics::default()
        };
        apply(&Ruleset::declarative(), &mut file, None);
        assert_eq!(file.symbols.len(), 3);
        assert!(file.model_changes.iter().all(|c| c.rule != "renamed"));
    }

    // ----- model rules (#24) -----

    /// An MFL-shaped tree: `table { column { key = value … } … }`, attribute values given as
    /// their child's label (no positions, so no source is needed).
    fn table(name: &str, columns: &[(&str, &[(&str, &str)])]) -> Value {
        json!({
            "node_type": "block",
            "label": name,
            "children": columns.iter().map(|(column, attributes)| json!({
                "node_type": "block",
                "label": format!("{name}.{column}"),
                "parent_type": name,
                "children": attributes.iter().map(|(key, value)| json!({
                    "node_type": "assignment",
                    "label": key,
                    "children": [{"node_type": "type_expression", "label": value}],
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }

    fn model(tables: &[Value]) -> Value {
        json!({"node_type": "source_file", "label": "model", "children": tables})
    }

    fn findings(
        old: &Value,
        new: &Value,
        symbols: Vec<SymbolChange>,
    ) -> Vec<(String, String, String)> {
        let mut file = FileSemantics {
            path: "model/app.mfl".into(),
            language: "mfl".into(),
            symbols,
            ..FileSemantics::default()
        };
        apply(&Ruleset::declarative(), &mut file, Some((old, "", new, "")));
        file.model_changes
            .iter()
            .map(|c| (c.symbol.clone(), c.rule.clone(), c.bump.clone()))
            .collect()
    }

    fn triple(symbol: &str, rule: &str, bump: &str) -> (String, String, String) {
        (symbol.into(), rule.into(), bump.into())
    }

    const EMAIL: (&str, &[(&str, &str)]) =
        ("email", &[("type", "varchar(512)"), ("nullable", "false")]);

    #[test]
    fn removing_a_definition_is_major_once() {
        let old = model(&[
            table("users", &[EMAIL, ("legacy", &[("type", "text")])]),
            table("audit", &[("at", &[("type", "timestamp")])]),
        ]);
        let new = model(&[table("users", &[EMAIL])]);
        // The removed table's columns are not listed again.
        assert_eq!(
            findings(&old, &new, Vec::new()),
            vec![
                triple("audit", "removed", "major"),
                triple("users.legacy", "removed", "major"),
            ]
        );
    }

    #[test]
    fn adding_fields_depends_on_whether_writers_must_supply_them() {
        let old = model(&[table("users", &[EMAIL])]);
        let new = model(&[
            table(
                "users",
                &[
                    EMAIL,
                    ("nickname", &[("type", "text")]),
                    ("display", &[("type", "text"), ("nullable", "true")]),
                    ("tenant_id", &[("type", "uuid"), ("nullable", "false")]),
                    (
                        "plan",
                        &[
                            ("type", "text"),
                            ("nullable", "false"),
                            ("default", "'free'"),
                        ],
                    ),
                    ("region", &[("type", "text"), ("required", "true")]),
                ],
            ),
            table(
                "teams",
                &[("id", &[("type", "uuid"), ("nullable", "false")])],
            ),
        ]);
        let mut got = findings(&old, &new, Vec::new());
        got.sort();
        assert_eq!(
            got,
            vec![
                // A new table is an addition; its own required columns break nobody.
                triple("teams", "added", "minor"),
                triple("users.display", "added_optional", "minor"),
                triple("users.nickname", "added_optional", "minor"),
                triple("users.plan", "added_optional", "minor"),
                triple("users.region", "added_required", "major"),
                triple("users.tenant_id", "added_required", "major"),
            ]
        );
    }

    #[test]
    fn type_changes_are_narrowed_widened_or_changed() {
        let case = |before: &str, after: &str| {
            let old = model(&[table("t", &[("c", &[("type", before)])])]);
            let new = model(&[table("t", &[("c", &[("type", after)])])]);
            let got = findings(&old, &new, Vec::new());
            got.first()
                .map(|(_, rule, _)| rule.clone())
                .unwrap_or_default()
        };
        assert_eq!(case("varchar(512)", "varchar(255)"), "type_narrowed");
        assert_eq!(case("varchar(255)", "varchar(512)"), "type_widened");
        assert_eq!(case("decimal(12, 2)", "decimal(10, 2)"), "type_narrowed");
        assert_eq!(case("decimal(10,2)", "decimal(12, 2)"), "type_widened");
        // More scale in the same precision leaves fewer integer digits.
        assert_eq!(case("decimal(10, 2)", "decimal(10, 4)"), "type_narrowed");
        assert_eq!(case("decimal(10, 2)", "decimal(12, 4)"), "type_widened");
        assert_eq!(case("bigint", "int"), "type_narrowed");
        assert_eq!(case("integer", "bigint"), "type_widened");
        assert_eq!(case("varchar(64)", "text"), "type_widened");
        assert_eq!(case("text", "varchar(64)"), "type_narrowed");
        assert_eq!(case("varchar(64)", "varchar"), "type_widened");
        assert_eq!(case("text", "uuid"), "type_changed");
        assert_eq!(
            case("map(string, int32)", "map(string, int64)"),
            "type_changed"
        );
        // The same type written differently is no change.
        assert_eq!(case("Decimal(12,2)", "decimal(12, 2)"), "");
    }

    #[test]
    fn type_changes_record_before_and_after() {
        let old = model(&[table("users", &[EMAIL])]);
        let new = model(&[table(
            "users",
            &[("email", &[("type", "varchar(255)"), ("nullable", "false")])],
        )]);
        let mut file = FileSemantics {
            path: "model/app.mfl".into(),
            ..FileSemantics::default()
        };
        apply(
            &Ruleset::declarative(),
            &mut file,
            Some((&old, "", &new, "")),
        );
        let change = &file.model_changes[0];
        assert_eq!(change.change, "type_changed");
        assert_eq!(change.before.as_deref(), Some("varchar(512)"));
        assert_eq!(change.after.as_deref(), Some("varchar(255)"));
        assert_eq!(change.bump, "major");
    }

    #[test]
    fn making_a_field_required_is_major() {
        let old = model(&[table("users", &[("bio", &[("type", "text")])])]);
        let new = model(&[table(
            "users",
            &[("bio", &[("type", "text"), ("nullable", "false")])],
        )]);
        assert_eq!(
            findings(&old, &new, Vec::new()),
            vec![triple("users.bio", "made_required", "major")]
        );
        // With a default existing writers are unaffected.
        let new = model(&[table(
            "users",
            &[(
                "bio",
                &[("type", "text"), ("nullable", "false"), ("default", "''")],
            )],
        )]);
        assert!(findings(&old, &new, Vec::new()).is_empty());
    }

    #[test]
    fn a_renamed_definition_is_not_also_removed_and_added() {
        let old = model(&[table(
            "users",
            &[EMAIL, ("display_name", &[("type", "text")])],
        )]);
        let new = model(&[table("users", &[EMAIL, ("full_name", &[("type", "text")])])]);
        let renamed = symbol("users.full_name", "renamed", Some("users.display_name"));
        assert_eq!(
            findings(&old, &new, vec![renamed]),
            vec![triple("users.full_name", "renamed", "major")]
        );
        // A renamed table renames its columns: one finding, and the columns still compare.
        let new = model(&[table(
            "accounts",
            &[("email", &[("type", "varchar(255)"), ("nullable", "false")])],
        )]);
        let old = model(&[table("users", &[EMAIL])]);
        let symbols = vec![
            symbol("accounts", "renamed", Some("users")),
            symbol("accounts.email", "renamed", Some("users.email")),
        ];
        assert_eq!(
            findings(&old, &new, symbols),
            vec![
                triple("accounts", "renamed", "major"),
                triple("accounts.email", "type_narrowed", "major"),
            ]
        );
    }

    /// HCL nests attributes in a `body` and labels blocks by keyword and names.
    #[test]
    fn hcl_shaped_trees_name_definitions_by_address() {
        let variable = |name: &str, kind: &str| {
            json!({"node_type": "block", "label": format!("variable {name}"), "children": [
                {"node_type": "body", "label": "body", "children": [
                    {"node_type": "attribute", "label": "type", "children": [{"node_type": "identifier", "label": kind}]},
                ]},
            ]})
        };
        let tree = |blocks: Vec<Value>| {
            json!({"node_type": "config_file", "label": "config_file", "children": [
                {"node_type": "body", "label": "body", "children": blocks},
            ]})
        };
        let old = tree(vec![
            variable("region", "string"),
            variable("zones", "number"),
        ]);
        let new = tree(vec![variable("region", "number")]);
        let mut got = findings(&old, &new, Vec::new());
        got.sort();
        assert_eq!(
            got,
            vec![
                triple("variable.region", "type_changed", "major"),
                triple("variable.zones", "removed", "major"),
            ]
        );
    }

    #[test]
    fn attribute_values_come_from_the_source() {
        let source =
            "table \"users\" {\n  column \"email\" { type = varchar(255) nullable = false }\n}\n";
        let tree = json!({"node_type": "source_file", "label": "model", "children": [
            {"node_type": "block", "label": "users", "children": [
                {"node_type": "block", "label": "users.email", "children": [
                    {"node_type": "assignment", "label": "type",
                     "position": {"start_line": 1, "start_col": 19, "end_line": 1, "end_col": 38}},
                    {"node_type": "assignment", "label": "nullable",
                     "position": {"start_line": 1, "start_col": 39, "end_line": 1, "end_col": 55}},
                ]},
            ]},
        ]});
        let found = definitions(&Ruleset::declarative(), &tree, source);
        let email = &found["users.email"];
        assert_eq!(email.parent.as_deref(), Some("users"));
        assert_eq!(email.attributes["type"], "varchar(255)");
        assert_eq!(email.attributes["nullable"], "false");
    }

    #[test]
    fn without_trees_the_engine_symbols_are_used() {
        let mut file = FileSemantics {
            path: "schema.proto".into(),
            language: "proto".into(),
            symbols: vec![
                symbol("User.email", "removed", None),
                symbol("Team", "added", None),
            ],
            ..FileSemantics::default()
        };
        // Different scopes: not paired into a rename.
        apply(&Ruleset::declarative(), &mut file, None);
        let rules: Vec<&str> = file.model_changes.iter().map(|c| c.rule.as_str()).collect();
        assert_eq!(rules, vec!["removed", "added"]);
    }

    #[test]
    fn rule_configuration_is_validated() {
        let rules = SemverRules::from_raw(Some(&json!({
            "mfl": {
                "bumps": {"type_widened": "patch", "added": "none"},
                "definition_node_types": ["block", "property_definition"],
                "type_attributes": ["Type", "datatype"],
                "required_when": {"Optional": ["false"]},
                "required_by_default": true,
                "type_families": [["int32", "int64"]],
            }
        })))
        .unwrap();
        let mfl = rules.for_language("mfl").unwrap();
        assert_eq!(mfl.bump("type_widened"), "patch");
        assert_eq!(mfl.bump("removed"), "major");
        assert_eq!(mfl.type_attributes, vec!["type", "datatype"]);
        assert!(mfl.required_when.contains_key("optional"));
        assert!(mfl.required_by_default);
        assert_eq!(mfl.compare_types("int64", "int32"), Some("type_narrowed"));
        let error = |raw: Value| SemverRules::from_raw(Some(&raw)).unwrap_err().to_string();
        assert!(error(json!({"mfl": {"type_attributes": "type"}})).contains("list of strings"));
        assert!(error(json!({"mfl": {"required_by_default": "yes"}})).contains("true or false"));
        assert!(error(json!({"mfl": {"type_families": [["a", 1]]}})).contains("list of strings"));
    }

    fn change(symbol: &str, change: &str, rule: &str, bump: &str) -> ModelChange {
        ModelChange {
            symbol: symbol.into(),
            change: change.into(),
            file: "model/app.mfl".into(),
            old_symbol: None,
            before: None,
            after: None,
            rule: rule.into(),
            bump: bump.into(),
        }
    }

    #[test]
    fn phrases_name_the_symbol_and_the_change() {
        let mut renamed = change("users.full_name", "renamed", "renamed", "major");
        renamed.old_symbol = Some("users.display_name".into());
        let mut narrowed = change("users.email", "type_changed", "type_narrowed", "major");
        narrowed.before = Some("varchar(512)".into());
        narrowed.after = Some("varchar(255)".into());
        let added = change("users.nickname", "added", "added_optional", "minor");
        let required = change("users.tenant_id", "added", "added_required", "major");
        let removed = change("users.legacy", "removed", "removed", "major");
        let made = change("users.bio", "made_required", "made_required", "major");
        let phrases: Vec<String> = [&renamed, &narrowed, &added, &required, &removed, &made]
            .iter()
            .map(|c| change_phrase(c))
            .collect();
        assert_eq!(
            phrases,
            vec![
                "renamed `users.display_name` to `users.full_name`",
                "changed the type of `users.email` from `varchar(512)` to `varchar(255)`",
                "added `users.nickname`",
                "added required `users.tenant_id`",
                "removed `users.legacy`",
                "made `users.bio` required",
            ]
        );
        assert_eq!(
            bump_reason(&[renamed.clone(), narrowed.clone(), added.clone()], Some("major")).unwrap(),
            "Major bump: `users.display_name` renamed to `users.full_name`; `users.email` type narrowed."
        );
        assert_eq!(
            bump_reason(std::slice::from_ref(&added), Some("minor")).unwrap(),
            "Minor bump: optional field `users.nickname` added."
        );
        let many = vec![removed.clone(); 5];
        assert!(bump_reason(&many, Some("major"))
            .unwrap()
            .ends_with(" and 2 more."));
        assert!(bump_reason(&[added], None).is_none());
    }

    #[test]
    fn level_order() {
        assert_eq!(max_level("minor", "major"), "major");
        assert_eq!(max_level("patch", "none"), "patch");
        assert!(level_rank("major") > level_rank("minor"));
    }
}
