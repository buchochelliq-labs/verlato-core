//! Why an item bumps the version as much as it does (`bump_reason`, issue #25): the change
//! kind and what decided it (a Conventional Commit type, a label, the semantic review, the
//! semver rules), and the findings behind it: the semver-rule findings that set the level
//! (issue #24), and the removed, renamed and re-signatured public symbols that can break
//! callers.
//!
//! The reason is derived from the item as it stands, so it follows a reviewer's edits.

use crate::models::ChangeItem;
use crate::semantic::SemanticEvidence;
use crate::vocab::normalize_change_kind;

const MAX_FINDINGS: usize = 3;

/// The item's semantic evidence, when the IntentumDiff engine reviewed it.
pub fn semantic_of(item: &ChangeItem) -> Option<SemanticEvidence> {
    let value = item.evidence.diff_summary.get("semantic")?;
    serde_json::from_value(value.clone()).ok()
}

fn level(semver: &str) -> &'static str {
    match semver {
        "major" => "Major bump",
        "minor" => "Minor bump",
        "patch" => "Patch bump",
        _ => "No version bump",
    }
}

fn kind_phrase(kind: &str) -> &'static str {
    match kind {
        "breaking" => "a breaking change",
        "added" => "a new feature",
        "changed" => "a behaviour change",
        "deprecated" => "a deprecation",
        "removed" => "a removal",
        "fixed" => "a fix",
        "security" => "a security fix",
        "documentation" => "documentation only",
        "performance" => "a performance improvement",
        "refactoring" => "refactoring",
        "tests" => "tests only",
        "build" => "build changes only",
        "internal" => "internal changes only",
        _ => "other changes",
    }
}

/// What decided the kind, from the item's commit signals.
fn decided_by(signals: &[String], kind: &str) -> Option<String> {
    let find = |prefix: &str| {
        signals
            .iter()
            .find_map(|s| s.strip_prefix(prefix).map(str::to_owned))
    };
    let rules = signals.iter().any(|s| s.starts_with("semantic:rule:"));
    if kind == "breaking" {
        if signals.iter().any(|s| s == "label:breaking") {
            return Some("labelled `breaking`".into());
        }
        if signals.iter().any(|s| s == "inferred-breaking") {
            return Some("inferred from the commit".into());
        }
        if let Some(by) = find("conventional:").map(|_| "marked by its commit or PR".into()) {
            return Some(by);
        }
        return Some(if rules {
            "semver rules".into()
        } else {
            "marked by its commit, PR or a reviewer".into()
        });
    }
    if signals.iter().any(|s| s == "release-mechanics") {
        return Some("release mechanics".into());
    }
    if let Some(kind) = find("conventional:") {
        return Some(format!("`{kind}` commit"));
    }
    if let Some(kind) = find("inferred-conventional:") {
        return Some(format!("inferred `{kind}` commit"));
    }
    if let Some(label) = find("label:") {
        return Some(format!("labelled `{label}`"));
    }
    if rules {
        return Some("semver rules".into());
    }
    if signals.iter().any(|s| s == "semantic-classified") {
        return Some("IntentumDiff review".into());
    }
    if signals
        .iter()
        .any(|s| s.starts_with("provider-classification:"))
    {
        return Some("model classification".into());
    }
    None
}

fn bare(entry: &str) -> &str {
    entry.split(" in ").next().unwrap_or(entry).trim()
}

/// "`a` renamed to `b`", "`c` removed", "signature of `d` changed", for the API-break
/// candidates.
fn break_findings(semantic: &SemanticEvidence) -> Vec<String> {
    semantic
        .api_break_candidates()
        .iter()
        .map(|entry| {
            let name = bare(entry);
            if semantic.renamed_symbols.contains(entry) {
                match name.split_once(" -> ") {
                    Some((old, new)) => format!("`{}` renamed to `{}`", old.trim(), new.trim()),
                    None => format!("`{name}` renamed"),
                }
            } else if semantic.signature_changes.contains(entry) {
                format!("signature of `{name}` changed")
            } else {
                format!("`{name}` removed")
            }
        })
        .collect()
}

