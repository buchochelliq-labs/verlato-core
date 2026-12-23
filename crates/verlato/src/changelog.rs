//! Changelog conventions: the section taxonomy (`changelog.sections` / `changelog.hide` in
//! `verlato.json`), the headings an existing changelog already uses, and the strictness mode
//! for histories without Conventional Commits (`conventional_commits`).
//!
//! Unconfigured, every change kind is its own section with the built-in Keep a Changelog title
//! and order, exactly as before.

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::collections::HashMap;

use crate::models::ChangeItem;
use crate::vocab::{changelog_section_title, normalize_change_kind, ordered_change_kinds};

/// One configured changelog section: its id, display title and the change kinds it collects.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionSpec {
    pub id: String,
    pub title: String,
    /// Whether `title` was configured (a configured title wins over an existing changelog's).
    pub title_configured: bool,
    /// Normalized change kinds that land in this section.
    pub kinds: Vec<String>,
}

/// What `draft apply` does with the release-note fragments it used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentConsume {
    Delete,
    Archive,
    Keep,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FragmentConfig {
    pub directory: String,
    pub on_apply: FragmentConsume,
}

impl Default for FragmentConfig {
    fn default() -> Self {
        Self {
            directory: "changelog.d".into(),
            on_apply: FragmentConsume::Delete,
        }
    }
}

/// `conventional_commits`: how changes without a Conventional Commit message are treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConventionalMode {
    /// Classify them from labels, file status and the semantic diff (the default).
    #[default]
    Infer,
    /// File them under "Other".
    Bucket,
    /// Flag them; `draft apply` refuses until each is reviewed or hidden.
    Require,
}

impl ConventionalMode {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_lowercase().as_str() {
            "infer" => Self::Infer,
            "bucket" => Self::Bucket,
            "require" => Self::Require,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChangelogConfig {
    /// Configured sections, in display order (empty: the built-in taxonomy).
    pub sections: Vec<SectionSpec>,
    /// Section ids left out of rendered notes.
    pub hidden: Vec<String>,
    pub fragments: FragmentConfig,
    /// `changelog.bump_reasons`: give each draft item a `bump_reason`, and name the findings
    /// that make an item major in the rendered notes (issue #25). Default on.
    pub bump_reasons: Option<bool>,
}

fn kind_key(value: &str) -> String {
    normalize_change_kind(value)
        .map(str::to_owned)
        .unwrap_or_else(|| value.trim().to_lowercase())
}

impl ChangelogConfig {
    /// Parse the `changelog` object of `verlato.json`.
    pub fn from_raw(raw: Option<&Value>) -> Result<Self> {
        let mut config = Self::default();
        let Some(raw) = raw else {
            return Ok(config);
        };
        let object = raw
            .as_object()
            .context("Invalid changelog config: expected an object")?;
        let mut claimed: HashMap<String, String> = HashMap::new();
        if let Some(sections) = object.get("sections") {
            let sections = sections
                .as_array()
                .context("Invalid changelog.sections: expected a list")?;
            for (index, entry) in sections.iter().enumerate() {
                let (id, title, aliases) = match entry {
                    Value::String(id) => (id.clone(), None, Vec::new()),
                    Value::Object(map) => {
                        let id = map.get("id").and_then(Value::as_str).with_context(|| {
                            format!("Invalid changelog.sections[{index}]: \"id\" is required")
                        })?;
                        let title = match map.get("title") {
                            None | Some(Value::Null) => None,
                            Some(Value::String(t)) if !t.trim().is_empty() => {
                                Some(t.trim().to_owned())
                            }
                            Some(_) => bail!(
                                "Invalid changelog.sections[{index}].title: expected a non-empty string"
                            ),
                        };
                        let aliases = match map.get("aliases") {
                            None | Some(Value::Null) => Vec::new(),
                            Some(Value::Array(list)) => list
                                .iter()
                                .map(|a| {
                                    a.as_str().map(str::to_owned).with_context(|| {
                                        format!(
                                            "Invalid changelog.sections[{index}].aliases: expected strings"
                                        )
                                    })
                                })
                                .collect::<Result<_>>()?,
                            Some(_) => bail!(
                                "Invalid changelog.sections[{index}].aliases: expected a list"
                            ),
                        };
                        (id.to_owned(), title, aliases)
                    }
                    _ => bail!(
                        "Invalid changelog.sections[{index}]: expected a section id or an object"
                    ),
                };
                let id = id.trim().to_lowercase();
                if id.is_empty() {
                    bail!("Invalid changelog.sections[{index}]: \"id\" must not be empty");
                }
                if config.sections.iter().any(|s| s.id == id) {
                    bail!("Invalid changelog.sections: section {id:?} is listed twice");
                }
                let mut kinds = Vec::new();
                for value in std::iter::once(id.as_str()).chain(aliases.iter().map(String::as_str))
                {
                    let kind = kind_key(value);
                    if kind.is_empty() || kinds.contains(&kind) {
                        continue;
                    }
                    if let Some(other) = claimed.get(&kind) {
                        bail!(
                            "Invalid changelog.sections: change kind {kind:?} is in both {other:?} and {id:?}"
                        );
                    }
                    claimed.insert(kind.clone(), id.clone());
                    kinds.push(kind);
                }
                config.sections.push(SectionSpec {
                    title_configured: title.is_some(),
                    title: title.unwrap_or_else(|| changelog_section_title(&id)),
                    id,
                    kinds,
                });
            }
        }
        if let Some(hide) = object.get("hide") {
            let hide = hide
                .as_array()
                .context("Invalid changelog.hide: expected a list of section ids")?;
            for value in hide {
                let id = value
                    .as_str()
                    .context("Invalid changelog.hide: expected a list of section ids")?
                    .trim()
                    .to_lowercase();
                let section = config.section_for(&kind_key(&id));
                let section = if config.sections.iter().any(|s| s.id == id) {
                    id.clone()
                } else {
                    section
                };
                if section == config.section_for("breaking") {
                    bail!(
                        "Invalid changelog.hide: {id:?} holds breaking changes, which are never hidden"
                    );
                }
                if !config.hidden.contains(&section) {
                    config.hidden.push(section);
                }
            }
        }
        if let Some(value) = object.get("bump_reasons") {
            config.bump_reasons = Some(
                value
                    .as_bool()
                    .context("Invalid changelog.bump_reasons: expected true or false")?,
            );
        }
        if let Some(fragments) = object.get("fragments") {
            let fragments = fragments
                .as_object()
                .context("Invalid changelog.fragments: expected an object")?;
            if let Some(dir) = fragments.get("directory") {
                let dir = dir
                    .as_str()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .context("Invalid changelog.fragments.directory: expected a path")?;
                config.fragments.directory = dir.to_owned();
            }
            if let Some(mode) = fragments.get("on_apply") {
                config.fragments.on_apply = match mode.as_str().map(str::trim) {
                    Some("delete") => FragmentConsume::Delete,
                    Some("archive") => FragmentConsume::Archive,
                    Some("keep") => FragmentConsume::Keep,
                    _ => bail!(
                        "Invalid changelog.fragments.on_apply: expected \"delete\", \"archive\" or \"keep\""
                    ),
                };
            }
        }
        Ok(config)
    }

