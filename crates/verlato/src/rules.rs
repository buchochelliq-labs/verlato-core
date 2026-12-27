//! Per-language semver rulesets for declarative sources: schemas, data models and
//! infrastructure (issue #24).
//!
//! Code keeps the code rules: a removed or renamed public symbol is a *possible* API break that
//! a reviewer confirms. In a declarative language the compatibility rules are mechanical. A
//! renamed Terraform resource is destroyed and recreated, and a renamed column breaks every
//! query that reads it. A ruleset turns those changes into a release level.
//!
//! Rulesets are keyed by the language id IntentumDiff reports for a file, which for a
//! third-party parser is its plugin id (`mfl`). `semver_rules` in `verlato.json` configures
//! them; without configuration the `declarative` preset applies to [`DEFAULT_DECLARATIVE`].

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Value;

use crate::semantic::{node_text, source_lines, FileSemantics, ModelChange};

/// Release levels, lowest first.
pub const LEVELS: &[&str] = &["none", "patch", "minor", "major"];

/// The rules a ruleset sets a level for, with the `declarative` preset's levels.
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

/// The languages the `declarative` preset applies to without configuration. `sql` is left out:
/// SQL files are as often migrations and queries as schema definitions.
pub const DEFAULT_DECLARATIVE: &[&str] = &["hcl", "proto", "graphql"];

/// The keys a ruleset object may have.
const RULESET_KEYS: &[&str] = &[
    "extends",
    "bumps",
    "definition_node_types",
    "attribute_node_types",
    "value_node_types",
    "type_attributes",
    "default_attributes",
    "required_when",
    "required_by_default",
    "type_families",
];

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
    /// Parser node types that are definitions (tables, columns, resources, messages, fields).
    pub definition_node_types: Vec<String>,
    /// Parser node types that are `key = value` attributes of a definition, keyed by their
    /// label and valued by the source text after `=` (or `:`).
    pub attribute_node_types: Vec<String>,
    /// Parser node type → attribute key, for child nodes whose label is the value
    /// (protobuf's `type`, GraphQL's `field_type`).
    pub value_node_types: BTreeMap<String, String>,
    /// Attribute keys holding a field's type.
    pub type_attributes: Vec<String>,
    /// Attribute keys giving a field a default value, so writers need not supply it.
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
    /// The `declarative` preset with the node types of HCL-shaped trees (`block`s with
    /// `attribute`s), which third-party model parsers such as MFL also produce.
    pub fn declarative() -> Self {
        Self {
            bumps: DECLARATIVE_BUMPS
                .iter()
                .map(|(rule, level)| ((*rule).to_owned(), (*level).to_owned()))
                .collect(),
            definition_node_types: strings(&["block"]),
            attribute_node_types: strings(&["assignment", "attribute"]),
            value_node_types: BTreeMap::new(),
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

    /// The `declarative` preset with the node types the bundled parser for `language` uses.
    /// protobuf and GraphQL fields carry their type as a child node, not an attribute, and
    /// their fields are optional for writers (proto3; a GraphQL field added to a type).
    pub fn declarative_for(language: &str) -> Self {
        let mut ruleset = Self::declarative();
        let values = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(node, key)| ((*node).to_owned(), (*key).to_owned()))
                .collect()
        };
        match language {
            "proto" | "protobuf" => {
                ruleset.definition_node_types = strings(&[
                    "message",
                    "enum",
                    "service",
                    "field",
                    "map_field",
                    "oneof_field",
                    "enum_field",
                    "rpc",
                ]);
                ruleset.attribute_node_types = Vec::new();
                ruleset.value_node_types = values(&[("type", "type"), ("key_type", "key_type")]);
            }
            "graphql" => {
                ruleset.definition_node_types =
                    strings(&["type_definition", "field", "enum_value"]);
                ruleset.attribute_node_types = Vec::new();
                ruleset.value_node_types =
                    values(&[("field_type", "type"), ("default_value", "default")]);
            }
            _ => {}
        }
        ruleset
    }

    fn empty_for(language: &str) -> Self {
        let mut ruleset = Self::declarative_for(language);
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
                "declarative" => Ok(Some(Self::declarative_for(language))),
                "off" | "none" => Ok(None),
                other => bail!(
                    "semver_rules.{language}: unknown preset {other:?} (expected \"declarative\", \"off\" or an object)"
                ),
            };
        }
        let object = raw.as_object().with_context(|| {
            format!("semver_rules.{language}: expected \"declarative\", \"off\" or an object")
        })?;
        for key in object.keys() {
            if !RULESET_KEYS.contains(&key.as_str()) {
                bail!(
                    "semver_rules.{language}: unknown key {key:?} (known: {})",
                    RULESET_KEYS.join(", ")
                );
            }
        }
        let mut ruleset = match object.get("extends").map(|v| v.as_str()) {
            None | Some(Some("declarative")) => Self::declarative_for(language),
            Some(Some("none")) => Self::empty_for(language),
            Some(_) => bail!(
                "semver_rules.{language}.extends: expected \"declarative\" or \"none\", got {}",
                object["extends"]
            ),
        };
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
        if let Some(value) = object.get("value_node_types") {
            let map = value.as_object().with_context(|| {
                format!(
                    "semver_rules.{language}.value_node_types: expected an object of node type → attribute key"
                )
            })?;
            ruleset.value_node_types = map
                .iter()
                .map(|(node, key)| {
                    let key = key.as_str().with_context(|| {
                        format!(
                            "semver_rules.{language}.value_node_types.{node}: expected a string"
                        )
                    })?;
                    Ok((node.clone(), key.trim().to_lowercase()))
                })
                .collect::<Result<_>>()?;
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
                .map(|l| ((*l).to_owned(), Some(Ruleset::declarative_for(l))))
                .collect(),
        }
    }
}

impl SemverRules {
    /// No rules for any language.
    pub fn off() -> Self {
        Self {
            languages: BTreeMap::new(),
        }
    }