/// "`users.email` type narrowed", for the semver-rule findings that set `semver`.
fn rule_findings(semantic: &SemanticEvidence, semver: &str) -> Vec<String> {
    let mut deciding = semantic.deciding_model_changes(semver);
    deciding.sort_by_key(|c| crate::rules::note_order(c));
    deciding
        .into_iter()
        .map(crate::rules::reason_phrase)
        .collect()
}

fn enumerate(list: &[String]) -> String {
    let shown = &list[..list.len().min(MAX_FINDINGS)];
    let more = list.len() - shown.len();
    let mut text = shown.join("; ");
    if more > 0 {
        text.push_str(&format!("; {more} more"));
    }
    text
}

/// The item's bump reason, e.g. "Major bump: a breaking change (marked by its commit or PR);
/// `users.display_name` renamed to `users.full_name`." or "Patch bump: a behaviour change;
/// review: `aws_instance.web` renamed to `aws_instance.app` may break callers."
pub fn bump_reason(item: &ChangeItem) -> String {
    let kind = normalize_change_kind(&item.classification.kind)
        .unwrap_or(item.classification.kind.as_str())
        .to_owned();
    let semver = item.classification.semver.as_str();
    let mut reason = format!("{}: {}", level(semver), kind_phrase(&kind));
    if let Some(by) = decided_by(&item.evidence.commit_signals, &kind) {
        reason.push_str(&format!(" ({by})"));
    }
    let semantic = semantic_of(item);
    let rules = semantic
        .as_ref()
        .map(|s| rule_findings(s, semver))
        .unwrap_or_default();
    let findings = semantic.as_ref().map(break_findings).unwrap_or_default();
    if semver == "major" {
        let all: Vec<String> = rules.into_iter().chain(findings).collect();
        if !all.is_empty() {
            reason.push_str(&format!("; {}", enumerate(&all)));
        }
    } else if !rules.is_empty() {
        reason.push_str(&format!("; {}", enumerate(&rules)));
        if !findings.is_empty() {
            reason.push_str(&format!(
                "; review: {} may break callers",
                enumerate(&findings)
            ));
        }
    } else if !findings.is_empty() {
        reason.push_str(&format!(
            "; review: {} may break callers",
            enumerate(&findings)
        ));
    } else if semver == "minor" {
        let added: Vec<String> = semantic
            .as_ref()
            .map(|s| {
                s.added_symbols
                    .iter()
                    .map(|e| format!("`{}` added", bare(e)))
                    .collect()
            })
            .unwrap_or_default();
        if !added.is_empty() {
            reason.push_str(&format!("; {}", enumerate(&added)));
        }
    }
    reason.push('.');
    reason
}