    /// `VERLATO_BUMP_REASONS` > `changelog.bump_reasons` > on.
    pub fn bump_reasons(&self) -> bool {
        match std::env::var("VERLATO_BUMP_REASONS") {
            Ok(v) if !v.trim().is_empty() => matches!(
                v.trim().to_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            ),
            _ => self.bump_reasons.unwrap_or(true),
        }
    }

    /// The section an item of `kind` is listed under.
    pub fn section_for(&self, kind: &str) -> String {
        self.sections
            .iter()
            .find(|s| s.kinds.iter().any(|k| k == kind))
            .map(|s| s.id.clone())
            .unwrap_or_else(|| kind.to_owned())
    }

    fn spec(&self, id: &str) -> Option<&SectionSpec> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn title(&self, id: &str) -> String {
        self.spec(id)
            .map(|s| s.title.clone())
            .unwrap_or_else(|| changelog_section_title(id))
    }

    /// Whether the title for `id` came from the config (it then wins over an existing file's).
    pub fn title_configured(&self, id: &str) -> bool {
        self.spec(id).is_some_and(|s| s.title_configured)
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.iter().any(|h| h == id)
    }

    /// Section ids in display order: breaking changes first unless a configured section holds
    /// them, then the configured sections, then the rest in the built-in order.
    pub fn order<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let ids: Vec<&str> = ids.into_iter().collect();
        if self.sections.is_empty() {
            return ordered_change_kinds(ids);
        }
        let mut out: Vec<String> = Vec::new();
        if ids.contains(&"breaking") && self.spec("breaking").is_none() {
            out.push("breaking".into());
        }
        for spec in &self.sections {
            if ids.contains(&spec.id.as_str()) && !out.contains(&spec.id) {
                out.push(spec.id.clone());
            }
        }
        let rest: Vec<&str> = ids
            .iter()
            .copied()
            .filter(|id| !out.iter().any(|o| o == id))
            .collect();
        out.extend(ordered_change_kinds(rest));
        out
    }
}

/// The change kind a changelog heading names ("Features", "🐛 Bug Fixes", "Breaking Changes").
pub fn heading_kind(text: &str) -> Option<&'static str> {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.is_empty() || words.len() > 4 {
        return None;
    }
    if let Some(kind) = normalize_change_kind(&words.join("-")) {
        return Some(kind);
    }
    words.iter().find_map(|word| {
        normalize_change_kind(word)
            .or_else(|| word.strip_suffix("es").and_then(normalize_change_kind))
            .or_else(|| word.strip_suffix('s').and_then(normalize_change_kind))
    })
}

