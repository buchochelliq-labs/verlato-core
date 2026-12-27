//! Classification of a change group into a `ChangeItem` (ports `verlato/core/classifier.py`).
//! Model assists (summary rewrite, diff-fallback classification) live in `crate::assist`.

use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

use crate::assist::{self, ModelAssist};
use crate::evidence::{self, DiffEvidence};
use crate::models::{
    changed_files_for_group, default_review_status, ChangeGroup, ChangeItem, Classification,
    Commit, Content, Evidence, SourceRef,
};
use crate::semantic::SemanticEvidence;
use crate::vocab::{
    build_checksum, normalize_change_kind, parse_conventional_commit, subject, ConventionalCommit,
    CHECKSUM_VERSION,
};

fn label_area(label: &str) -> Option<&'static str> {
    Some(match label {
        "frontend" | "ui" => "frontend",
        "backend" | "server" => "backend",
        "api" => "api",
        "docs" | "documentation" => "docs",
        "infra" | "ops" => "infra",
        "test" | "testing" => "tests",
        _ => return None,
    })
}

const INTERNAL_LABELS: &[&str] = &[
    "internal",
    "chore",
    "maintenance",
    "docs",
    "documentation",
    "test",
    "testing",
    "build",
    "ci",
];

fn breaking_change_text() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bbreaking[- ]change\b").unwrap())
}

pub fn semver_for_kind(kind: &str) -> &'static str {
    match kind {
        "breaking" => "major",
        "added" | "deprecated" => "minor",
        "documentation" | "tests" | "build" | "internal" | "other" => "none",
        _ => "patch",
    }
}

struct Decision {
    kind: String,
    audience: String,
    semver: String,
    confidence: f64,
}

/// Removed/renamed/re-signatured public symbols or protected-config edits always deserve a
/// human look before publishing, whatever the commit message or a model claims.
fn cap_for_semantic_review(
    semantic: Option<&SemanticEvidence>,
    kind: &str,
    confidence: f64,
) -> f64 {
    match semantic {
        Some(semantic)
            if (!semantic.api_break_candidates().is_empty() || !semantic.guardrails.is_empty())
                && kind != "breaking" =>
        {
            confidence.min(0.79)
        }
        _ => confidence,
    }
}