    /// The built-in defaults with `semver_rules` from `verlato.json` laid over them.
    /// `"semver_rules": "off"` turns every ruleset off, the defaults included.
    pub fn from_raw(raw: Option<&Value>) -> Result<Self> {
        let mut rules = Self::default();
        let Some(raw) = raw.filter(|v| !v.is_null()) else {
            return Ok(rules);
        };
        if let Some(preset) = raw.as_str() {
            return match preset.trim().to_lowercase().as_str() {
                "off" | "none" => Ok(Self::off()),
                "default" | "declarative" => Ok(rules),
                other => bail!(
                    "semver_rules: unknown value {other:?} (expected \"off\" or an object keyed by language id)"
                ),
            };
        }
        let object = raw
            .as_object()
            .context("semver_rules: expected \"off\" or an object keyed by language id")?;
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

    /// Whether any language has rules.
    pub fn any(&self) -> bool {
        self.languages.values().any(Option::is_some)
    }

    /// A short fingerprint of the effective rulesets, part of the semantic cache key: the
    /// findings are stored in the digests, so changed rules must re-review.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let text = serde_json::to_string(self).unwrap_or_default();
        hex::encode(Sha256::digest(text.as_bytes()))[..8].to_owned()
    }
}

// ---------------------------------------------------------------------------
// applying a ruleset to a file
// ---------------------------------------------------------------------------

/// Both revisions of a file, parsed: `(old tree, old source, new tree, new source)`.
pub type Revisions<'a> = (&'a Value, &'a str, &'a Value, &'a str);

/// The most findings kept per file.
const MAX_FINDINGS_PER_FILE: usize = 24;

/// Apply a ruleset to a file digest, recording its findings in `file.model_changes`. With
/// both revisions' trees the definitions themselves are compared (renames, removals,
/// additions, type and nullability changes); without them only the engine's symbols are used.
pub fn apply(ruleset: &Ruleset, file: &mut FileSemantics, revisions: Option<Revisions<'_>>) {
    let mut changes = match revisions {
        Some((old_tree, old_source, new_tree, new_source)) => {
            let old = definitions(ruleset, &file.language, old_tree, old_source);
            let new = definitions(ruleset, &file.language, new_tree, new_source);
            compare_definitions(ruleset, &file.path, &old, &new, &engine_renames(file))
        }
        None => symbol_findings(ruleset, file),
    };
    changes.truncate(MAX_FINDINGS_PER_FILE);
    file.model_changes = changes;
}

/// The renames the engine found (`RENAME`, or a `MODIFICATION` whose definition label
/// changed), as `(old name, new name)`.
fn engine_renames(file: &FileSemantics) -> Vec<(String, String)> {
    file.symbols
        .iter()
        .filter(|s| s.change == "renamed")
        .filter_map(|s| Some((s.old_name.clone()?, s.name.clone())))
        .collect()
}

/// Findings from the engine's symbols alone, when a revision could not be parsed.
fn symbol_findings(ruleset: &Ruleset, file: &FileSemantics) -> Vec<ModelChange> {
    file.symbols
        .iter()
        .filter_map(|symbol| {
            let rule = match symbol.change.as_str() {
                "renamed" => "renamed",
                "removed" => "removed",
                "added" => "added",
                _ => return None,
            };
            let mut change = model_change(ruleset, &file.path, &symbol.name, rule, rule);
            change.old_symbol = symbol.old_name.clone().filter(|_| rule == "renamed");
            Some(change)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// release-note wording (#25)
// ---------------------------------------------------------------------------

/// What happened to the definition, for a release note: "renamed `a` to `b`", "changed the type
/// of `users.email` from `varchar(512)` to `varchar(255)`", "added `users.nickname`".
pub fn change_phrase(change: &ModelChange) -> String {
    let symbol = format!("`{}`", change.symbol);
    match change.change.as_str() {
        "renamed" => match &change.old_symbol {
            Some(old) => format!("renamed `{old}` to {symbol}"),
            None => format!("renamed {symbol}"),
        },
        "removed" => format!("removed {symbol}"),
        "type_changed" => match (&change.before, &change.after) {
            (Some(before), Some(after)) => {
                format!("changed the type of {symbol} from `{before}` to `{after}`")
            }
            _ => format!("changed the type of {symbol}"),
        },
        "made_required" => format!("made {symbol} required"),
        _ if change.rule == "added_required" => format!("added required {symbol}"),
        _ => format!("added {symbol}"),
    }
}

/// Why a finding sets the level: "`users.email` type narrowed".
pub fn reason_phrase(change: &ModelChange) -> String {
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
        "added_required" => format!("required {symbol} added without a default"),
        "added_optional" => format!("optional {symbol} added"),
        _ => format!("{symbol} added"),
    }
}

/// The order findings are written in a note: renames, removals, type changes, newly required
/// fields, then additions.
pub fn note_order(change: &ModelChange) -> usize {
    match change.change.as_str() {
        "renamed" => 0,
        "removed" => 1,
        "type_changed" => 2,
        "made_required" => 3,
        _ => 4,
    }
}

// ---------------------------------------------------------------------------
// definitions and their attributes, compared across revisions
// ---------------------------------------------------------------------------

/// Bound on a recorded attribute value (`varchar(255)`).
const MAX_VALUE_CHARS: usize = 80;
const MAX_TREE_DEPTH: usize = 256;

/// A definition in one revision.
#[derive(Debug, Clone, PartialEq)]
struct Definition {
    /// The enclosing definition's qualified name.
    parent: Option<String>,
    /// What kind of definition it is (its node type, and for HCL its block type), so a rename
    /// only pairs definitions of one kind.
    kind: String,
    attributes: BTreeMap<String, String>,
}

/// Every definition of a parsed tree (`parse_to_tree`), by qualified name. Nested definitions
/// are named under their enclosing one (`users.email`) unless the parser already qualifies
/// them; attributes are the attribute nodes below a definition, up to the next definition.
fn definitions(
    ruleset: &Ruleset,
    language: &str,
    tree: &Value,
    source: &str,
) -> BTreeMap<String, Definition> {
    let lines = source_lines(source);
    let mut found = BTreeMap::new();
    let walk = Walk {
        ruleset,
        hcl: crate::visibility::is_hcl(language),
        lines: &lines,
    };
    walk.collect(tree, None, &mut found, 0);
    found
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn str_of<'a>(node: &'a Value, key: &str) -> &'a str {
    node.get(key).and_then(Value::as_str).unwrap_or("")
}

struct Walk<'a> {
    ruleset: &'a Ruleset,
    hcl: bool,
    lines: &'a [&'a [u8]],
}