/// The section heading lines an existing changelog uses, by change kind (the most recent first
/// occurrence wins). Version headings ("### v1.2.0 (2026-01-01)", "## [1.2.0] - …") don't name
/// a kind and are ignored.
pub fn existing_headings(existing: &str) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for line in existing.lines() {
        let trimmed = line.trim_end();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if hashes < 2 || !trimmed[hashes..].starts_with(' ') {
            continue;
        }
        let text = trimmed[hashes..].trim();
        if text.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(kind) = heading_kind(text) {
            found
                .entry(kind.to_owned())
                .or_insert_with(|| trimmed.to_owned());
        }
    }
    found
}

pub const UNCONVENTIONAL_SIGNAL: &str = "unconventional";

/// Whether an item was classified without a Conventional Commit or a PR label.
pub fn is_unconventional(signals: &[String]) -> bool {
    signals.iter().any(|s| s == "diff-fallback") && !signals.iter().any(|s| s.starts_with("label:"))
}

/// Apply `conventional_commits` to a freshly classified item.
pub fn apply_conventional_mode(item: &mut ChangeItem, mode: ConventionalMode) {
    if mode == ConventionalMode::Infer || !is_unconventional(&item.evidence.commit_signals) {
        return;
    }
    item.evidence
        .commit_signals
        .push(UNCONVENTIONAL_SIGNAL.into());
    if mode == ConventionalMode::Bucket
        && !["breaking", "security"].contains(&item.classification.kind.as_str())
    {
        item.classification.kind = "other".into();
        item.classification.semver = crate::classifier::semver_for_kind("other").into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unconfigured_taxonomy_is_the_built_in_one() {
        let config = ChangelogConfig::default();
        assert_eq!(config.section_for("added"), "added");
        assert_eq!(config.title("fixed"), "Fixed");
        assert_eq!(
            config.order(["fixed", "zeta", "breaking", "added"]),
            ["breaking", "added", "fixed", "zeta"]
        );
    }

    #[test]
    fn configured_sections_titles_aliases_and_order() {
        let raw = json!({
            "sections": [
                {"id": "features", "title": "✨ Features", "aliases": ["added", "feat"]},
                {"id": "fixed", "title": "🐛 Bug Fixes"},
                "documentation"
            ],
            "hide": ["tests", "internal"]
        });
        let config = ChangelogConfig::from_raw(Some(&raw)).unwrap();
        assert_eq!(config.section_for("added"), "features");
        assert_eq!(config.section_for("fixed"), "fixed");
        assert_eq!(config.section_for("changed"), "changed");
        assert_eq!(config.title("features"), "✨ Features");
        assert_eq!(config.title("documentation"), "Documentation");
        assert!(!config.title_configured("documentation"));
        assert!(config.is_hidden("tests") && config.is_hidden("internal"));
        assert_eq!(
            config.order(["changed", "documentation", "fixed", "features", "breaking"]),
            ["breaking", "features", "fixed", "documentation", "changed"]
        );
    }

    #[test]
    fn invalid_configs_are_explained() {
        let error = |raw: Value| {
            ChangelogConfig::from_raw(Some(&raw))
                .unwrap_err()
                .to_string()
        };
        assert!(error(json!({"hide": ["breaking"]})).contains("never hidden"));
        assert!(error(
            json!({"sections": [{"id": "majors", "aliases": ["breaking"]}], "hide": ["majors"]})
        )
        .contains("never hidden"));
        assert!(
            error(json!({"sections": ["added", {"id": "x", "aliases": ["feat"]}]}))
                .contains("both")
        );
        assert!(error(json!({"sections": [{"title": "X"}]})).contains("\"id\" is required"));
        assert!(error(json!({"fragments": {"on_apply": "burn"}})).contains("on_apply"));
    }

    #[test]
    fn headings_name_kinds() {
        for (text, kind) in [
            ("Features", "added"),
            ("🐛 Bug Fixes", "fixed"),
            ("⚠️ Breaking Changes", "breaking"),
            ("Changes", "changed"),
            ("Docs", "documentation"),
            ("Performance Improvements", "performance"),
        ] {
            assert_eq!(heading_kind(text), Some(kind), "{text}");
        }
        assert_eq!(heading_kind("Changelog"), None);
        assert_eq!(heading_kind("Unreleased"), None);
        let existing = "# Changelog\n\n## [1.2.0] - 2026-01-01\n\n### ✨ Features\n- A\n\n#### Bug Fixes\n- B\n\n### Features\n- C\n";
        let headings = existing_headings(existing);
        assert_eq!(headings["added"], "### ✨ Features");
        assert_eq!(headings["fixed"], "#### Bug Fixes");
        assert_eq!(headings.len(), 2);
    }

    #[test]
    fn conventional_modes() {
        assert_eq!(
            ConventionalMode::parse(" Bucket "),
            Some(ConventionalMode::Bucket)
        );
        assert_eq!(ConventionalMode::parse("strict"), None);
        assert!(is_unconventional(&["diff-fallback".into()]));
        assert!(!is_unconventional(&[
            "diff-fallback".into(),
            "label:fixed".into()
        ]));
        assert!(!is_unconventional(&["conventional:feat".into()]));
    }
}