pub fn classify(
    group: &ChangeGroup,
    base_ref: &str,
    head_ref: &str,
    model: Option<&ModelAssist>,
    style: crate::prose::SummaryStyle,
) -> ChangeItem {
    let pr = group.pr.as_ref();
    let labels: Vec<String> = pr
        .map(|p| p.labels.iter().map(|l| l.to_lowercase()).collect())
        .unwrap_or_default();
    let changed_files = changed_files_for_group(group);
    let diff = evidence::build(&changed_files, Some(&group.commits));
    let semantic = diff.semantic.as_ref();

    let mut d = Decision {
        kind: "changed".into(),
        audience: "external".into(),
        semver: "patch".into(),
        confidence: 0.55,
    };
    let mut area = classify_area(&labels, &diff);
    let mut commit_signals: Vec<String> = Vec::new();
    let label_kind = labels
        .iter()
        .find_map(|l| normalize_change_kind(l))
        .map(str::to_owned);

    // Effective conventional commits: authored, completed or replaced by inferred intents.
    let mut parsed: Vec<ConventionalCommit> = Vec::new();
    let mut best_authored: Option<ConventionalCommit> = None;
    let mut inferred_used = false;
    for commit in &group.commits {
        let (effective, used_inferred) = crate::intents::effective_conventional_commit(commit);
        if let Some(effective) = effective {
            parsed.push(effective);
            if best_authored.is_none() {
                best_authored = parse_conventional_commit(&commit.message);
            }
            inferred_used = inferred_used || used_inferred;
        }
    }
    if let Some(best) = parsed.first() {
        if let Some(authored) = &best_authored {
            commit_signals.push(format!("conventional:{}", authored.kind));
        }
        if inferred_used {
            let scope = best
                .scope
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|s| format!("({s})"))
                .unwrap_or_default();
            commit_signals.push(format!("inferred-conventional:{}{scope}", best.kind));
            if best.breaking && !best_authored.as_ref().is_some_and(|a| a.breaking) {
                commit_signals.push("inferred-breaking".into());
            }
        } else if best_authored.is_none() {
            commit_signals.push(format!("conventional:{}", best.kind));
        }
        apply_conventional_type(best, &mut d);
        d.confidence = 0.85;
    } else if let Some(kind) = &label_kind {
        d.kind = kind.clone();
        d.semver = semver_for_kind(kind).into();
        if ["documentation", "tests", "build", "internal"].contains(&kind.as_str()) {
            d.audience = "internal".into();
        }
        d.confidence = d.confidence.max(0.78);
        commit_signals.push(format!("label:{kind}"));
    } else if let Some((kind, signal)) = pr_intent(pr) {
        // What the PR says it is (its branch, title or description), when no Conventional
        // Commit or label does. The semantic diff knows what kind of code changed; whether
        // that change is a fix is intent.
        d.kind = kind.into();
        d.semver = semver_for_kind(kind).into();
        if ["documentation", "tests", "build", "internal"].contains(&kind) {
            d.audience = "internal".into();
        }
        d.confidence = d.confidence.max(if signal.starts_with("branch:") {
            0.8
        } else {
            0.75
        });
        commit_signals.push(signal);
    } else if let Some(kind) = kind_from_statuses(&diff) {
        d.kind = kind.into();
        d.semver = semver_for_kind(kind).into();
    }

    let mut semantic_decided = false;
    let intent_kind = label_kind
        .clone()
        .or_else(|| pr_intent(pr).map(|(kind, _)| kind.to_owned()));
    if let Some(semantic) = semantic {
        semantic_decided = apply_semantic_evidence(
            semantic,
            &mut d,
            &mut commit_signals,
            parsed.first().map(|p| p.kind.as_str()),
            intent_kind.as_deref(),
        );
        if apply_semver_rules(semantic, &mut d, &mut commit_signals, true) {
            semantic_decided = true;
        }
    }

    // A version bump, derived activation events or regrouped menus, with changelogs and tests:
    // release mechanics, whatever the semantic diff counts as meaningful in the JSON.
    if parsed.is_empty() && label_kind.is_none() && release_mechanics(group, &changed_files) {
        d.kind = "internal".into();
        d.audience = "internal".into();
        d.semver = "none".into();
        d.confidence = d.confidence.max(0.85);
        commit_signals.push("release-mechanics".into());
        semantic_decided = true;
    }

    let general_files = diff
        .files_by_area
        .get("general")
        .cloned()
        .unwrap_or_default();
    if d.kind == "breaking" || has_breaking_signal(group, &labels) {
        d.kind = "breaking".into();
        d.semver = "major".into();
        d.confidence = d.confidence.max(0.86);
    }
    let has_security = d.kind == "security"
        || labels.iter().any(|l| l.contains("security"))
        || general_files
            .iter()
            .any(|p| p.to_lowercase().contains("security"));
    if has_security && d.kind != "breaking" {
        d.kind = "security".into();
        d.semver = "patch".into();
        d.confidence = d.confidence.max(0.8);
    }

    if diff.docs_only && !["breaking", "security"].contains(&d.kind.as_str()) {
        d.kind = "documentation".into();
        d.audience = "internal".into();
        d.semver = "none".into();
        area = "docs".into();
    } else if diff.tests_only && !["breaking", "security"].contains(&d.kind.as_str()) {
        d.kind = "tests".into();
        d.audience = "internal".into();
        d.semver = "none".into();
        area = "tests".into();
    }

    if labels.iter().any(|l| INTERNAL_LABELS.contains(&l.as_str())) {
        d.audience = "internal".into();
        d.confidence = d.confidence.max(0.78);
        if !commit_signals.iter().any(|s| s.starts_with("label:")) {
            commit_signals.push("label:internal".into());
        }
    }

    if parsed.is_empty() {
        d.confidence = d.confidence.max(0.62);
        commit_signals.push("diff-fallback".into());
    }
    d.confidence = cap_for_semantic_review(semantic, &d.kind, d.confidence);

    let title = pr
        .map(|p| p.title.clone())
        .unwrap_or_else(|| subject(&group.commits[0].message).to_owned())
        .trim()
        .to_owned();
    // The model assist always sees the evidence summary; the prose style replaces it below when
    // no model summary was accepted.
    let mut summary = diff.summary.clone();
    if let Some(model) = model {
        let mut decision = assist::Decision {
            kind: d.kind.clone(),
            area: area.clone(),
            audience: d.audience.clone(),
            semver: d.semver.clone(),
            summary: summary.clone(),
            confidence: d.confidence,
        };
        // What the PR says it is (`pr_intent`) is as deterministic as a label: a model may
        // improve the summary, not move the item to another section.
        let pr_intent_decided =
            parsed.is_empty() && label_kind.is_none() && pr_intent(pr).is_some();
        let allow_classification_override = !model.summary_only
            && parsed.is_empty()
            && !semantic_decided
            && !pr_intent_decided
            && !has_security
            && !(diff.docs_only || diff.tests_only);
        model.apply(
            group,
            &labels,
            &diff,
            &changed_files,
            &title,
            &mut decision,
            &mut commit_signals,
            allow_classification_override,
        );
        d.kind = decision.kind;
        area = decision.area;
        d.audience = decision.audience;
        d.semver = decision.semver;
        summary = decision.summary;
        // A confident model summary or classification must not lift the review cap.
        d.confidence = cap_for_semantic_review(semantic, &d.kind, decision.confidence);
    }
    // Neither a model nor a later deterministic step (security, docs-only) lowers the release
    // level the semver rules set.
    if let Some(semantic) = semantic {
        apply_semver_rules(semantic, &mut d, &mut commit_signals, false);
    }
    if style == crate::prose::SummaryStyle::Prose && summary == diff.summary {
        // No model summary was accepted: write the release-note sentence.
        let files: Vec<(String, String)> = diff
            .file_statuses
            .iter()
            .map(|(path, status)| (path.clone(), status.clone()))
            .collect();
        summary = crate::prose::release_note(&crate::prose::ProseInput {
            title: &title,
            pr_number: pr.map(|p| p.number),
            kind: &d.kind,
            semantic,
            files: &files,
            body: pr.map(|p| p.body.as_str()).unwrap_or(""),
        });
    }
    let source = SourceRef {
        pr_number: pr.map(|p| p.number),
        commit_shas: group.commits.iter().map(|c| c.sha.clone()).collect(),
        base_ref: base_ref.into(),
        head_ref: head_ref.into(),
    };
    let evidence = Evidence {
        labels: pr.map(|p| p.labels.clone()).unwrap_or_default(),
        files: changed_files.iter().map(|f| f.path.clone()).collect(),
        commit_signals,
        derived_conventional_commits: derived_conventional_commit_payloads(&group.commits),
        diff_summary: diff_summary(&diff, group),
    };
    // A PR found by local git keys its checksum on what local git knows: the commit subject it
    // was found from, and the area of its files. Its title and labels may come from the GitHub
    // API, and whether that was reachable must not change the item's id and review state.
    let local_subject = pr.map(|p| p.subject.trim()).filter(|s| !s.is_empty());
    let label_area = classify_area(&labels, &diff);
    let file_area = classify_area(&[], &diff);
    let checksum_area = if local_subject.is_some() && label_area != file_area && area == label_area
    {
        file_area
    } else {
        area.clone()
    };
    let checksum = build_checksum(
        source.pr_number,
        &source.commit_shas,
        local_subject.unwrap_or(&title),
        &checksum_area,
    );
    ChangeItem {
        id: format!("ci_{}", &checksum[..12]),
        source,
        classification: Classification {
            kind: d.kind,
            area,
            audience: d.audience,
            semver: d.semver,
        },
        content: Content { title, summary },
        evidence,
        confidence: d.confidence,
        published: false,
        published_in: None,
        checksum,
        checksum_version: CHECKSUM_VERSION.into(),
        lineage_releases: Vec::new(),
        status: default_review_status(d.confidence).into(),
        reviewed_by: None,
        reviewed_at: None,
        edited_summary: None,
        summary_provenance: None,
        hidden: false,
    }
}