/// The sentence the rendered notes add to a major item whose `summary` does not name every
/// finding that makes it major (a model-written or edited summary, or one that left them out).
pub fn major_findings_sentence(item: &ChangeItem, summary: &str) -> Option<String> {
    if item.classification.semver != "major" {
        return None;
    }
    let semantic = semantic_of(item)?;
    // Semver-rule findings decided the level: the note says which (issue #25).
    let rules = rule_findings(&semantic, "major");
    let named = semantic.api_break_candidates().iter().all(|entry| {
        bare(entry)
            .split(" -> ")
            .all(|name| summary.contains(&format!("`{}`", name.trim())))
    });
    let findings = break_findings(&semantic);
    if !rules.is_empty() {
        let all: Vec<String> = rules
            .into_iter()
            .chain(findings.into_iter().filter(|_| !named))
            .collect();
        return Some(format!("Major bump: {}.", enumerate(&all)));
    }
    (!findings.is_empty() && !named).then(|| format!("Major bump: {}.", enumerate(&findings)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Classification, Content, Evidence, SourceRef};
    use serde_json::{json, Map, Value};

    fn item(kind: &str, semver: &str, signals: &[&str], semantic: Option<Value>) -> ChangeItem {
        let mut diff_summary = Map::new();
        if let Some(semantic) = semantic {
            diff_summary.insert("semantic".into(), semantic);
        }
        ChangeItem {
            id: "ci_test".into(),
            source: SourceRef {
                pr_number: None,
                commit_shas: vec!["abc".into()],
                base_ref: "v0.1.0".into(),
                head_ref: "HEAD".into(),
            },
            classification: Classification {
                kind: kind.into(),
                area: "general".into(),
                audience: "external".into(),
                semver: semver.into(),
            },
            content: Content {
                title: "wip".into(),
                summary: String::new(),
            },
            evidence: Evidence {
                commit_signals: signals.iter().map(|s| (*s).to_owned()).collect(),
                diff_summary,
                ..Evidence::default()
            },
            confidence: 0.7,
            published: false,
            published_in: None,
            checksum: String::new(),
            checksum_version: String::new(),
            lineage_releases: Vec::new(),
            status: "needs-review".into(),
            reviewed_by: None,
            reviewed_at: None,
            edited_summary: None,
            summary_provenance: None,
            hidden: false,
        }
    }

    fn semantic(renamed: &[&str], removed: &[&str], added: &[&str]) -> Value {
        json!({
            "engine": "intentumdiff", "engine_version": "test", "verdict": "behavioral",
            "complete": true, "files_reviewed": 1, "files_unreviewed": 0, "group_counts": {},
            "languages": ["mfl"], "style_only_files": [], "refactor_only_files": [],
            "meaningful_files": [], "added_symbols": added, "removed_symbols": removed,
            "renamed_symbols": renamed, "signature_changes": [], "refactorings": [],
            "cross_file": [], "guardrails": [], "unreviewed": [], "errors": [], "notes": [],
            "summary": ""
        })
    }

    #[test]
    fn major_names_its_breaking_findings() {
        let item = item(
            "breaking",
            "major",
            &["conventional:feat", "semantic:behavioral"],
            Some(semantic(
                &["users.display_name -> users.full_name in kernel.mfl"],
                &["users.legacy in kernel.mfl"],
                &["users.nickname in kernel.mfl"],
            )),
        );
        assert_eq!(
            bump_reason(&item),
            "Major bump: a breaking change (marked by its commit or PR); `users.legacy` removed; \
             `users.display_name` renamed to `users.full_name`."
        );
        assert_eq!(
            major_findings_sentence(&item, "Reworked the user model.").as_deref(),
            Some("Major bump: `users.legacy` removed; `users.display_name` renamed to `users.full_name`.")
        );
        // A summary that already names every finding needs no second sentence.
        assert_eq!(
            major_findings_sentence(
                &item,
                "Renamed `users.display_name` to `users.full_name` and removed `users.legacy` \
                 (breaking change)."
            ),
            None
        );
    }

    #[test]
    fn lower_levels_flag_possible_breaks_for_review() {
        let renamed = item(
            "changed",
            "patch",
            &["semantic:behavioral", "diff-fallback"],
            Some(semantic(
                &["aws_instance.web -> aws_instance.app in main.tf"],
                &[],
                &[],
            )),
        );
        assert_eq!(
            bump_reason(&renamed),
            "Patch bump: a behaviour change; review: `aws_instance.web` renamed to \
             `aws_instance.app` may break callers."
        );
        assert_eq!(major_findings_sentence(&renamed, ""), None);
    }

    #[test]
    fn reasons_name_what_decided_them() {
        assert_eq!(
            bump_reason(&item(
                "added",
                "minor",
                &["semantic:additive", "semantic-classified"],
                Some(semantic(&[], &[], &["a in x.py", "b in x.py", "c in x.py", "d in x.py"])),
            )),
            "Minor bump: a new feature (IntentumDiff review); `a` added; `b` added; `c` added; 1 more."
        );
        assert_eq!(
            bump_reason(&item("fixed", "patch", &["conventional:fix"], None)),
            "Patch bump: a fix (`fix` commit)."
        );
        assert_eq!(
            bump_reason(&item(
                "documentation",
                "none",
                &["label:documentation"],
                None
            )),
            "No version bump: documentation only (labelled `documentation`)."
        );
        assert_eq!(
            bump_reason(&item("breaking", "major", &["label:breaking"], None)),
            "Major bump: a breaking change (labelled `breaking`)."
        );
        assert_eq!(
            bump_reason(&item("internal", "none", &["release-mechanics"], None)),
            "No version bump: internal changes only (release mechanics)."
        );
    }

    /// The issue #24/#25 history: findings of the semver rules decide the level and are named.
    fn ruled(model_changes: Value, rule_bump: &str) -> Value {
        let mut semantic = semantic(
            &["users.display_name -> users.full_name in model/app.mfl"],
            &[],
            &["users.nickname in model/app.mfl"],
        );
        semantic["model_changes"] = model_changes;
        semantic["rule_bump"] = json!(rule_bump);
        semantic
    }

    fn issue_24_findings() -> Value {
        json!([
            {"symbol": "users.full_name", "old_symbol": "users.display_name", "change": "renamed",
             "file": "model/app.mfl", "rule": "renamed", "bump": "major"},
            {"symbol": "users.email", "change": "type_changed", "before": "varchar(512)",
             "after": "varchar(255)", "file": "model/app.mfl", "rule": "type_narrowed", "bump": "major"},
            {"symbol": "users.nickname", "change": "added", "file": "model/app.mfl",
             "rule": "added_optional", "bump": "minor"},
        ])
    }

    #[test]
    fn semver_rules_explain_their_level() {
        let item = item(
            "breaking",
            "major",
            &[
                "semantic:behavioral",
                "semantic:rule:renamed",
                "semantic:rule:type_narrowed",
            ],
            Some(ruled(issue_24_findings(), "major")),
        );
        // The rename is decided by the rules: no "possible break" for it.
        assert_eq!(
            bump_reason(&item),
            "Major bump: a breaking change (semver rules); `users.display_name` renamed to \
             `users.full_name`; `users.email` type narrowed."
        );
        // The notes always give the reason of a rule-decided major bump.
        let summary = "Renamed `users.display_name` to `users.full_name`; changed the type of \
                       `users.email` from `varchar(512)` to `varchar(255)`; added `users.nickname`.";
        assert_eq!(
            major_findings_sentence(&item, summary).as_deref(),
            Some("Major bump: `users.display_name` renamed to `users.full_name`; `users.email` type narrowed.")
        );
        // A conventional `!` still says what marked it; the findings follow.
        let marked = super::tests::item(
            "breaking",
            "major",
            &["conventional:feat", "semantic:rule:renamed"],
            Some(ruled(issue_24_findings(), "major")),
        );
        assert!(bump_reason(&marked).starts_with(
            "Major bump: a breaking change (marked by its commit or PR); `users.display_name` renamed"
        ));
    }

    #[test]
    fn minor_rule_findings_are_named() {
        let findings = json!([
            {"symbol": "users.nickname", "change": "added", "file": "model/app.mfl",
             "rule": "added_optional", "bump": "minor"},
            {"symbol": "users.bio", "change": "type_changed", "before": "varchar(80)",
             "after": "text", "file": "model/app.mfl", "rule": "type_widened", "bump": "minor"},
        ]);
        let mut semantic = semantic(&[], &[], &[]);
        semantic["model_changes"] = findings;
        semantic["rule_bump"] = json!("minor");
        let item = item(
            "changed",
            "minor",
            &[
                "semantic:behavioral",
                "semantic:rule:added_optional",
                "semantic:rule:type_widened",
            ],
            Some(semantic),
        );
        assert_eq!(
            bump_reason(&item),
            "Minor bump: a behaviour change (semver rules); `users.bio` type widened; optional \
             `users.nickname` added."
        );
        assert_eq!(major_findings_sentence(&item, ""), None);
    }
}