impl Walk<'_> {
    fn is_definition_type(&self, node: &Value) -> bool {
        let node_type = str_of(node, "node_type");
        self.ruleset
            .definition_node_types
            .iter()
            .any(|t| t == node_type)
    }

    /// A definition's own name and kind. HCL blocks are labelled with their block type and
    /// labels (`resource aws_instance web`, `column email`): a Terraform block is named by its
    /// address (`aws_instance.web`), any other by its last label; a block without labels
    /// (`lifecycle`) is not a definition.
    fn name_of(&self, node: &Value) -> Option<(String, String)> {
        let label = str_of(node, "label").trim();
        let node_type = str_of(node, "node_type");
        if self.hcl {
            if let Some(address) = crate::visibility::terraform_address(label) {
                let words: Vec<&str> = label.split_whitespace().collect();
                let kind = words[..words.len() - 1].join(" ");
                return Some((address, format!("{node_type}:{kind}")));
            }
            let words: Vec<&str> = label
                .split_whitespace()
                .map(|w| w.trim_matches('"'))
                .collect();
            return match words.as_slice() {
                [kind @ .., name] if !kind.is_empty() && is_symbol(name) => Some((
                    (*name).to_owned(),
                    format!("{node_type}:{}", kind.join(" ")),
                )),
                _ => None,
            };
        }
        (is_symbol(label) && label != node_type).then(|| (label.to_owned(), node_type.to_owned()))
    }

    fn collect(
        &self,
        node: &Value,
        scope: Option<&str>,
        found: &mut BTreeMap<String, Definition>,
        depth: usize,
    ) {
        if depth > MAX_TREE_DEPTH {
            return;
        }
        if self.is_definition_type(node) {
            if let Some((label, kind)) = self.name_of(node) {
                let name = match scope {
                    Some(scope) if !label.starts_with(&format!("{scope}.")) => {
                        format!("{scope}.{label}")
                    }
                    _ => label,
                };
                let mut attributes = BTreeMap::new();
                for child in children(node) {
                    self.gather(child, &mut attributes, depth + 1);
                }
                found.entry(name.clone()).or_insert(Definition {
                    parent: scope.map(str::to_owned),
                    kind,
                    attributes,
                });
                for child in children(node) {
                    self.collect(child, Some(&name), found, depth + 1);
                }
                return;
            }
        }
        for child in children(node) {
            self.collect(child, scope, found, depth + 1);
        }
    }

    /// Attribute and value nodes below a definition, through containers (HCL's `body`) but not
    /// into nested definitions or blocks.
    fn gather(&self, node: &Value, attributes: &mut BTreeMap<String, String>, depth: usize) {
        if depth > MAX_TREE_DEPTH || self.is_definition_type(node) {
            return;
        }
        let node_type = str_of(node, "node_type");
        if let Some(key) = self.ruleset.value_node_types.get(node_type) {
            let value = str_of(node, "label").trim();
            if !value.is_empty() {
                attributes
                    .entry(key.clone())
                    .or_insert_with(|| bounded(value));
            }
            return;
        }
        if self
            .ruleset
            .attribute_node_types
            .iter()
            .any(|t| t == node_type)
        {
            let key = str_of(node, "label").trim().to_lowercase();
            if !key.is_empty() {
                if let Some(value) = attribute_value(node, self.lines) {
                    attributes.entry(key).or_insert(value);
                }
            }
            return;
        }
        for child in children(node) {
            self.gather(child, attributes, depth + 1);
        }
    }
}

fn bounded(value: &str) -> String {
    value.chars().take(MAX_VALUE_CHARS).collect()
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
        children(node)
            .first()
            .map(|c| str_of(c, "label").to_owned())
            .filter(|l| !l.is_empty())
    })?;
    Some(bounded(&value))
}