fn apply_conventional_type(best: &ConventionalCommit, d: &mut Decision) {
    let set = |d: &mut Decision, kind: &str, audience: Option<&str>, semver: Option<&str>| {
        d.kind = kind.into();
        if let Some(a) = audience {
            d.audience = a.into();
        }
        if let Some(s) = semver {
            d.semver = s.into();
        }
    };
    if best.breaking {
        set(d, "breaking", None, Some("major"));
        return;
    }
    match best.kind.as_str() {
        "feat" => set(d, "added", None, Some("minor")),
        "fix" => set(d, "fixed", None, Some("patch")),
        "docs" => set(d, "documentation", Some("internal"), Some("none")),
        "test" => set(d, "tests", Some("internal"), Some("none")),
        "build" | "ci" => set(d, "build", Some("internal"), Some("none")),
        "perf" => set(d, "performance", None, Some("patch")),
        "refactor" => set(d, "refactoring", None, Some("patch")),
        "deprecate" | "deprecated" => set(d, "deprecated", None, Some("minor")),
        "remove" | "removed" | "delete" => set(d, "removed", None, Some("patch")),
        "security" | "sec" => set(d, "security", None, Some("patch")),
        "chore" | "style" => set(d, "internal", Some("internal"), None),
        _ => {}
    }
}

