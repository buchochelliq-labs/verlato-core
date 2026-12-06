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

use crate::semantic::{FileSemantics, ModelChange, SymbolChange};

/// Release levels, lowest first.
pub const LEVELS: &[&str] = &["none", "patch", "minor", "major"];

/// Rules a ruleset can set a level for, with the `declarative` preset's levels.
pub const DECLARATIVE_BUMPS: &[(&str, &str)] = &[("renamed", "major")];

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
}

impl Ruleset {
    pub fn declarative() -> Self {
        Self {
            bumps: DECLARATIVE_BUMPS
                .iter()
                .map(|(rule, level)| ((*rule).to_owned(), (*level).to_owned()))
                .collect(),
        }
    }

    fn empty() -> Self {
        Self {
            bumps: DECLARATIVE_BUMPS
                .iter()
                .map(|(rule, _)| ((*rule).to_owned(), "none".to_owned()))
                .collect(),
        }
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
        for key in object.keys() {
            if !["extends", "bumps"].contains(&key.as_str()) {
                bail!("semver_rules.{language}: unknown key {key:?}");
            }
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

/// Apply a ruleset to a file digest: pair renames the engine reports as a deletion and an
/// addition, then record the ruleset's findings in `file.model_changes`.
pub fn apply(ruleset: &Ruleset, file: &mut FileSemantics) {
    pair_renames(file);
    file.model_changes = file
        .symbols
        .iter()
        .filter(|s| s.change == "renamed")
        .map(|s| finding(ruleset, s, "renamed"))
        .collect();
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
        apply(&Ruleset::declarative(), &mut file);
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
        apply(&Ruleset::declarative(), &mut file);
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
        apply(&Ruleset::declarative(), &mut file);
        assert_eq!(file.symbols.len(), 3);
        assert!(file.model_changes.is_empty());
    }

    #[test]
    fn level_order() {
        assert_eq!(max_level("minor", "major"), "major");
        assert_eq!(max_level("patch", "none"), "patch");
        assert!(level_rank("major") > level_rank("minor"));
    }
}