fn is_symbol(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(char::is_whitespace)
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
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

    /// Whether every writer must give the field a value: it has no default, and either a
    /// `required_when` attribute says so or the language's fields are required by default.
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
        // The first family both types are in decides.
        let position =
            |members: &[String], base: &str| members.iter().position(|m| parse_type(m).0 == base);
        let ranks = self
            .type_families
            .iter()
            .chain(BUILTIN_TYPE_FAMILIES.iter())
            .find_map(|members| Some((position(members, &old.0)?, position(members, &new.0)?)));
        match ranks {
            Some((x, y)) if x != y => Some(if y > x {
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
        .map(|family| strings(family))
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

/// The same base type with different size arguments.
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

/// An old-revision name as the renames rename it (`users.display_name.x` follows a rename of
/// `users.display_name`).
fn renamed_name(name: &str, renames: &[(String, String)]) -> String {
    if let Some((_, new)) = renames.iter().find(|(old, _)| old == name) {
        return new.clone();
    }
    // The innermost renamed definition the name is in.
    renames
        .iter()
        .filter_map(|(old, new)| Some((old.len(), new, name.strip_prefix(&format!("{old}."))?)))
        .max_by_key(|(length, _, _)| *length)
        .map_or_else(|| name.to_owned(), |(_, new, rest)| format!("{new}.{rest}"))
}

/// Removed and added definitions of one kind under one parent.
type Bucket = (Vec<String>, Vec<String>);

/// The renames between two revisions: the engine's, where both names are definitions, then
/// one removed and one added definition of the same kind under the same parent, when they are
/// the only such pair. IntentumDiff reports a renamed declarative block as a deletion and an
/// addition (intentumdiff-core#339). Only declarative files are paired: in code, removing one
/// function and adding another is common and not a rename. Outer renames come first, so a
/// renamed table's columns are not renamed again.
fn find_renames(
    old: &BTreeMap<String, Definition>,
    new: &BTreeMap<String, Definition>,
    engine: &[(String, String)],
) -> Vec<(String, String)> {
    let mut renames: Vec<(String, String)> = Vec::new();
    for (from, to) in engine {
        if old.contains_key(from) && new.contains_key(to) && !old.contains_key(to) {
            renames.push((from.clone(), to.clone()));
        }
    }
    // Pair level by level, outermost first, so a rename of a parent is known before its
    // children are compared.
    let depth = |name: &str, definitions: &BTreeMap<String, Definition>| {
        let mut depth = 0;
        let mut parent = definitions.get(name).and_then(|d| d.parent.clone());
        while let Some(p) = parent {
            depth += 1;
            parent = definitions.get(&p).and_then(|d| d.parent.clone());
        }
        depth
    };
    let deepest = old.keys().map(|n| depth(n, old)).max().unwrap_or(0);
    for level in 0..=deepest {
        let mapped = |name: &str, renames: &[(String, String)]| renamed_name(name, renames);
        let mut buckets: BTreeMap<(Option<String>, String), Bucket> = BTreeMap::new();
        for (name, definition) in old {
            if depth(name, old) != level {
                continue;
            }
            let renamed = mapped(name, &renames);
            if new.contains_key(&renamed) {
                continue;
            }
            let parent = definition.parent.as_deref().map(|p| mapped(p, &renames));
            buckets
                .entry((parent, definition.kind.clone()))
                .or_default()
                .0
                .push(name.clone());
        }
        let old_names: std::collections::BTreeSet<String> =
            old.keys().map(|n| mapped(n, &renames)).collect();
        for (name, definition) in new {
            if old_names.contains(name) {
                continue;
            }
            if let Some(bucket) =
                buckets.get_mut(&(definition.parent.clone(), definition.kind.clone()))
            {
                bucket.1.push(name.clone());
            }
        }
        for (removed, added) in buckets.values() {
            if let ([from], [to]) = (removed.as_slice(), added.as_slice()) {
                renames.push((from.clone(), to.clone()));
                continue;
            }
            // Several of a kind (a column renamed next to one added): a removed definition
            // and the one added definition with exactly its attributes, when neither has
            // another such match.
            let same = |from: &String, to: &String| {
                let attributes = &old[from].attributes;
                !attributes.is_empty() && *attributes == new[to].attributes
            };
            for from in removed {
                let matches: Vec<&String> = added.iter().filter(|to| same(from, to)).collect();
                if let [to] = matches.as_slice() {
                    if removed.iter().filter(|other| same(other, to)).count() == 1 {
                        renames.push((from.clone(), (*to).clone()));
                    }
                }
            }
        }
    }
    renames
}

/// Compare the definitions of both revisions: renamed, removed, added (required or optional),
/// type changed and made required. Renamed definitions (and everything in them) are matched by
/// their new name, so a rename is not also a removal and an addition.
fn compare_definitions(
    ruleset: &Ruleset,
    path: &str,
    old: &BTreeMap<String, Definition>,
    new: &BTreeMap<String, Definition>,
    engine_renames: &[(String, String)],
) -> Vec<ModelChange> {
    let renames = find_renames(old, new, engine_renames);
    let mut changes = Vec::new();
    // A renamed table renames its columns' qualified names too: a rename that only follows
    // from another one is not a change of its own.
    for (index, (from, to)) in renames.iter().enumerate() {
        let others: Vec<(String, String)> = renames
            .iter()
            .enumerate()
            .filter(|(other, (outer, _))| *other != index && from.starts_with(&format!("{outer}.")))
            .map(|(_, rename)| rename.clone())
            .collect();
        let followed = renamed_name(from, &others);
        if followed != *to {
            let mut change = model_change(ruleset, path, to, "renamed", "renamed");
            change.old_symbol = Some(from.clone());
            changes.push(change);
        }
    }
    let old: BTreeMap<String, Definition> = old
        .iter()
        .map(|(name, definition)| {
            let mut definition = definition.clone();
            definition.parent = definition.parent.map(|p| renamed_name(&p, &renames));
            (renamed_name(name, &renames), definition)
        })
        .collect();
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
            // Part of a new definition: it is added with it.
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
    use crate::semantic::SymbolChange;
    use serde_json::json;

    type Triple = (String, String, String);

    fn triple(symbol: &str, rule: &str, bump: &str) -> Triple {
        (symbol.into(), rule.into(), bump.into())
    }

    fn findings_with(
        ruleset: &Ruleset,
        language: &str,
        old: (&Value, &str),
        new: (&Value, &str),
        symbols: Vec<SymbolChange>,
    ) -> Vec<ModelChange> {
        let mut file = FileSemantics {
            path: "model/app.mfl".into(),
            language: language.into(),
            symbols,
            ..FileSemantics::default()
        };
        apply(ruleset, &mut file, Some((old.0, old.1, new.0, new.1)));
        file.model_changes
    }

    fn triples(changes: &[ModelChange]) -> Vec<Triple> {
        let mut found: Vec<Triple> = changes
            .iter()
            .map(|c| (c.symbol.clone(), c.rule.clone(), c.bump.clone()))
            .collect();
        found.sort();
        found
    }

    // ----- configuration -----

    #[test]
    fn defaults_cover_declarative_languages_only() {
        let rules = SemverRules::default();
        for language in ["hcl", "proto", "graphql", "HCL"] {
            assert!(rules.for_language(language).is_some(), "{language}");
        }
        for language in ["sql", "mfl", "python", "rust"] {
            assert!(rules.for_language(language).is_none(), "{language}");
        }
        assert_eq!(rules.for_language("hcl").unwrap().bump("renamed"), "major");
        assert_eq!(rules.for_language("hcl").unwrap().bump("added"), "minor");
        assert_eq!(
            rules.for_language("proto").unwrap().definition_node_types[0],
            "message"
        );
        assert!(rules.any());
        assert!(!SemverRules::off().any());
    }

    #[test]
    fn config_adds_overrides_and_turns_off() {
        let rules = SemverRules::from_raw(Some(&json!({
            "mfl": "declarative",
            "sql": {"extends": "declarative", "type_families": [["smallserial", "serial", "bigserial"]]},
            "hcl": {"extends": "declarative", "bumps": {"type_widened": "patch"}},
            "proto": "off",
        })))
        .unwrap();
        assert!(rules.for_language("mfl").is_some());
        assert_eq!(
            rules.for_language("hcl").unwrap().bump("type_widened"),
            "patch"
        );
        assert_eq!(
            rules.for_language("hcl").unwrap().bump("type_narrowed"),
            "major"
        );
        assert!(rules.for_language("proto").is_none());
        // Untouched defaults stay.
        assert!(rules.for_language("graphql").is_some());
        assert_eq!(
            rules.for_language("sql").unwrap().type_families,
            vec![vec![
                "smallserial".to_owned(),
                "serial".into(),
                "bigserial".into()
            ]]
        );
        // `extends: none` starts from no levels.
        let none = SemverRules::from_raw(Some(
            &json!({"mfl": {"extends": "none", "bumps": {"removed": "major"}}}),
        ))
        .unwrap();
        let mfl = none.for_language("mfl").unwrap();
        assert_eq!(mfl.bump("removed"), "major");
        assert_eq!(mfl.bump("renamed"), "none");
        // Everything off.
        assert!(!SemverRules::from_raw(Some(&json!("off"))).unwrap().any());
        assert_eq!(SemverRules::from_raw(None).unwrap(), SemverRules::default());
    }

    #[test]
    fn config_errors_name_the_problem() {
        let error = |raw: Value| SemverRules::from_raw(Some(&raw)).unwrap_err().to_string();
        assert!(error(json!(["hcl"])).contains("expected \"off\" or an object"));
        assert!(error(json!("sometimes")).contains("unknown value"));
        assert!(error(json!({"hcl": "strict"})).contains("semver_rules.hcl: unknown preset"));
        assert!(error(json!({"hcl": 3})).contains("semver_rules.hcl"));
        assert!(error(json!({"hcl": {"extends": "strict"}})).contains("semver_rules.hcl.extends"));
        assert!(error(json!({"hcl": {"bump": {}}})).contains("unknown key \"bump\""));
        assert!(error(json!({"hcl": {"bumps": {"deleted": "major"}}}))
            .contains("unknown rule \"deleted\""));
        assert!(error(json!({"hcl": {"bumps": {"removed": "huge"}}}))
            .contains("semver_rules.hcl.bumps.removed"));
        assert!(error(json!({"hcl": {"type_attributes": "type"}}))
            .contains("expected a list of strings"));
        assert!(error(json!({"hcl": {"required_when": ["null"]}})).contains("required_when"));
        assert!(
            error(json!({"hcl": {"required_by_default": "yes"}})).contains("required_by_default")
        );
        assert!(error(json!({"hcl": {"type_families": "int"}})).contains("type_families"));
        assert!(error(json!({"hcl": {"value_node_types": {"type": 1}}}))
            .contains("value_node_types.type"));
    }

    #[test]
    fn the_fingerprint_follows_the_effective_rules() {
        let defaults = SemverRules::default().fingerprint();
        assert_eq!(defaults.len(), 8);
        assert_eq!(SemverRules::default().fingerprint(), defaults);
        // Configuring the default explicitly changes nothing.
        let explicit = SemverRules::from_raw(Some(&json!({"hcl": "declarative"}))).unwrap();
        assert_eq!(explicit.fingerprint(), defaults);
        let edited =
            SemverRules::from_raw(Some(&json!({"hcl": {"bumps": {"added": "patch"}}}))).unwrap();
        assert_ne!(edited.fingerprint(), defaults);
        let off = SemverRules::from_raw(Some(&json!({"proto": "off"}))).unwrap();
        assert_ne!(off.fingerprint(), defaults);
    }

    // ----- types -----

    #[test]
    fn types_are_narrowed_widened_or_changed() {
        let ruleset = Ruleset::declarative();
        let compare = |old: &str, new: &str| ruleset.compare_types(old, new);
        assert_eq!(
            compare("varchar(512)", "varchar(255)"),
            Some("type_narrowed")
        );
        assert_eq!(
            compare("varchar(255)", "varchar(512)"),
            Some("type_widened")
        );
        assert_eq!(compare("varchar(255)", "VARCHAR( 255 )"), None);
        assert_eq!(compare("varchar(255)", "varchar"), Some("type_widened"));
        assert_eq!(compare("text", "varchar(80)"), Some("type_narrowed"));
        assert_eq!(compare("char(2)", "text"), Some("type_widened"));
        assert_eq!(compare("bigint", "int"), Some("type_narrowed"));
        assert_eq!(compare("integer", "bigint"), Some("type_widened"));
        assert_eq!(compare("int4", "int"), None);
        assert_eq!(compare("int32", "int64"), Some("type_widened"));
        assert_eq!(compare("float", "double precision"), Some("type_widened"));
        assert_eq!(compare("date", "timestamp"), Some("type_widened"));
        assert_eq!(
            compare("decimal(12,2)", "decimal(10,2)"),
            Some("type_narrowed")
        );
        assert_eq!(
            compare("decimal(10,2)", "decimal(12,2)"),
            Some("type_widened")
        );
        // More fraction digits, fewer integer digits.
        assert_eq!(
            compare("numeric(10,2)", "numeric(10,4)"),
            Some("type_narrowed")
        );
        assert_eq!(compare("string", "number"), Some("type_changed"));
        assert_eq!(compare("int", "text"), Some("type_changed"));
        assert_eq!(compare("enum(a,b)", "enum(a,c)"), Some("type_changed"));
        assert_eq!(compare("\"string\"", "string"), None);
    }

    #[test]
    fn configured_type_families_widen() {
        let rules = SemverRules::from_raw(Some(&json!({
            "sql": {"type_families": [["smallserial", "serial", "bigserial"]]}
        })))
        .unwrap();
        let ruleset = rules.for_language("sql").unwrap();
        assert_eq!(
            ruleset.compare_types("serial", "bigserial"),
            Some("type_widened")
        );
        assert_eq!(
            ruleset.compare_types("bigserial", "smallserial"),
            Some("type_narrowed")
        );
        assert_eq!(
            Ruleset::declarative().compare_types("serial", "bigserial"),
            Some("type_changed")
        );
    }

    // ----- MFL-shaped trees: qualified block labels, values as child labels -----

    /// A tree the MFL parser produces: `table { column { key = value … } … }`, the column
    /// labels already qualified, attribute values given as their child's label (no positions).
    fn table(name: &str, columns: &[(&str, &[(&str, &str)])]) -> Value {
        json!({
            "node_type": "block",
            "label": name,
            "children": columns.iter().map(|(column, attributes)| json!({
                "node_type": "block",
                "label": format!("{name}.{column}"),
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

    fn mfl(old: &Value, new: &Value) -> Vec<ModelChange> {
        findings_with(
            &Ruleset::declarative(),
            "mfl",
            (old, ""),
            (new, ""),
            Vec::new(),
        )
    }

    const EMAIL: (&str, &[(&str, &str)]) =
        ("email", &[("type", "varchar(512)"), ("nullable", "false")]);
    const NAME: (&str, &[(&str, &str)]) = ("display_name", &[("type", "text")]);

    /// The three `wip` commits of issue #24 at once: a nullable column added, a column renamed,
    /// a column narrowed.
    #[test]
    fn the_issue_24_history_is_major_for_the_right_reasons() {
        let old = model(&[table("users", &[EMAIL, NAME])]);
        let new = model(&[table(
            "users",
            &[
                ("email", &[("type", "varchar(255)"), ("nullable", "false")]),
                ("full_name", &[("type", "text")]),
                ("nickname", &[("type", "text"), ("nullable", "true")]),
            ],
        )]);
        let changes = mfl(&old, &new);
        assert_eq!(
            triples(&changes),
            vec![
                triple("users.email", "type_narrowed", "major"),
                triple("users.full_name", "renamed", "major"),
                triple("users.nickname", "added_optional", "minor"),
            ]
        );
        let narrowed = changes.iter().find(|c| c.rule == "type_narrowed").unwrap();
        assert_eq!(narrowed.change, "type_changed");
        assert_eq!(narrowed.before.as_deref(), Some("varchar(512)"));
        assert_eq!(narrowed.after.as_deref(), Some("varchar(255)"));
        let renamed = changes.iter().find(|c| c.rule == "renamed").unwrap();
        assert_eq!(renamed.old_symbol.as_deref(), Some("users.display_name"));
        assert_eq!(
            change_phrase(narrowed),
            "changed the type of `users.email` from `varchar(512)` to `varchar(255)`"
        );
        assert_eq!(
            change_phrase(renamed),
            "renamed `users.display_name` to `users.full_name`"
        );
        assert_eq!(reason_phrase(narrowed), "`users.email` type narrowed");
        assert_eq!(
            reason_phrase(renamed),
            "`users.display_name` renamed to `users.full_name`"
        );
    }

    #[test]
    fn removing_a_definition_is_major_once() {
        let old = model(&[table("users", &[EMAIL, NAME]), table("teams", &[NAME])]);
        let new = model(&[table("users", &[EMAIL])]);
        // `teams` and its column went together; `users.display_name` alone. Two removals of
        // different kinds or parents are not a rename.
        assert_eq!(
            triples(&mfl(&old, &new)),
            vec![
                triple("teams", "removed", "major"),
                triple("users.display_name", "removed", "major"),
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
                    ("tenant_id", &[("type", "int"), ("nullable", "false")]),
                    (
                        "plan",
                        &[
                            ("type", "text"),
                            ("nullable", "false"),
                            ("default", "'free'"),
                        ],
                    ),
                    ("bio", &[("type", "text")]),
                    ("age", &[("type", "int"), ("null", "true")]),
                ],
            ),
            table("teams", &[NAME]),
        ]);
        assert_eq!(
            triples(&mfl(&old, &new)),
            vec![
                triple("teams", "added", "minor"),
                triple("users.age", "added_optional", "minor"),
                triple("users.bio", "added_optional", "minor"),
                triple("users.plan", "added_optional", "minor"),
                triple("users.tenant_id", "added_required", "major"),
            ]
        );
        // A language whose fields are required unless they say otherwise.
        let strict =
            SemverRules::from_raw(Some(&json!({"mfl": {"required_by_default": true}}))).unwrap();
        let changes = findings_with(
            strict.for_language("mfl").unwrap(),
            "mfl",
            (&old, ""),
            (&new, ""),
            Vec::new(),
        );
        let bio = changes.iter().find(|c| c.symbol == "users.bio").unwrap();
        assert_eq!(
            (bio.rule.as_str(), bio.bump.as_str()),
            ("added_required", "major")
        );
        assert_eq!(change_phrase(bio), "added required `users.bio`");
    }

    #[test]
    fn making_a_field_required_is_major() {
        let old = model(&[table(
            "users",
            &[("bio", &[("type", "text"), ("nullable", "true")])],
        )]);
        let required = model(&[table(
            "users",
            &[("bio", &[("type", "text"), ("nullable", "false")])],
        )]);
        let defaulted = model(&[table(
            "users",
            &[(
                "bio",
                &[("type", "text"), ("nullable", "false"), ("default", "''")],
            )],
        )]);
        assert_eq!(
            triples(&mfl(&old, &required)),
            vec![triple("users.bio", "made_required", "major")]
        );
        assert!(mfl(&old, &defaulted).is_empty());
        // The reverse is compatible.
        assert!(mfl(&required, &old).is_empty());
    }

    #[test]
    fn a_renamed_table_is_one_rename() {
        let old = model(&[table("users", &[EMAIL, NAME])]);
        let new = model(&[table("people", &[EMAIL, NAME])]);
        let changes = mfl(&old, &new);
        assert_eq!(
            triples(&changes),
            vec![triple("people", "renamed", "major")]
        );
        assert_eq!(changes[0].old_symbol.as_deref(), Some("users"));
        // A column renamed inside a renamed table is a rename of its own.
        let both = model(&[table(
            "people",
            &[EMAIL, ("full_name", &[("type", "text")])],
        )]);
        assert_eq!(
            triples(&mfl(&old, &both)),
            vec![
                triple("people", "renamed", "major"),
                triple("people.full_name", "renamed", "major"),
            ]
        );
    }

    #[test]
    fn ambiguous_pairs_stay_removed_and_added() {
        let old = model(&[table("users", &[EMAIL, NAME])]);
        let new = model(&[table(
            "users",
            &[
                ("login", &[("type", "text")]),
                ("full_name", &[("type", "text")]),
            ],
        )]);
        assert_eq!(
            triples(&mfl(&old, &new)),
            vec![
                triple("users.display_name", "removed", "major"),
                triple("users.email", "removed", "major"),
                triple("users.full_name", "added_optional", "minor"),
                triple("users.login", "added_optional", "minor"),
            ]
        );
    }

    #[test]
    fn engine_renames_settle_ambiguous_pairs() {
        let old = model(&[table("users", &[EMAIL, NAME])]);
        let new = model(&[table(
            "users",
            &[
                ("login", &[("type", "text")]),
                ("full_name", &[("type", "text")]),
            ],
        )]);
        let rename = SymbolChange {
            name: "users.full_name".into(),
            change: "renamed".into(),
            file: "model/app.mfl".into(),
            node_type: "block".into(),
            old_name: Some("users.display_name".into()),
            refactoring_kind: Some("RENAME".into()),
            visibility: String::new(),
        };
        let changes = findings_with(
            &Ruleset::declarative(),
            "mfl",
            (&old, ""),
            (&new, ""),
            vec![rename],
        );
        // With the engine's rename the remaining pair is unique too, and compared.
        assert_eq!(
            triples(&changes),
            vec![
                triple("users.full_name", "renamed", "major"),
                triple("users.login", "renamed", "major"),
                triple("users.login", "type_widened", "minor"),
            ]
        );
    }

    #[test]
    fn rules_set_to_none_still_record_the_finding() {
        let rules =
            SemverRules::from_raw(Some(&json!({"mfl": {"bumps": {"added_optional": "none"}}})))
                .unwrap();
        let old = model(&[table("users", &[EMAIL])]);
        let new = model(&[table("users", &[EMAIL, NAME])]);
        let changes = findings_with(
            rules.for_language("mfl").unwrap(),
            "mfl",
            (&old, ""),
            (&new, ""),
            Vec::new(),
        );
        assert_eq!(
            triples(&changes),
            vec![triple("users.display_name", "added_optional", "none")]
        );
    }

    #[test]
    fn without_trees_the_engine_symbols_are_used() {
        let symbol = |name: &str, change: &str, old: Option<&str>| SymbolChange {
            name: name.into(),
            change: change.into(),
            file: "main.tf".into(),
            node_type: "block".into(),
            old_name: old.map(str::to_owned),
            refactoring_kind: None,
            visibility: String::new(),
        };
        let mut file = FileSemantics {
            path: "main.tf".into(),
            language: "hcl".into(),
            symbols: vec![
                symbol("aws_instance.app", "renamed", Some("aws_instance.web")),
                symbol("output.ip", "removed", None),
                symbol("aws_s3_bucket.logs", "added", None),
                symbol("var.region", "modified", None),
            ],
            ..FileSemantics::default()
        };
        apply(&Ruleset::declarative(), &mut file, None);
        assert_eq!(
            triples(&file.model_changes),
            vec![
                triple("aws_instance.app", "renamed", "major"),
                triple("aws_s3_bucket.logs", "added", "minor"),
                triple("output.ip", "removed", "major"),
            ]
        );
        assert_eq!(
            file.model_changes[0].old_symbol.as_deref(),
            Some("aws_instance.web")
        );
    }

    // ----- HCL: the bundled parser's shape (labels with block types, positions) -----

    /// A Terraform or Atlas HCL file as the bundled parser reads it: `block` nodes labelled
    /// with the block type and labels, `body` containers, `attribute` nodes with positions.
    fn hcl(source: &str) -> Value {
        // Each `kind "a" "b" {` line opens a block, each `key = value` line is an attribute,
        // `}` closes; enough of the real parser's output for these tests.
        let mut stack: Vec<Value> =
            vec![json!({"node_type": "config_file", "label": "config_file", "children": []})];
        for (line_no, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if let Some(head) = trimmed.strip_suffix('{') {
                let label = head
                    .split_whitespace()
                    .map(|w| w.trim_matches('"'))
                    .collect::<Vec<_>>()
                    .join(" ");
                stack.push(json!({"node_type": "block", "label": label, "children": [
                    {"node_type": "body", "label": "body", "children": []}
                ]}));
            } else if trimmed == "}" {
                let block = stack.pop().unwrap();
                push_child(stack.last_mut().unwrap(), block);
            } else if let Some((key, _)) = trimmed.split_once('=') {
                let start = line.len() - line.trim_start().len();
                let attribute = json!({"node_type": "attribute", "label": key.trim(), "position": {
                    "start_line": line_no, "start_col": start, "end_line": line_no, "end_col": line.trim_end().len(),
                }, "children": [{"node_type": "expression", "label": "expression"}]});
                push_child(stack.last_mut().unwrap(), attribute);
            }
        }
        stack.pop().unwrap()
    }

    fn push_child(parent: &mut Value, child: Value) {
        // Blocks keep their contents in their `body`.
        let target = if parent["node_type"] == "block" {
            &mut parent["children"][0]
        } else {
            parent
        };
        target["children"].as_array_mut().unwrap().push(child);
    }

    fn hcl_findings(old: &str, new: &str) -> Vec<ModelChange> {
        let ruleset = Ruleset::declarative_for("hcl");
        findings_with(
            &ruleset,
            "hcl",
            (&hcl(old), old),
            (&hcl(new), new),
            Vec::new(),
        )
    }

    const TERRAFORM: &str = r#"variable "region" {
  type = string
}

resource "aws_instance" "web" {
  instance_type = "t2.micro"
  lifecycle {
    create_before_destroy = true
  }
}

output "ip" {
  value = aws_instance.web.public_ip
}
"#;

    #[test]
    fn terraform_blocks_are_named_by_address() {
        let tree = hcl(TERRAFORM);
        let found = definitions(&Ruleset::declarative_for("hcl"), "hcl", &tree, TERRAFORM);
        let names: Vec<&str> = found.keys().map(String::as_str).collect();
        // `lifecycle` has no labels: configuration of its resource, not a definition.
        assert_eq!(names, vec!["aws_instance.web", "output.ip", "var.region"]);
        assert_eq!(found["var.region"].attributes["type"], "string");
        assert_eq!(
            found["aws_instance.web"].attributes["instance_type"],
            "\"t2.micro\""
        );
        assert!(!found["aws_instance.web"]
            .attributes
            .contains_key("create_before_destroy"));
    }

    #[test]
    fn terraform_renames_removals_additions_and_type_changes() {
        let new = TERRAFORM
            .replace("\"web\"", "\"app\"")
            .replace("aws_instance.web", "aws_instance.app")
            .replace("type = string", "type = number")
            + "\nresource \"aws_s3_bucket\" \"logs\" {\n  bucket = \"logs\"\n}\n";
        let changes = hcl_findings(TERRAFORM, &new);
        assert_eq!(
            triples(&changes),
            vec![
                triple("aws_instance.app", "renamed", "major"),
                triple("aws_s3_bucket.logs", "added", "minor"),
                triple("var.region", "type_changed", "major"),
            ]
        );
        // Only the instance type changed: no finding.
        assert!(hcl_findings(TERRAFORM, &TERRAFORM.replace("t2.micro", "t3.large")).is_empty());
        // A removed resource next to an added one of another type is not a rename.
        let swapped = TERRAFORM.replace("\"aws_instance\" \"web\"", "\"aws_lb\" \"web\"");
        assert_eq!(
            triples(&hcl_findings(TERRAFORM, &swapped)),
            vec![
                triple("aws_instance.web", "removed", "major"),
                triple("aws_lb.web", "added", "minor"),
            ]
        );
    }

    const ATLAS: &str = r#"table "users" {
  schema = schema.public
  column "email" {
    type = varchar(512)
    null = false
  }
  column "display_name" {
    type = text
  }
}
"#;

    #[test]
    fn hcl_schemas_qualify_nested_definitions() {
        let new = ATLAS
            .replace("varchar(512)", "varchar(255)")
            .replace("display_name", "full_name")
            .replace("  column \"email\" {", "  column \"tenant\" {\n    type = int\n    null = false\n  }\n  column \"email\" {");
        let changes = hcl_findings(ATLAS, &new);
        assert_eq!(
            triples(&changes),
            vec![
                triple("users.email", "type_narrowed", "major"),
                triple("users.full_name", "renamed", "major"),
                triple("users.tenant", "added_required", "major"),
            ]
        );
    }

    // ----- protobuf and GraphQL: types as child nodes -----

    #[test]
    fn protobuf_fields_carry_their_type_as_a_child() {
        let field = |name: &str, kind: &str| {
            json!({"node_type": "field", "label": name, "children": [
                {"node_type": "type", "label": kind},
                {"node_type": "field_number", "label": "1"},
            ]})
        };
        let message = |fields: Vec<Value>| {
            json!({"node_type": "source_file", "label": "source_file", "children": [
                {"node_type": "message", "label": "User", "children": [
                    {"node_type": "message_body", "label": "message_body", "children": fields},
                ]},
            ]})
        };
        let ruleset = Ruleset::declarative_for("proto");
        let old = message(vec![field("email", "string"), field("age", "int64")]);
        let new = message(vec![
            field("email", "bytes"),
            field("age", "int32"),
            field("nickname", "string"),
        ]);
        let changes = findings_with(&ruleset, "proto", (&old, ""), (&new, ""), Vec::new());
        assert_eq!(
            triples(&changes),
            vec![
                triple("User.age", "type_narrowed", "major"),
                triple("User.email", "type_changed", "major"),
                triple("User.nickname", "added_optional", "minor"),
            ]
        );
    }

    #[test]
    fn graphql_fields_carry_their_type_and_default_as_children() {
        let field = |name: &str, kind: &str| {
            json!({"node_type": "field", "label": name, "children": [
                {"node_type": "field_type", "label": kind},
            ]})
        };
        let document = |fields: Vec<Value>| {
            let mut children = vec![json!({"node_type": "definition_kind", "label": "type"})];
            children.extend(fields);
            json!({"node_type": "graphql_document", "label": "graphql", "children": [
                {"node_type": "type_definition", "label": "User", "children": children},
            ]})
        };
        let ruleset = Ruleset::declarative_for("graphql");
        let old = document(vec![field("email", "String!"), field("nickname", "String")]);
        let new = document(vec![field("email", "String"), field("handle", "String")]);
        let changes = findings_with(&ruleset, "graphql", (&old, ""), (&new, ""), Vec::new());
        assert_eq!(
            triples(&changes),
            vec![
                triple("User.email", "type_changed", "major"),
                triple("User.handle", "renamed", "major"),
            ]
        );
    }

    #[test]
    fn deep_trees_are_bounded() {
        let mut node = json!({"node_type": "block", "label": "leaf", "children": []});
        for _ in 0..(MAX_TREE_DEPTH * 2) {
            node = json!({"node_type": "wrapper", "label": "wrapper", "children": [node]});
        }
        let found = definitions(&Ruleset::declarative(), "mfl", &node, "");
        assert!(found.is_empty());
    }

    #[test]
    fn level_order() {
        assert_eq!(max_level("patch", "major"), "major");
        assert_eq!(max_level("minor", "patch"), "minor");
        assert_eq!(max_level("none", "unknown"), "none");
        assert!(level_rank("major") > level_rank("minor"));
    }
}