/// Fold IntentumDiff's verdict into the deterministic classification (see the Python
/// `Classifier._apply_semantic_evidence`). Authored conventional commits and labels keep
/// precedence; the verdict decides kind only on the diff-fallback path.
fn apply_semantic_evidence(
    semantic: &SemanticEvidence,
    d: &mut Decision,
    signals: &mut Vec<String>,
    authored_type: Option<&str>,
    label_kind: Option<&str>,
) -> bool {
    signals.push(format!("semantic:{}", semantic.verdict));
    if !semantic.complete {
        signals.push("semantic:partial".into());
    }
    let mut decided = false;
    if authored_type.is_none() && label_kind.is_none() {
        match semantic.verdict.as_str() {
            "style-only" if semantic.complete => {
                d.kind = "internal".into();
                d.audience = "internal".into();
                d.semver = "none".into();
                d.confidence = d.confidence.max(0.88);
                decided = true;
            }
            "refactor-only" if semantic.complete => {
                d.kind = "refactoring".into();
                d.semver = "patch".into();
                d.confidence = d.confidence.max(0.82);
                decided = true;
            }
            "additive" if !semantic.added_symbols.is_empty() => {
                d.kind = "added".into();
                d.semver = "minor".into();
                d.confidence = d.confidence.max(0.74);
                decided = true;
            }
            "behavioral" | "additive" => d.confidence = d.confidence.max(0.7),
            _ => {}
        }
    } else if matches!(authored_type, Some("feat" | "fix" | "perf"))
        && semantic.verdict == "style-only"
        && semantic.complete
    {
        signals.push("semantic:conflict".into());
        d.confidence = d.confidence.min(0.7);
    }
    if decided {
        signals.push("semantic-classified".into());
    }
    if !semantic.api_break_candidates().is_empty() {
        signals.push("semantic:api-break-candidate".into());
    }
    if !semantic.guardrails.is_empty() {
        signals.push("semantic:guardrail".into());
    }
    if !semantic.cross_file.is_empty() {
        signals.push("semantic:cross-file".into());
    }
    decided
}

/// Raise the item to at least the release level its semver-rule findings imply (issue #24),
/// whatever the commit message or a model says; `major` makes it breaking. With `record`, the
/// rules that fired are named in the signals (`semantic:rule:type_narrowed`). Returns whether
/// the rules decided anything.
fn apply_semver_rules(
    semantic: &SemanticEvidence,
    d: &mut Decision,
    signals: &mut Vec<String>,
    record: bool,
) -> bool {
    use crate::rules::{level_rank, max_level};
    let Some(level) = semantic.rule_bump.as_deref() else {
        return false;
    };
    if record {
        for change in &semantic.model_changes {
            let signal = format!("semantic:rule:{}", change.rule);
            if level_rank(&change.bump) > 0 && !signals.contains(&signal) {
                signals.push(signal);
            }
        }
    }
    let raised = max_level(&d.semver, level).to_owned();
    if level == "major" {
        d.kind = "breaking".into();
        d.audience = "external".into();
        d.confidence = d.confidence.max(0.86);
    } else if level_rank(&raised) > level_rank(&d.semver) {
        // Only additions at this level: a "changed" item adds something.
        let additions = semantic
            .deciding_model_changes(level)
            .iter()
            .all(|c| c.change == "added");
        if d.kind == "changed" && additions {
            d.kind = "added".into();
        }
        d.confidence = d.confidence.max(0.74);
    }
    d.semver = raised;
    true
}

/// Whether the changeset only changes manifests mechanically (`Commit::mechanical_files`), plus
/// changelogs and tests.
fn release_mechanics(group: &ChangeGroup, files: &[crate::models::ChangedFile]) -> bool {
    let mechanical = |path: &str| {
        let mut touching = group
            .commits
            .iter()
            .filter(|c| c.files.iter().any(|f| f.path == path))
            .peekable();
        touching.peek().is_some() && touching.all(|c| c.mechanical_files.iter().any(|m| m == path))
    };
    let mut any = false;
    for file in files {
        if mechanical(&file.path) {
            any = true;
        } else if !(crate::vocab::is_test_path(&file.path)
            || crate::grouper::is_generated_release_artifact(&file.path))
        {
            return false;
        }
    }
    any
}

/// Branch prefixes and the change kind they declare (`fix/virtual-workspaces`).
const BRANCH_KINDS: &[(&str, &str)] = &[
    ("fix", "fixed"),
    ("fixes", "fixed"),
    ("bugfix", "fixed"),
    ("bug", "fixed"),
    ("hotfix", "fixed"),
    ("feat", "added"),
    ("feature", "added"),
    ("features", "added"),
    ("perf", "performance"),
    ("refactor", "refactoring"),
    ("docs", "documentation"),
    ("doc", "documentation"),
    ("test", "tests"),
    ("tests", "tests"),
    ("build", "build"),
    ("ci", "build"),
    ("chore", "internal"),
    ("security", "security"),
];

fn fix_title() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(fix|fixes|fixed|bugfix|hotfix)\b|\b(works again|no longer (crash(es)?|fails?|throws?|hangs?))\b")
            .unwrap()
    })
}

fn fix_description() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(works again|no longer (crash|fail|throw|error|hang)s?|fix(es|ed)? (a |the )?(bug|crash|regression))\b")
            .unwrap()
    })
}

/// The kind a PR declares without a Conventional Commit or label, with its signal: its branch
/// prefix (`fix/…` → fixed, `feat/…` → added, `chore/…` → internal, ...), else a fix stated in
/// its title (`Fix …`, "works again", "no longer crashes") or in the first paragraph of its
/// description.
fn pr_intent(pr: Option<&crate::models::PullRequest>) -> Option<(&'static str, String)> {
    let pr = pr?;
    let prefix = pr
        .head_ref
        .split_once('/')
        .map(|(prefix, _)| prefix.to_lowercase());
    if let Some(prefix) = prefix {
        if let Some((_, kind)) = BRANCH_KINDS.iter().find(|(p, _)| *p == prefix) {
            return Some((kind, format!("branch:{prefix}")));
        }
    }
    if fix_title().is_match(pr.title.trim()) {
        return Some(("fixed", "title:fix".into()));
    }
    let first_paragraph = pr.body.trim().split("\n\n").next().unwrap_or("");
    fix_description()
        .is_match(first_paragraph)
        .then(|| ("fixed", "description:fix".into()))
}

fn classify_area(labels: &[String], diff: &DiffEvidence) -> String {
    if let Some(area) = labels.iter().find_map(|l| label_area(l.trim())) {
        return area.into();
    }
    let mut areas: Vec<(&String, usize)> = diff
        .files_by_area
        .iter()
        .map(|(a, p)| (a, p.len()))
        .collect();
    if areas.is_empty() {
        return "general".into();
    }
    areas.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    areas[0].0.clone()
}

fn kind_from_statuses(diff: &DiffEvidence) -> Option<&'static str> {
    let statuses: Vec<String> = diff
        .file_statuses
        .values()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect();
    if statuses.is_empty() {
        return None;
    }
    if statuses.iter().all(|s| s == "added") {
        return Some("added");
    }
    if statuses.iter().all(|s| s == "removed") {
        return Some("removed");
    }
    None
}

fn has_breaking_signal(group: &ChangeGroup, labels: &[String]) -> bool {
    if labels
        .iter()
        .any(|l| normalize_change_kind(l) == Some("breaking"))
    {
        return true;
    }
    let pr = group.pr.as_ref();
    let haystack = [
        pr.map(|p| p.title.as_str()).unwrap_or(""),
        pr.map(|p| p.body.as_str()).unwrap_or(""),
        &group
            .commits
            .iter()
            .map(|c| c.message.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    ]
    .join("\n");
    breaking_change_text().is_match(&haystack)
}

fn boundary(commit: &Commit) -> Value {
    json!({
        "sha": commit.sha,
        "subject": subject(&commit.message),
        "previous_sha": commit.parent_sha,
        "initial_commit": commit.parent_sha.is_none(),
        "derived_conventional": commit.derived_intent.as_ref().map(|i| i.message()),
    })
}

/// `_derived_conventional_commit_payloads`: the model-derived commit of each commit that has one.
fn derived_conventional_commit_payloads(commits: &[Commit]) -> Vec<Value> {
    commits
        .iter()
        .filter_map(|commit| {
            let derived = commit.derived_intent.as_ref()?;
            let mut payload = json!({
                "sha": commit.sha,
                "previous_sha": commit.parent_sha,
                "initial_commit": commit.parent_sha.is_none(),
                "authored_subject": subject(&commit.message),
            });
            if let Value::Object(intent) = derived.payload() {
                for (key, value) in intent {
                    payload[key] = value;
                }
            }
            Some(payload)
        })
        .collect()
}

fn diff_summary(diff: &DiffEvidence, group: &ChangeGroup) -> Map<String, Value> {
    let boundaries = match (group.commits.first(), group.commits.last()) {
        (Some(first), Some(last)) => json!({"first": boundary(first), "last": boundary(last)}),
        _ => json!({"first": null, "last": null}),
    };
    let mut map = Map::new();
    map.insert("summary".into(), json!(diff.summary));
    map.insert("files_by_area".into(), json!(diff.files_by_area));
    map.insert("file_statuses".into(), json!(diff.file_statuses));
    map.insert("commit_boundaries".into(), boundaries);
    map.insert("api_changes".into(), json!(diff.api_changes));
    map.insert("migrations".into(), json!(diff.migration_changes));
    map.insert("config_changes".into(), json!(diff.config_changes));
    map.insert(
        "representative_hunks".into(),
        json!(diff.representative_hunks),
    );
    map.insert("grouping_reason".into(), json!(group.grouping_reason));
    map.insert(
        "engine".into(),
        json!(if diff.semantic.is_some() {
            "intentumdiff"
        } else {
            "git"
        }),
    );
    map.insert(
        "semantic".into(),
        diff.semantic
            .as_ref()
            .map(|s| json!(s))
            .unwrap_or(Value::Null),
    );
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ChangedFile, PullRequest};

    fn group(subject: &str, branch: &str, title: &str, body: &str, labels: &[&str]) -> ChangeGroup {
        let files = vec![ChangedFile {
            path: "src/extension.ts".into(),
            status: "modified".into(),
            patch: String::new(),
        }];
        ChangeGroup {
            pr: Some(PullRequest {
                number: 181,
                title: title.into(),
                body: body.into(),
                labels: labels.iter().map(|l| (*l).to_owned()).collect(),
                files: files.clone(),
                head_ref: branch.into(),
                subject: subject.into(),
                ..PullRequest::default()
            }),
            commits: vec![Commit {
                sha: "a".repeat(40),
                message: subject.into(),
                files: files.clone(),
                ..Commit::default()
            }],
            files,
            grouping_reason: "Grouped by PR #181.".into(),
        }
    }

    fn kind_of(group: &ChangeGroup) -> (String, Vec<String>) {
        let item = classify(group, "v1", "HEAD", None, crate::prose::SummaryStyle::Prose);
        (item.classification.kind, item.evidence.commit_signals)
    }

    const MERGE: &str = "Merge pull request #181 from o/x";

    #[test]
    fn branch_prefixes_declare_the_kind() {
        for (branch, kind, signal) in [
            ("fix/visible-change-types", "fixed", "branch:fix"),
            ("hotfix/crash", "fixed", "branch:hotfix"),
            ("feat/engine-install-guidance", "added", "branch:feat"),
            ("chore/activation-events", "internal", "branch:chore"),
            ("docs/global-diff-defaults", "documentation", "branch:docs"),
        ] {
            let (found, signals) = kind_of(&group(MERGE, branch, "Do a thing", "", &[]));
            assert_eq!(found, kind, "{branch}");
            assert!(
                signals.contains(&signal.to_owned()),
                "{branch}: {signals:?}"
            );
        }
        // A branch with no kind prefix says nothing.
        assert_eq!(
            kind_of(&group(
                MERGE,
                "claude/ux-settings-rename",
                "Do a thing",
                "",
                &[]
            ))
            .0,
            "changed"
        );
        let item = classify(
            &group(MERGE, "chore/activation-events", "Do a thing", "", &[]),
            "v1",
            "HEAD",
            None,
            crate::prose::SummaryStyle::Prose,
        );
        assert_eq!(item.classification.audience, "internal");
        assert_eq!(item.classification.semver, "none");
    }

    #[test]
    fn titles_and_descriptions_can_state_a_fix() {
        let fixed = |title: &str, body: &str| kind_of(&group(MERGE, "", title, body, &[])).0;
        assert_eq!(fixed("Fix Configure Visible Change Types", ""), "fixed");
        assert_eq!(fixed("Image diffs work again", ""), "changed");
        assert_eq!(
            fixed("Configure Visible Change Types works again", ""),
            "fixed"
        );
        assert_eq!(fixed("Panel no longer crashes on empty repos", ""), "fixed");
        assert_eq!(
            fixed(
                "Register movedCode",
                "Configure Visible Change Types works again. It failed with an error.\n\nMore."
            ),
            "fixed"
        );
        // Words that only look like fixes.
        assert_eq!(fixed("Add crash reporting", ""), "changed");
        assert_eq!(fixed("Prefix the settings", ""), "changed");
        // Only the description's first paragraph counts.
        assert_eq!(
            fixed("Tidy panel", "Tidies the panel.\n\nWorks again now."),
            "changed"
        );
    }

    /// A provider that always proposes "added" with high confidence.
    struct Eager;

    impl crate::providers::Provider for Eager {
        fn summarize(
            &self,
            _request: &crate::providers::ProviderRequest,
        ) -> crate::providers::ProviderResponse {
            crate::providers::ProviderResponse {
                content: "Reworded.".into(),
                confidence: 0.95,
                model: "eager".into(),
                metadata: Default::default(),
                reasoning: String::new(),
            }
        }

        fn classify(
            &self,
            _request: &crate::providers::ProviderRequest,
        ) -> crate::providers::ProviderResponse {
            crate::providers::ProviderResponse {
                content: "added/api/external/minor".into(),
                confidence: 0.95,
                model: "eager".into(),
                metadata: Default::default(),
                reasoning: String::new(),
            }
        }

        fn class_name(&self) -> &'static str {
            "Eager"
        }
    }

    #[test]
    fn models_do_not_override_what_the_pr_says_it_is() {
        let assist = ModelAssist {
            provider: Box::new(Eager),
            provider_mode: Some("eager".into()),
            privacy: "metadata-only".into(),
            style: Default::default(),
            summary_only: false,
        };
        let run = |g: &ChangeGroup| {
            classify(
                g,
                "v1",
                "HEAD",
                Some(&assist),
                crate::prose::SummaryStyle::Prose,
            )
            .classification
            .kind
        };
        assert_eq!(
            run(&group(
                MERGE,
                "fix/visible-change-types",
                "Do a thing",
                "",
                &[]
            )),
            "fixed"
        );
        // Without a declared intent the model may still classify.
        assert_eq!(
            run(&group(MERGE, "claude/x", "Do a thing", "", &[])),
            "added"
        );
    }

    #[test]
    fn manifest_mechanics_are_internal() {
        let with_files = |paths: &[&str], mechanical: &[&str], branch: &str| {
            let mut g = group(MERGE, branch, "Prepare 0.0.6: version bump", "", &[]);
            let files: Vec<ChangedFile> = paths
                .iter()
                .map(|p| ChangedFile {
                    path: (*p).into(),
                    status: "modified".into(),
                    patch: String::new(),
                })
                .collect();
            g.files = files.clone();
            g.pr.as_mut().unwrap().files = files.clone();
            g.commits[0].files = files;
            g.commits[0].mechanical_files = mechanical.iter().map(|m| (*m).to_owned()).collect();
            g
        };
        let bump = with_files(
            &["package.json", "package-lock.json", "CHANGELOG.md"],
            &["package.json", "package-lock.json"],
            "",
        );
        let item = classify(&bump, "v1", "HEAD", None, crate::prose::SummaryStyle::Prose);
        assert_eq!(
            (
                item.classification.kind.as_str(),
                item.classification.semver.as_str()
            ),
            ("internal", "none")
        );
        assert!(item
            .evidence
            .commit_signals
            .contains(&"release-mechanics".to_owned()));
        // With tests, and against a fix/ branch, it is still mechanics.
        let events = with_files(
            &["package.json", "test/a.test.ts"],
            &["package.json"],
            "fix/x",
        );
        assert_eq!(kind_of(&events).0, "internal");
        // A lockfile with dependency changes, or any source file, is not.
        let deps = with_files(
            &["package.json", "package-lock.json"],
            &["package.json"],
            "",
        );
        assert_eq!(kind_of(&deps).0, "changed");
        let code = with_files(&["package.json", "src/a.ts"], &["package.json"], "");
        assert_eq!(kind_of(&code).0, "changed");
    }

    #[test]
    fn conventional_commits_and_labels_outrank_the_branch() {
        let squash = "feat: engine install guidance (#181)";
        assert_eq!(kind_of(&group(squash, "fix/x", squash, "", &[])).0, "added");
        assert_eq!(
            kind_of(&group(MERGE, "fix/x", "Do a thing", "", &["feature"])).0,
            "added"
        );
    }

    /// #24: the semver rules set a floor under the release level: a `fix:` commit that
    /// narrows a column is major and breaking, and an addition-only minor is "added".
    #[test]
    fn semver_rules_raise_the_release_level() {
        use crate::semantic::{CommitSemantics, FileSemantics, ModelChange};
        let ruled = |subject: &str, changes: Vec<ModelChange>| {
            let files = vec![ChangedFile {
                path: "schema.hcl".into(),
                status: "modified".into(),
                patch: String::new(),
            }];
            let mut digest = CommitSemantics::new(&"b".repeat(40), Some("p"), "x");
            digest.files.push(FileSemantics {
                path: "schema.hcl".into(),
                old_path: "schema.hcl".into(),
                language: "hcl".into(),
                group_counts: [("MEANINGFUL_CHANGE".to_owned(), 1)].into(),
                meaningful_change_types: [("MODIFICATION".to_owned(), 1)].into(),
                has_semantic_changes: true,
                model_changes: changes,
                ..FileSemantics::default()
            });
            let group = ChangeGroup {
                pr: None,
                commits: vec![Commit {
                    sha: "b".repeat(40),
                    message: subject.into(),
                    files: files.clone(),
                    semantics: Some(digest),
                    ..Commit::default()
                }],
                files,
                grouping_reason: "single commit".into(),
            };
            classify(
                &group,
                "v1",
                "HEAD",
                None,
                crate::prose::SummaryStyle::Prose,
            )
        };
        let change = |symbol: &str, change: &str, rule: &str, bump: &str| ModelChange {
            symbol: symbol.into(),
            change: change.into(),
            file: "schema.hcl".into(),
            old_symbol: None,
            before: (change == "type_changed").then(|| "varchar(512)".into()),
            after: (change == "type_changed").then(|| "varchar(255)".into()),
            rule: rule.into(),
            bump: bump.into(),
        };
        let narrowed = ruled(
            "fix: limit email length",
            vec![change(
                "users.email",
                "type_changed",
                "type_narrowed",
                "major",
            )],
        );
        assert_eq!(narrowed.classification.kind, "breaking");
        assert_eq!(narrowed.classification.semver, "major");
        assert!(narrowed
            .evidence
            .commit_signals
            .contains(&"semantic:rule:type_narrowed".to_owned()));
        assert_eq!(
            narrowed.content.summary,
            "Limited email length. Changed the type of `users.email` from `varchar(512)` to \
             `varchar(255)`."
        );

        let added = ruled(
            "wip",
            vec![change("users.nickname", "added", "added_optional", "minor")],
        );
        assert_eq!(added.classification.kind, "added");
        assert_eq!(added.classification.semver, "minor");
        assert_eq!(added.content.summary, "Added `users.nickname`.");

        // A level the commit already exceeds is kept.
        let feat = ruled(
            "feat!: new schema",
            vec![change("users.nickname", "added", "added_optional", "minor")],
        );
        assert_eq!(feat.classification.semver, "major");
        // A rule set to `none` changes nothing.
        let none = ruled(
            "fix: tidy",
            vec![change("users.nickname", "added", "added_optional", "none")],
        );
        assert_eq!(none.classification.semver, "patch");
        assert!(!none
            .evidence
            .commit_signals
            .iter()
            .any(|s| s.starts_with("semantic:rule:")));
    }
}
