//! The release handoff note (`verlato handoff`): a short Markdown note saying what a range or
//! a pull request changes and what state it is in, for a repository's release-readiness check
//! and for the person who merges.
//!
//! Two kinds of field are in it, and they have different sources:
//!
//! - **Change fields** come from Verlato's own evidence: the draft for the range (changesets,
//!   breaking flags, summary), the packages the changed files belong to (`rab.yml`, or the
//!   manifests in the repository) and the `changelog.d/` fragments the range adds.
//! - **State fields** (head SHA, mergeable, merge state, review decision, unresolved review
//!   threads, the head's check runs) come only from the read-only GitHub lookup (`--pr`) or
//!   from the caller (`--state-file`, `--field`). A field with no source is `unknown`; nothing
//!   is guessed, and no check is reported as passed that was not read.
//!
//! The command only reads: it never posts or edits a comment (see `docs/open-core.md`). The
//! note carries a marker, `<!-- verlato-handoff:<head sha> -->`, so the repository's own
//! workflow can find and update the comment it posted.

use anyhow::{bail, Context as _, Result};
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

use crate::drafts::{DraftDocument, DraftItem};
use crate::git::{Git, GitHubApi};
use crate::pipeline::Context;

pub const SCHEMA: &str = "verlato.handoff.v1";
pub const UNKNOWN: &str = "unknown";
pub const MARKER_PREFIX: &str = "<!-- verlato-handoff:";

/// The built-in fields, in their default order: `(id, label, required by --check)`. The nine
/// required labels are the ones rs-rich-cli's release-readiness check looks for
/// (`handoffRequiredText`).
pub const DEFAULT_FIELDS: &[(&str, &str, bool)] = &[
    ("summary", "Summary:", false),
    ("changesets", "Changesets:", false),
    ("packages", "Packages touched:", false),
    ("breaking", "Breaking changes:", false),
    ("fragments", "Changelog fragments:", false),
    ("publish_tag", "Selected publish tag", true),
    ("publish_target", "Publish target:", true),
    ("head_sha", "Head SHA:", true),
    ("mergeable", "Mergeable:", true),
    ("merge_state", "Merge state:", true),
    ("review_decision", "Review decision:", true),
    (
        "unresolved_review_threads",
        "Unresolved review threads:",
        true,
    ),
    ("validation_summary", "Validation summary:", true),
    ("remaining_blocker", "Remaining visible blocker:", true),
];

/// Other spellings of the built-in field ids a state file may use: the keys of
/// `gh pr view --json headRefOid,mergeable,mergeStateStatus,reviewDecision`.
const ALIASES: &[(&str, &str)] = &[
    ("headRefOid", "head_sha"),
    ("mergeStateStatus", "merge_state"),
    ("reviewDecision", "review_decision"),
    ("unresolvedReviewThreads", "unresolved_review_threads"),
    ("validation", "validation_summary"),
    ("blocker", "remaining_blocker"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct FieldSpec {
    pub id: String,
    pub label: String,
    pub required: bool,
}

/// The `handoff` section of `verlato.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct HandoffConfig {
    pub title: String,
    pub fields: Vec<FieldSpec>,
    /// Fixed values by field id (`handoff.values`), e.g. `{"publish_target": "crates.io"}`.
    pub values: IndexMap<String, String>,
}

fn default_spec(id: &str) -> FieldSpec {
    match DEFAULT_FIELDS.iter().find(|(known, _, _)| *known == id) {
        Some((id, label, required)) => FieldSpec {
            id: (*id).to_owned(),
            label: (*label).to_owned(),
            required: *required,
        },
        // A field of the repository's own: its value comes from the caller or `values`.
        None => FieldSpec {
            id: id.to_owned(),
            label: format!("{id}:"),
            required: false,
        },
    }
}

impl Default for HandoffConfig {
    fn default() -> Self {
        Self {
            title: "Release handoff".into(),
            fields: DEFAULT_FIELDS
                .iter()
                .map(|(id, _, _)| default_spec(id))
                .collect(),
            values: IndexMap::new(),
        }
    }
}

fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_owned()).filter(|t| !t.is_empty()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

impl HandoffConfig {
    pub fn from_raw(raw: Option<&Value>) -> Result<Self> {
        let mut config = Self::default();
        let Some(raw) = raw.filter(|r| !r.is_null()) else {
            return Ok(config);
        };
        let section = raw
            .as_object()
            .context("Invalid handoff config: expected an object")?;
        for key in section.keys() {
            if !["title", "fields", "labels", "values"].contains(&key.as_str()) {
                bail!("Invalid handoff config: unknown key {key:?} (expected title, fields, labels or values)");
            }
        }
        if let Some(title) = section.get("title") {
            config.title = title
                .as_str()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .context("Invalid handoff config: title must be a non-empty string")?
                .to_owned();
        }
        if let Some(fields) = section.get("fields") {
            let list = fields
                .as_array()
                .filter(|l| !l.is_empty())
                .context("Invalid handoff config: fields must be a non-empty list")?;
            config.fields = Vec::new();
            for entry in list {
                let spec = match entry {
                    Value::String(id) => default_spec(id.trim()),
                    Value::Object(object) => {
                        let id = object
                            .get("field")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .context("Invalid handoff config: a field entry needs \"field\"")?;
                        let mut spec = default_spec(id);
                        for (key, value) in object {
                            match key.as_str() {
                                "field" => {}
                                "label" => {
                                    spec.label = value
                                        .as_str()
                                        .map(str::trim)
                                        .filter(|l| !l.is_empty())
                                        .with_context(|| {
                                            format!("Invalid handoff config: label of {id:?} must be a non-empty string")
                                        })?
                                        .to_owned();
                                }
                                "required" => {
                                    spec.required = value.as_bool().with_context(|| {
                                        format!("Invalid handoff config: required of {id:?} must be true or false")
                                    })?;
                                }
                                other => bail!(
                                    "Invalid handoff config: unknown key {other:?} in the entry for {id:?} (expected field, label or required)"
                                ),
                            }
                        }
                        spec
                    }
                    other => bail!(
                        "Invalid handoff config: a field entry is an id or an object, got {other}"
                    ),
                };
                if spec.id.is_empty() {
                    bail!("Invalid handoff config: a field id is empty");
                }
                if config.fields.iter().any(|f| f.id == spec.id) {
                    bail!(
                        "Invalid handoff config: field {:?} is listed twice",
                        spec.id
                    );
                }
                config.fields.push(spec);
            }
        }
        if let Some(labels) = section.get("labels") {
            let labels = labels
                .as_object()
                .context("Invalid handoff config: labels must be an object of field id to label")?;
            for (id, label) in labels {
                let label = label
                    .as_str()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .with_context(|| {
                        format!(
                            "Invalid handoff config: label of {id:?} must be a non-empty string"
                        )
                    })?;
                let field = config
                    .fields
                    .iter_mut()
                    .find(|f| f.id == *id)
                    .with_context(|| {
                        format!(
                            "Invalid handoff config: labels names {id:?}, which is not in fields"
                        )
                    })?;
                field.label = label.to_owned();
            }
        }
        if let Some(values) = section.get("values") {
            let values = values
                .as_object()
                .context("Invalid handoff config: values must be an object of field id to value")?;
            for (id, value) in values {
                let text = scalar_text(value).with_context(|| {
                    format!("Invalid handoff config: value of {id:?} must be a string, number or boolean")
                })?;
                config.values.insert(id.clone(), text);
            }
        }
        Ok(config)
    }
}

/// What `verlato handoff` was asked for.
#[derive(Debug, Clone, Default)]
pub struct HandoffRequest {
    /// The start of the range; `None` with `pr` uses the pull request's base branch.
    pub base: Option<String>,
    pub head: String,
    /// The pull request whose state the read-only GitHub lookup reads.
    pub pr: Option<i64>,
    /// A JSON file of field values the caller already has.
    pub state_file: Option<String>,
    /// `--field id=value` values; they win over the state file and the lookup.
    pub fields: Vec<(String, String)>,
    /// What the author validated locally (`--validation`).
    pub validation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HandoffField {
    pub field: String,
    pub label: String,
    pub value: String,
    /// Where the value came from: `flag`, `state-file`, `config`, `github`, `git`, `verlato`,
    /// `rab`, `manifests` or `derived`; `None` when the field is unknown.
    pub source: Option<String>,
    pub required: bool,
    pub unknown: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HandoffChangeset {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub kind: String,
    pub semver: String,
    pub pr_number: Option<i64>,
    pub breaking: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CheckSummary {
    pub passed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub pending: usize,
    /// The names of the failed check runs, sorted.
    pub failing: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Handoff {
    pub schema: &'static str,
    pub title: String,
    pub base_ref: String,
    pub head_ref: String,
    pub pr: Option<i64>,
    /// `<!-- verlato-handoff:<head sha> -->` (`unknown` when the head SHA has no source).
    pub marker: String,
    pub fields: Vec<HandoffField>,
    /// The ids of the required fields that are unknown: `--check` fails on any.
    pub unknown_required: Vec<String>,
    pub changesets: Vec<HandoffChangeset>,
    pub packages: Vec<String>,
    pub fragments: Vec<String>,
    /// The head's check runs, when they were read.
    pub checks: Option<CheckSummary>,
    /// Why state fields are unknown, or what the lookup could not read.
    pub notes: Vec<String>,
    pub markdown: String,
}

/// A value and where it came from.
type Sourced = (String, &'static str);

/// One release package of `rab.yml`.
#[derive(Debug, Clone, PartialEq)]
struct RabPackage {
    name: String,
    registry: Option<String>,
    tag: Option<String>,
    paths: Vec<String>,
}

/// The packages of a `rab.yml` (`packages:` with `name`, `registry`, `manifest`, `version`,
/// `tag`, `paths`). A package with no `paths` (or an empty list) ships its manifest's
/// directory, as rab's own `Package.shipped` says.
fn rab_packages(source: &str) -> Result<Vec<RabPackage>> {
    let document: serde_yaml::Value =
        serde_yaml::from_str(source).context("Unable to parse rab.yml")?;
    let text = |value: Option<&serde_yaml::Value>| match value {
        Some(serde_yaml::Value::String(text)) => Some(text.trim().to_owned()),
        Some(serde_yaml::Value::Number(number)) => Some(number.to_string()),
        _ => None,
    };
    let Some(packages) = document.get("packages").and_then(|p| p.as_sequence()) else {
        return Ok(Vec::new());
    };
    Ok(packages
        .iter()
        .filter_map(|package| {
            let name = text(package.get("name")).filter(|n| !n.is_empty())?;
            let version = text(package.get("version")).filter(|v| !v.is_empty());
            // rab's default tag format.
            let template = text(package.get("tag")).unwrap_or_else(|| "{name}-v{version}".into());
            let tag = version.map(|version| {
                template
                    .replace("{name}", &name)
                    .replace("{version}", &version)
            });
            let mut paths: Vec<String> = package
                .get("paths")
                .and_then(|p| p.as_sequence())
                .map(|paths| paths.iter().filter_map(|p| text(Some(p))).collect())
                .unwrap_or_default();
            if paths.is_empty() {
                // rab's fallback: everything under the manifest's directory.
                if let Some(manifest) = text(package.get("manifest")).filter(|m| !m.is_empty()) {
                    let manifest = manifest.trim_start_matches("./");
                    paths.push(match manifest.rsplit_once('/') {
                        Some((directory, _)) if !directory.is_empty() => format!("{directory}/**"),
                        _ => "**".to_owned(),
                    });
                }
            }
            Some(RabPackage {
                registry: text(package.get("registry")).filter(|r| !r.is_empty()),
                name,
                tag,
                paths,
            })
        })
        .collect())
}

/// The rab packages whose `paths` match one of `files`.
fn rab_touched<'a>(packages: &'a [RabPackage], files: &[String]) -> Result<Vec<&'a RabPackage>> {
    let mut touched = Vec::new();
    for package in packages {
        let mut builder = globset::GlobSetBuilder::new();
        for pattern in &package.paths {
            builder.add(
                globset::GlobBuilder::new(pattern)
                    .literal_separator(true)
                    .build()
                    .with_context(|| format!("rab.yml: invalid path pattern {pattern:?}"))?,
            );
        }
        let set = builder.build()?;
        if files.iter().any(|file| set.is_match(file)) {
            touched.push(package);
        }
    }
    Ok(touched)
}

const MANIFESTS: &[&str] = &["Cargo.toml", "package.json", "pyproject.toml"];

/// The package name a manifest declares, if it declares one.
fn manifest_name(file_name: &str, source: &str) -> Option<String> {
    if file_name == "package.json" {
        let value: Value = serde_json::from_str(source).ok()?;
        return value.get("name").and_then(Value::as_str).map(str::to_owned);
    }
    // TOML: `name = "…"` in `[package]` (Cargo) or `[project]` (Python).
    let table = if file_name == "Cargo.toml" {
        "[package]"
    } else {
        "[project]"
    };
    let mut inside = false;
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == table;
        } else if inside {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "name" {
                    let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
                    return Some(value.to_owned()).filter(|v| !v.is_empty());
                }
            }
        }
    }
    None
}

/// The packages `files` belong to, from the manifests tracked at `head`: a file belongs to the
/// package of the nearest directory above it that holds a manifest with a name.
fn manifest_packages(git: &Git, head: &str, files: &[String]) -> Vec<String> {
    let Ok(listing) = git.run(&["ls-tree", "-r", "--name-only", head]) else {
        return Vec::new();
    };
    // Directory ("" for the root) → package name.
    let mut packages: Vec<(String, String)> = Vec::new();
    for path in listing.lines() {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        if !MANIFESTS.contains(&name) || packages.iter().any(|(d, _)| d == dir) {
            continue;
        }
        let Ok(source) = git.run(&["show", &format!("{head}:{path}")]) else {
            continue;
        };
        if let Some(package) = manifest_name(name, &source) {
            packages.push((dir.to_owned(), package));
        }
    }
    let mut touched = BTreeSet::new();
    for file in files {
        let owner = packages
            .iter()
            .filter(|(dir, _)| dir.is_empty() || file.starts_with(&format!("{dir}/")))
            .max_by_key(|(dir, _)| dir.len());
        if let Some((_, package)) = owner {
            touched.insert(package.clone());
        }
    }
    touched.into_iter().collect()
}

/// The fragment files the range adds or changes.
/// `directory` as Git names paths: relative to the repository, with `/` between its parts
/// and no `./` or trailing `/` (`./changelog.d/` is `changelog.d`; `.` is the root, empty).
fn repository_relative(directory: &str) -> String {
    directory
        .replace('\\', "/")
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}

fn fragments_in_range(git: &Git, base: &str, head: &str, directory: &str) -> Vec<String> {
    // The configuration takes `./changelog.d` as well as `changelog.d`; Git lists the
    // files without the `./`, so the prefix they are matched against has none either.
    let directory = repository_relative(directory);
    let directory = directory.as_str();
    let pathspec = if directory.is_empty() { "." } else { directory };
    let base = if crate::git::is_root_base(base) {
        git.empty_tree()
    } else {
        base.to_owned()
    };
    let Ok(listing) = git.run(&[
        "diff",
        // NUL between names, and none quoted: Git quotes a name with a non-ASCII
        // character (`"changelog.d/s\303\251curit\303\251.md"`) in its line output.
        "-z",
        "--name-only",
        "--diff-filter=AMR",
        &base,
        head,
        "--",
        pathspec,
    ]) else {
        return Vec::new();
    };
    let mut paths: Vec<String> = listing
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter(|path| {
            let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
            // As `fragments::load`: Markdown files directly in the directory, no README.
            let rest = if directory.is_empty() {
                Some(*path)
            } else {
                path.strip_prefix(directory)
                    .and_then(|rest| rest.strip_prefix('/'))
            };
            rest.is_some_and(|rest| !rest.contains('/'))
                && name.ends_with(".md")
                && !name.starts_with('.')
                && name != "readme.md"
                && name != "template.md"
        })
        .map(str::to_owned)
        .collect();
    paths.sort();
    paths
}

/// The fragments of `paths` as committed at `head`: what the range's fragment files say in
/// the revision the note describes, whatever the working directory holds.
fn fragments_at(
    git: &Git,
    head: &str,
    paths: &[String],
) -> Result<Vec<crate::fragments::Fragment>> {
    let mut fragments = Vec::new();
    for path in paths {
        let source = git
            .run(&["show", &format!("{head}:{path}")])
            .with_context(|| format!("Unable to read fragment {path} at {head}"))?;
        let name = path.rsplit('/').next().unwrap_or(path);
        fragments.extend(crate::fragments::parse_entries(path, name, &source)?);
    }
    Ok(fragments)
}

fn visible_items(document: &DraftDocument) -> Vec<&DraftItem> {
    document
        .sections
        .iter()
        .filter(|section| !section.hidden)
        .flat_map(|section| section.items.iter())
        .filter(|item| !item.hidden)
        .collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first sentence of a draft entry, on one line; the whole entry when it is one sentence. A
/// full stop inside a code span, before a lower-case word or after "e.g." ends nothing.
fn lead_sentence(text: &str) -> String {
    let text = one_line(text);
    let mut in_code = false;
    for (index, c) in text.char_indices() {
        if c == '`' {
            in_code = !in_code;
        }
        if in_code || !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let rest = &text[index + 1..];
        // Closing marks stay with the sentence: `**Done.** Next`.
        let after = rest.trim_start_matches(['*', '_', ')', ']', '"', '\'', '”', '’']);
        let end = text.len() - after.len();
        let Some(next) = after.strip_prefix(' ') else {
            continue;
        };
        let abbreviation = ["e.g.", "i.e.", "etc.", "vs.", "cf."]
            .iter()
            .any(|a| text[..=index].to_lowercase().ends_with(a));
        if !abbreviation && !next.starts_with(char::is_lowercase) {
            return text[..end].to_owned();
        }
    }
    text
}

fn check_suite(run: &Value) -> Option<u64> {
    run.pointer("/check_suite/id").and_then(Value::as_u64)
}

/// Whether a check name appears in more than one check suite: only then can a newer run of a
/// workflow have replaced an older one's checks.
fn repeated_across_suites(runs: &[Value]) -> bool {
    let mut suites: HashMap<&str, u64> = HashMap::new();
    runs.iter().any(
        |run| match (run.get("name").and_then(Value::as_str), check_suite(run)) {
            (Some(name), Some(suite)) => *suites.entry(name).or_insert(suite) != suite,
            _ => false,
        },
    )
}

/// The check runs without those a newer run of the same workflow replaced (a cancelled run and
/// the one that cancelled it are both on the head). A check is replaced only by a newer check
/// with its name, from another run of the same workflow, for the same event and branch. Checks
/// that share a name in different workflows, or in one run, are all kept, and so is every check
/// whose workflow run is not in `workflow_runs`.
pub fn latest_checks(runs: Vec<Value>, workflow_runs: &[Value]) -> Vec<Value> {
    type Key<'a> = (u64, &'a str, &'a str);
    // Each check suite's workflow, and its run's number: GitHub counts a workflow's runs up from
    // 1. A job's own start time says nothing here, as an older run's job can start later.
    let workflows: HashMap<u64, (Key, u64)> = workflow_runs
        .iter()
        .filter_map(|run| {
            let text = |key: &str| run.get(key).and_then(Value::as_str).unwrap_or("");
            let number = |key: &str| run.get(key).and_then(Value::as_u64);
            Some((
                number("check_suite_id")?,
                (
                    (number("workflow_id")?, text("event"), text("head_branch")),
                    number("run_number")?,
                ),
            ))
        })
        .collect();
    let identity = |run: &Value| {
        let (workflow, number) = *workflows.get(&check_suite(run)?)?;
        let name = run.get("name")?.as_str()?.to_owned();
        Some(((workflow, name), number))
    };
    let mut newest: HashMap<(Key, String), u64> = HashMap::new();
    for (check, number) in runs.iter().filter_map(identity) {
        let best = newest.entry(check).or_insert(number);
        *best = number.max(*best);
    }
    let replaced: Vec<bool> = runs
        .iter()
        .map(|run| identity(run).is_some_and(|(check, number)| number < newest[&check]))
        .collect();
    runs.into_iter()
        .zip(replaced)
        .filter_map(|(run, replaced)| (!replaced).then_some(run))
        .collect()
}

/// The GitHub Actions job this process runs in, from the runner's environment.
struct OwnJob {
    run_id: String,
    job: String,
}

impl OwnJob {
    fn from_env() -> Option<Self> {
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        (env("GITHUB_ACTIONS")? == "true").then_some(())?;
        Some(OwnJob {
            run_id: env("GITHUB_RUN_ID")?,
            job: env("GITHUB_JOB").unwrap_or_default(),
        })
    }
}

/// Take the job that is writing the note out of the head's checks: it is always still running
/// while it writes, so with it no note could say that nothing blocks. It is the one check of
/// this workflow run that is in progress. When several jobs of the run are, it is the one
/// named like the job's id (a job with no `name`); when that does not settle it either, nothing
/// is taken out, and the answer is `false`.
fn without_own_job(runs: &mut Vec<Value>, own: &OwnJob) -> bool {
    let of_this_run = format!("/actions/runs/{}/job/", own.run_id);
    let text = |run: &Value, key: &str| {
        run.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let mut running: Vec<usize> = (0..runs.len())
        .filter(|&i| {
            text(&runs[i], "details_url").contains(&of_this_run)
                && text(&runs[i], "status").eq_ignore_ascii_case("in_progress")
        })
        .collect();
    if running.len() > 1 {
        running.retain(|&i| text(&runs[i], "name") == own.job);
        if running.len() != 1 {
            return false;
        }
    }
    // None: the run's checks are on another commit than the pull request's head.
    if let [index] = running[..] {
        runs.remove(index);
    }
    true
}

/// Classify the head's check runs. A run that has not completed is pending; `success` passed;
/// `skipped` and `neutral` are skipped; every other conclusion failed.
pub fn summarize_checks(runs: &[Value]) -> CheckSummary {
    let mut summary = CheckSummary::default();
    for run in runs {
        let text = |key: &str| run.get(key).and_then(Value::as_str).unwrap_or("");
        let conclusion = text("conclusion").to_lowercase();
        let completed = text("status").eq_ignore_ascii_case("completed")
            || (text("status").is_empty() && !conclusion.is_empty());
        if !completed {
            summary.pending += 1;
            continue;
        }
        match conclusion.as_str() {
            "success" => summary.passed += 1,
            "skipped" | "neutral" => summary.skipped += 1,
            _ => {
                summary.failed += 1;
                summary.failing.push(match text("name") {
                    "" => "(unnamed check)".to_owned(),
                    name => name.to_owned(),
                });
            }
        }
    }
    summary.failing.sort();
    summary
}

fn checks_line(checks: &CheckSummary) -> String {
    if checks.passed + checks.skipped + checks.failed + checks.pending == 0 {
        return "no check runs on the head".into();
    }
    let mut line = format!(
        "{} passed, {} skipped, {} failed",
        checks.passed, checks.skipped, checks.failed
    );
    if checks.pending > 0 {
        line.push_str(&format!(", {} pending", checks.pending));
    }
    line
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// What the read-only GitHub lookup read for a pull request. Each part is `None` when it could
/// not be read.
#[derive(Debug, Clone, Default)]
pub struct ForgeState {
    pub head_sha: Option<String>,
    pub base_ref: Option<String>,
    pub mergeable: Option<String>,
    pub merge_state: Option<String>,
    pub draft: Option<bool>,
    pub review_decision: Option<String>,
    pub unresolved_threads: Option<usize>,
    pub checks: Option<CheckSummary>,
    pub notes: Vec<String>,
}

/// The pauses before asking GitHub again for a mergeability it is still computing. The first
/// request for a pull request is what starts that computation, so one request often has none.
const MERGEABILITY_WAITS: [std::time::Duration; 3] = [
    std::time::Duration::from_secs(1),
    std::time::Duration::from_secs(2),
    std::time::Duration::from_secs(3),
];

fn is_closed(pr: &Value) -> bool {
    pr.get("state").and_then(Value::as_str) == Some("closed")
}

/// Whether GitHub's answer for a pull request has both parts of its mergeability.
fn has_mergeability(pr: &Value) -> bool {
    let state = pr.get("mergeable_state").and_then(Value::as_str);
    pr.get("mergeable").is_some_and(Value::is_boolean)
        && state.is_some_and(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case(UNKNOWN))
}

/// Read a pull request's state with read-only requests. A request that fails leaves its fields
/// unread, with a note; nothing is inferred from what was read.
pub fn read_forge_state(api: &GitHubApi, number: i64) -> ForgeState {
    let mut state = ForgeState::default();
    let mut pr = match api.pull_request_state(number) {
        Ok(pr) => pr,
        Err(error) => {
            state.notes.push(format!(
                "GitHub lookup of pull request #{number} failed ({error:#})."
            ));
            return state;
        }
    };
    // A closed pull request has nothing left to merge: don't wait for it.
    for wait in MERGEABILITY_WAITS {
        if has_mergeability(&pr) || is_closed(&pr) {
            break;
        }
        std::thread::sleep(wait);
        match api.pull_request_state(number) {
            Ok(newer) => pr = newer,
            // What was read stands; the mergeability stays unknown.
            Err(_) => break,
        }
    }
    let text = |pointer: &str| {
        pr.pointer(pointer)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    state.head_sha = text("/head/sha");
    state.base_ref = text("/base/ref");
    state.draft = pr.get("draft").and_then(Value::as_bool);
    // `mergeable` is null while GitHub is still computing it: unknown, not a guess.
    state.mergeable = pr.get("mergeable").and_then(Value::as_bool).map(|ok| {
        if ok {
            "MERGEABLE".to_owned()
        } else {
            "CONFLICTING".to_owned()
        }
    });
    state.merge_state = text("/mergeable_state")
        .map(|s| s.to_uppercase())
        .filter(|s| s != "UNKNOWN");
    if state.mergeable.is_none() || state.merge_state.is_none() {
        state.notes.push(if is_closed(&pr) {
            let how = match pr.get("merged").and_then(Value::as_bool) {
                Some(true) => "merged",
                _ => "closed",
            };
            format!(
                "Pull request #{number} is already {how}, so GitHub reports no mergeability for it."
            )
        } else {
            "GitHub has not computed the pull request's mergeability yet; run again in a moment."
                .into()
        });
    }
    match api.review_state(number) {
        Ok((decision, unresolved, _)) => {
            // No decision: the base branch requires no review.
            state.review_decision = Some(decision.unwrap_or_else(|| "NONE".into()));
            state.unresolved_threads = Some(unresolved);
        }
        Err(error) => state.notes.push(format!(
            "The review decision and review threads could not be read ({error:#})."
        )),
    }
    if let Some(sha) = &state.head_sha {
        match api.check_runs(sha) {
            Ok(mut runs) => {
                if repeated_across_suites(&runs) {
                    match api.workflow_runs(sha) {
                        Ok(workflow_runs) => runs = latest_checks(runs, &workflow_runs),
                        Err(error) => state.notes.push(format!(
                            "The head's workflow runs could not be read, so checks that a newer \
                             run replaced are counted too ({error:#})."
                        )),
                    }
                }
                // After the replaced checks: this job's own check is what replaced its older ones.
                if OwnJob::from_env().is_some_and(|own| !without_own_job(&mut runs, &own)) {
                    state.notes.push(
                        "Several jobs of this workflow run are in progress and which one writes \
                         this note is not clear, so it is counted as still running."
                            .into(),
                    );
                }
                state.checks = Some(summarize_checks(&runs));
            }
            Err(error) => state.notes.push(format!(
                "The head's check runs could not be read ({error:#})."
            )),
        }
    }
    state
}

/// The caller's values from a state file: field id → value, and its check runs if it has any.
fn read_state_file(path: &str) -> Result<(IndexMap<String, String>, Option<CheckSummary>)> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("Unable to read the state file {path}"))?;
    let value: Value = serde_json::from_str(&text)
        .with_context(|| format!("Invalid state file {path}: not JSON"))?;
    let object = value
        .as_object()
        .with_context(|| format!("Invalid state file {path}: expected an object"))?;
    let mut values = IndexMap::new();
    let mut checks = None;
    for (key, value) in object {
        if ["checks", "check_runs", "statusCheckRollup"].contains(&key.as_str()) {
            let runs = value.as_array().with_context(|| {
                format!("Invalid state file {path}: {key} must be a list of check runs")
            })?;
            checks = Some(summarize_checks(runs));
            continue;
        }
        let id = ALIASES
            .iter()
            .find(|(alias, _)| alias == key)
            .map_or(key.as_str(), |(_, id)| id);
        match scalar_text(value) {
            Some(text) => {
                values.insert(id.to_owned(), text);
            }
            None if value.is_null() => {}
            None => bail!(
                "Invalid state file {path}: {key} must be a string, number or boolean (or null for unknown)"
            ),
        }
    }
    Ok((values, checks))
}

/// The blockers the state shows, from the values the note prints. `None` when it shows none
/// but a state field is unknown: then nothing can be said.
fn visible_blocker(
    value: &dyn Fn(&str) -> Option<String>,
    checks: Option<&CheckSummary>,
    draft: Option<bool>,
) -> Option<String> {
    let mut blockers = Vec::new();
    let upper = |id: &str| value(id).map(|v| v.to_uppercase());
    let mergeable = upper("mergeable");
    let merge_state = upper("merge_state");
    let review = upper("review_decision");
    let threads = value("unresolved_review_threads").and_then(|v| v.parse::<usize>().ok());
    if mergeable.as_deref() == Some("CONFLICTING") || merge_state.as_deref() == Some("DIRTY") {
        blockers.push("merge conflicts with the base branch".to_owned());
    }
    if draft == Some(true) || merge_state.as_deref() == Some("DRAFT") {
        blockers.push("the pull request is a draft".into());
    }
    if merge_state.as_deref() == Some("BEHIND") {
        blockers.push("the branch is behind its base".into());
    }
    if let Some(checks) = checks {
        if checks.failed > 0 {
            let mut names: Vec<&str> = checks.failing.iter().map(String::as_str).take(3).collect();
            if checks.failing.len() > names.len() {
                names.push("…");
            }
            blockers.push(format!(
                "{} ({})",
                plural(checks.failed, "failing check", "failing checks"),
                names.join(", ")
            ));
        }
        if checks.pending > 0 {
            blockers.push(plural(
                checks.pending,
                "check still running",
                "checks still running",
            ));
        }
    }
    match review.as_deref() {
        Some("CHANGES_REQUESTED") => blockers.push("changes requested in review".into()),
        Some("REVIEW_REQUIRED") => blockers.push("a required review is missing".into()),
        _ => {}
    }
    if let Some(count) = threads.filter(|count| *count > 0) {
        blockers.push(plural(
            count,
            "unresolved review thread",
            "unresolved review threads",
        ));
    }
    if blockers.is_empty() && merge_state.as_deref() == Some("BLOCKED") {
        blockers.push("merging is blocked by the base branch's rules".into());
    }
    if !blockers.is_empty() {
        return Some(blockers.join("; "));
    }
    let complete = mergeable.is_some()
        && merge_state.is_some()
        && review.is_some()
        && threads.is_some()
        && checks.is_some();
    complete.then(|| "none".to_owned())
}

/// Render the note: the marker, the title, one line per field.
pub fn render_markdown(title: &str, marker: &str, fields: &[HandoffField]) -> String {
    let mut out = format!("{marker}\n## {title}\n\n");
    for field in fields {
        // A label without a colon ("Selected publish tag") gets one before its value.
        let separator = if field.label.ends_with(':') { "" } else { ":" };
        out.push_str(&format!(
            "- {}{separator} {}\n",
            field.label,
            one_line(&field.value)
        ));
    }
    out
}

impl Context {
    /// Build the handoff note for `request`, reading the pull request's state from GitHub when
    /// `request.pr` is set and the read-only lookup is available (a token, a github.com
    /// repository, `github_lookup` not `off`).
    pub fn handoff(&self, request: &HandoffRequest) -> Result<Handoff> {
        let git = Git::new(&self.cwd);
        let forge = request.pr.map(|number| {
            match crate::pulls::Lookup::from_environment(&git, &self.github_lookup_mode()) {
                Some(lookup) => read_forge_state(lookup.api(), number),
                None => ForgeState {
                    notes: vec![format!(
                        "No GitHub lookup for pull request #{number}: it needs a github.com \
                         repository, a token (GITHUB_TOKEN, GH_TOKEN or `gh auth token`) and \
                         github_lookup not \"off\". State fields come from --state-file or \
                         --field, or are unknown."
                    )],
                    ..ForgeState::default()
                },
            }
        });
        self.handoff_with(request, forge)
    }

    /// [`Context::handoff`] with the pull request's state already read (or `None`).
    pub fn handoff_with(
        &self,
        request: &HandoffRequest,
        forge: Option<ForgeState>,
    ) -> Result<Handoff> {
        let config = HandoffConfig::from_raw(self.config.raw.get("handoff"))?;
        let git = Git::new(&self.cwd);
        let forge = forge.unwrap_or_default();
        let mut notes = forge.notes.clone();

        // The range: --base, or the pull request's base branch.
        let resolves = |rev: &str| {
            git.run(&[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{rev}^{{commit}}"),
            ])
            .is_ok()
        };
        let base = match (&request.base, &forge.base_ref) {
            (Some(base), _) => base.clone(),
            (None, Some(branch)) => [format!("origin/{branch}"), branch.clone()]
                .into_iter()
                .find(|rev| resolves(rev))
                .with_context(|| {
                    format!(
                        "The pull request's base branch {branch:?} is not in this checkout \
                         (neither origin/{branch} nor {branch}); fetch it or provide --base"
                    )
                })?,
            (None, None) => bail!(
                "Provide --base (or a marker mode): without the GitHub lookup the pull \
                 request's base branch is not known"
            ),
        };
        let head = request.head.clone();

        // Change fields: Verlato's own evidence, no model. The fragments that shape the draft
        // are the ones the range adds or changes, read at `head`: a fragment that is only in
        // the checkout, or that an earlier range added, is not part of this change.
        let fragments = fragments_in_range(
            &git,
            &base,
            &head,
            &self.config.changelog.fragments.directory,
        );
        let committed = fragments_at(&git, &head, &fragments)?;
        let document = self.build_draft_with_fragments(
            &base,
            &head,
            "Unreleased",
            false,
            false,
            None,
            Some(&committed),
        )?;
        let visible = visible_items(&document);
        let changesets: Vec<HandoffChangeset> = visible
            .iter()
            .map(|item| HandoffChangeset {
                id: item.id.clone(),
                title: item.title.clone(),
                summary: item.summary.clone(),
                kind: item.kind.clone(),
                semver: item.semver.clone(),
                pr_number: item.pr_number,
                breaking: item.kind == "breaking" || item.semver == "major",
            })
            .collect();
        let files: Vec<String> = document
            .sections
            .iter()
            .flat_map(|section| section.items.iter())
            .flat_map(|item| item.files.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let rab = match git.run(&["show", &format!("{head}:rab.yml")]) {
            Ok(source) => Some(rab_packages(&source)?),
            Err(_) => None,
        };
        let touched = match &rab {
            Some(packages) => rab_touched(packages, &files)?,
            None => Vec::new(),
        };
        let (packages, packages_source): (Vec<String>, &'static str) = match &rab {
            Some(_) => (touched.iter().map(|p| p.name.clone()).collect(), "rab"),
            None => (manifest_packages(&git, &head, &files), "manifests"),
        };

        let mut derived: IndexMap<&str, Sourced> = IndexMap::new();
        let mut counts: IndexMap<&str, usize> = IndexMap::new();
        for section in document.sections.iter().filter(|s| !s.hidden) {
            let count = section.items.iter().filter(|i| !i.hidden).count();
            if count > 0 {
                counts.insert(&section.title, count);
            }
        }
        let by_section: Vec<String> = counts
            .iter()
            .map(|(title, count)| format!("{count} {}", title.to_lowercase()))
            .collect();
        derived.insert(
            "changesets",
            (
                match changesets.len() {
                    0 => "0".to_owned(),
                    count => format!("{count} ({})", by_section.join(", ")),
                },
                "verlato",
            ),
        );
        let summary = match visible.as_slice() {
            [] => "No release-note changes in the range.".to_owned(),
            items => {
                let mut lines: Vec<String> = items
                    .iter()
                    .take(2)
                    .map(|i| lead_sentence(&i.summary))
                    .collect();
                if items.len() > 2 {
                    lines.push(format!("(+{} more)", items.len() - 2));
                }
                lines.join(" ")
            }
        };
        derived.insert("summary", (summary, "verlato"));
        let breaking: Vec<&HandoffChangeset> = changesets.iter().filter(|c| c.breaking).collect();
        derived.insert(
            "breaking",
            (
                match breaking.as_slice() {
                    [] => "none".to_owned(),
                    items => format!(
                        "{}: {}",
                        items.len(),
                        items
                            .iter()
                            .map(|c| one_line(&c.title))
                            .collect::<Vec<_>>()
                            .join("; ")
                    ),
                },
                "verlato",
            ),
        );
        let list = |items: &[String]| match items {
            [] => "none".to_owned(),
            items => items.join(", "),
        };
        derived.insert("packages", (list(&packages), packages_source));
        derived.insert("fragments", (list(&fragments), "git"));
        if rab.is_some() {
            // The tag and registry a release of the touched packages would have.
            let per_package =
                |value: &dyn Fn(&RabPackage) -> Option<String>| match touched.as_slice() {
                    [] => Some("none (no release package touched)".to_owned()),
                    [only] => value(only),
                    many => many
                        .iter()
                        .map(|p| value(p).map(|v| format!("{}: {v}", p.name)))
                        .collect::<Option<Vec<_>>>()
                        .map(|parts| parts.join(", ")),
                };
            if let Some(tag) = per_package(&|p| p.tag.clone()) {
                derived.insert("publish_tag", (tag, "rab"));
            }
            if let Some(target) = per_package(&|p| p.registry.clone()) {
                derived.insert("publish_target", (target, "rab"));
            }
        }

        // State fields: the lookup, or the range's own head when no pull request is named.
        let mut checks = forge.checks.clone();
        let mut state: IndexMap<&str, Sourced> = IndexMap::new();
        let mut put = |id: &'static str, value: Option<String>| {
            if let Some(value) = value {
                state.insert(id, (value, "github"));
            }
        };
        put("head_sha", forge.head_sha.clone());
        put("mergeable", forge.mergeable.clone());
        put("merge_state", forge.merge_state.clone());
        put("review_decision", forge.review_decision.clone());
        put(
            "unresolved_review_threads",
            forge.unresolved_threads.map(|n| n.to_string()),
        );
        let local_head = git
            .run(&["rev-parse", "--verify", &format!("{head}^{{commit}}")])
            .ok()
            .map(|sha| sha.trim().to_owned());
        if let (Some(remote), Some(local)) = (&forge.head_sha, &local_head) {
            if remote != local {
                notes.push(format!(
                    "{head} is {}, not the pull request's head {}: the change fields describe \
                     the local range. Check out the pull request's head (or pass --head) to \
                     describe exactly what it holds.",
                    &local[..local.len().min(12)],
                    &remote[..remote.len().min(12)]
                ));
            }
        }
        if request.pr.is_none() {
            // A range's head is what git says it is. With --pr the checkout may be the merge
            // commit, so the head SHA comes from the forge or the caller only.
            if let Some(sha) = &local_head {
                state.insert("head_sha", (sha.clone(), "git"));
            }
        }

        // The caller's values win: flags, then the state file, then `handoff.values`.
        let mut given: IndexMap<String, Sourced> = IndexMap::new();
        for (id, value) in &config.values {
            given.insert(id.clone(), (value.clone(), "config"));
        }
        if let Some(path) = &request.state_file {
            let (values, file_checks) = read_state_file(path)?;
            for (id, value) in values {
                given.insert(id, (value, "state-file"));
            }
            if file_checks.is_some() {
                checks = file_checks;
            }
        }
        for (id, value) in &request.fields {
            let id = ALIASES
                .iter()
                .find(|(alias, _)| alias == id)
                .map_or(id.as_str(), |(_, id)| id);
            let value = value.trim();
            if id.is_empty() || value.is_empty() {
                bail!("--field needs id=value, got {id:?}={value:?}");
            }
            given.insert(id.to_owned(), (value.to_owned(), "flag"));
        }
        let lookup = |id: &str| -> Option<Sourced> {
            given
                .get(id)
                .or_else(|| state.get(id))
                .or_else(|| derived.get(id))
                .cloned()
                .filter(|(value, _)| !value.eq_ignore_ascii_case(UNKNOWN))
        };

        // The validation summary: the check runs that were read, and the author's own line.
        let validation = {
            let author = request
                .validation
                .as_deref()
                .map(one_line)
                .filter(|v| !v.is_empty());
            match (&checks, author) {
                (Some(checks), Some(author)) => Some((
                    format!("{}; author: {author}", checks_line(checks)),
                    "derived",
                )),
                (Some(checks), None) => Some((checks_line(checks), "derived")),
                (None, Some(author)) => {
                    Some((format!("check runs not read; author: {author}"), "flag"))
                }
                (None, None) => None,
            }
        };
        let blocker = visible_blocker(
            &|id| lookup(id).map(|(value, _)| value),
            checks.as_ref(),
            forge.draft,
        )
        .map(|value| (value, "derived"));

        let fields: Vec<HandoffField> = config
            .fields
            .iter()
            .map(|spec| {
                let found = lookup(&spec.id).or_else(|| match spec.id.as_str() {
                    "validation_summary" => validation.clone(),
                    "remaining_blocker" => blocker.clone(),
                    _ => None,
                });
                HandoffField {
                    field: spec.id.clone(),
                    label: spec.label.clone(),
                    value: found
                        .as_ref()
                        .map_or_else(|| UNKNOWN.to_owned(), |(value, _)| one_line(value)),
                    source: found.as_ref().map(|(_, source)| (*source).to_owned()),
                    required: spec.required,
                    unknown: found.is_none(),
                }
            })
            .collect();
        let unknown_required: Vec<String> = fields
            .iter()
            .filter(|f| f.required && f.unknown)
            .map(|f| f.field.clone())
            .collect();
        if request.pr.is_none() && fields.iter().any(|f| f.unknown) {
            notes.push(
                "No pull request was named (--pr): its state comes from --state-file or \
                 --field, or is unknown."
                    .into(),
            );
        }
        let head_sha = lookup("head_sha").map_or_else(|| UNKNOWN.to_owned(), |(value, _)| value);
        let marker = format!("{MARKER_PREFIX}{} -->", one_line(&head_sha));
        let markdown = render_markdown(&config.title, &marker, &fields);
        Ok(Handoff {
            schema: SCHEMA,
            title: config.title,
            base_ref: base,
            head_ref: head,
            pr: request.pr,
            marker,
            fields,
            unknown_required,
            changesets,
            packages,
            fragments,
            checks,
            notes,
            markdown,
        })
    }
}

/// The handoff as its JSON document.
pub fn to_json(handoff: &Handoff) -> Value {
    serde_json::to_value(handoff).unwrap_or_else(|_| json!({}))
}

/// `id=value` of a `--field` flag.
pub fn parse_field_flag(raw: &str) -> Result<(String, String)> {
    let (id, value) = raw
        .split_once('=')
        .with_context(|| format!("--field needs id=value, got {raw:?}"))?;
    Ok((id.trim().to_owned(), value.trim().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_fields_satisfy_the_readiness_labels() {
        // rs-rich-cli's `.github/release-readiness.json` `handoffRequiredText`.
        let required = [
            "Head SHA:",
            "Mergeable:",
            "Merge state:",
            "Review decision:",
            "Selected publish tag",
            "Publish target:",
            "Unresolved review threads:",
            "Validation summary:",
            "Remaining visible blocker:",
        ];
        let config = HandoffConfig::from_raw(None).unwrap();
        let fields: Vec<HandoffField> = config
            .fields
            .iter()
            .map(|spec| HandoffField {
                field: spec.id.clone(),
                label: spec.label.clone(),
                value: UNKNOWN.into(),
                source: None,
                required: spec.required,
                unknown: true,
            })
            .collect();
        let note = render_markdown(&config.title, "<!-- verlato-handoff:unknown -->", &fields);
        for label in required {
            assert!(note.contains(label), "{label}");
            // Each of them is required by --check.
            assert!(config.fields.iter().any(|f| f.label == label && f.required));
        }
        assert!(note.starts_with("<!-- verlato-handoff:unknown -->\n## Release handoff\n\n"));
        assert!(note.contains("- Selected publish tag: unknown\n- Publish target: unknown\n"));
    }

    #[test]
    fn config_errors_are_explained() {
        let error = |raw: Value| HandoffConfig::from_raw(Some(&raw)).unwrap_err().to_string();
        assert!(error(json!([])).contains("expected an object"));
        assert!(error(json!({"field": []})).contains("unknown key \"field\""));
        assert!(error(json!({"fields": []})).contains("non-empty list"));
        assert!(error(json!({"fields": [{"label": "X:"}]})).contains("needs \"field\""));
        assert!(error(json!({"fields": [{"field": "a", "value": 1}]}))
            .contains("unknown key \"value\""));
        assert!(error(json!({"labels": {"nope": "X:"}})).contains("not in fields"));
        assert!(error(json!({"values": {"owner": []}})).contains("string, number or boolean"));
        let config = HandoffConfig::from_raw(Some(&json!({
            "labels": {"publish_tag": "Tag:"},
            "values": {"publish_target": "npm", "attempt": 2},
        })))
        .unwrap();
        assert_eq!(config.fields.len(), DEFAULT_FIELDS.len());
        assert_eq!(default_spec("publish_tag").label, "Selected publish tag");
        assert!(config.fields.iter().any(|f| f.label == "Tag:"));
        assert_eq!(config.values["attempt"], "2");
    }

    #[test]
    fn check_runs_are_counted_as_read() {
        let run = |name: &str, status: &str, conclusion: Value| json!({"name": name, "status": status, "conclusion": conclusion});
        let checks = summarize_checks(&[
            run("a", "completed", json!("success")),
            run("b", "completed", json!("skipped")),
            run("c", "completed", json!("neutral")),
            run("z", "completed", json!("timed_out")),
            run("d", "completed", json!("cancelled")),
            run("e", "queued", Value::Null),
            run("f", "in_progress", Value::Null),
            // A completed run with a conclusion Verlato does not know did not pass.
            run("g", "completed", json!("something_new")),
        ]);
        assert_eq!(
            checks,
            CheckSummary {
                passed: 1,
                skipped: 2,
                failed: 3,
                pending: 2,
                failing: vec!["d".into(), "g".into(), "z".into()],
            }
        );
        assert_eq!(
            checks_line(&checks),
            "1 passed, 2 skipped, 3 failed, 2 pending"
        );
        assert_eq!(
            checks_line(&CheckSummary::default()),
            "no check runs on the head"
        );
    }

    #[test]
    fn only_a_newer_run_of_the_same_workflow_replaces_a_check() {
        let check = |id: u64, name: &str, suite: u64| json!({"id": id, "name": name, "check_suite": {"id": suite}});
        let workflow = |suite: u64, id: u64, event: &str, number: u64| {
            json!({"check_suite_id": suite, "workflow_id": id, "event": event,
                   "head_branch": "topic", "run_number": number})
        };
        let ids = |runs: Vec<Value>, workflows: &[Value]| -> Vec<u64> {
            latest_checks(runs, workflows)
                .iter()
                .map(|r| r["id"].as_u64().unwrap())
                .collect()
        };
        let two = || vec![check(2, "test", 20), check(1, "test", 10)];
        let same = [
            workflow(10, 7, "pull_request", 1),
            workflow(20, 7, "pull_request", 2),
        ];
        assert_eq!(ids(two(), &same), [2]);
        // The run's number decides, not when its job started or which id is higher.
        let mut late = two();
        late[0]["started_at"] = json!("2026-01-01T10:00:00Z");
        late[1]["started_at"] = json!("2026-01-01T10:00:09Z");
        assert_eq!(ids(late, &same), [2]);
        let mut waiting = two();
        waiting[0]["started_at"] = json!("2026-01-01T10:00:00Z");
        waiting[1]["started_at"] = Value::Null;
        assert_eq!(ids(waiting, &same), [2]);
        // Another workflow, another event, or an unknown workflow: both are kept.
        let other = [
            workflow(10, 7, "pull_request", 1),
            workflow(20, 8, "pull_request", 2),
        ];
        assert_eq!(ids(two(), &other), [2, 1]);
        let push = [
            workflow(10, 7, "push", 1),
            workflow(20, 7, "pull_request", 2),
        ];
        assert_eq!(ids(two(), &push), [2, 1]);
        assert_eq!(ids(two(), &same[..1]), [2, 1]);
        // Two jobs of one run may share a name.
        let one_run = vec![check(1, "test", 10), check(2, "test", 10)];
        assert_eq!(ids(one_run, &same), [1, 2]);
        // A check the newer run has not reached leaves the older one's result.
        let unreached = vec![check(1, "test", 10), check(2, "lint", 20)];
        assert_eq!(ids(unreached, &same), [1, 2]);
    }

    #[test]
    fn the_job_that_writes_the_note_is_not_counted() {
        let check = |name: &str, run: u64, status: &str| {
            json!({"name": name, "status": status,
                   "details_url": format!("https://github.com/o/r/actions/runs/{run}/job/9")})
        };
        let own = OwnJob {
            run_id: "77".into(),
            job: "note".into(),
        };
        let left = |mut runs: Vec<Value>| -> (bool, Vec<String>) {
            let clear = without_own_job(&mut runs, &own);
            let names = runs.iter().map(|r| r["name"].as_str().unwrap().to_owned());
            (clear, names.collect())
        };
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        // Only this run's job in progress goes: not its finished or queued jobs, nor another
        // run's, also when that run's id starts with this one's.
        assert_eq!(
            left(vec![
                check("Draft the note", 77, "in_progress"),
                check("lint", 77, "completed"),
                check("later", 77, "queued"),
                check("rust", 778, "in_progress"),
            ]),
            (true, names(&["lint", "later", "rust"]))
        );
        // Two in progress: the one named like the job's id.
        assert_eq!(
            left(vec![
                check("lint", 77, "in_progress"),
                check("note", 77, "in_progress"),
            ]),
            (true, names(&["lint"]))
        );
        // Not clear which one: all are kept.
        assert_eq!(
            left(vec![
                check("lint", 77, "in_progress"),
                check("Draft the note", 77, "in_progress"),
            ]),
            (false, names(&["lint", "Draft the note"]))
        );
        // The run's checks are on another commit.
        assert_eq!(
            left(vec![check("rust", 5, "in_progress")]),
            (true, names(&["rust"]))
        );
    }

    #[test]
    fn the_summary_takes_an_entrys_first_sentence() {
        for (entry, expected) in [
            ("One thing. Another.", "One thing."),
            ("No full stop", "No full stop"),
            (
                "**The `a. B` flow** works.\nIt posts nothing.",
                "**The `a. B` flow** works.",
            ),
            ("**Done.** And more.", "**Done.**"),
            (
                "Version 1.2 reads e.g. TOML. Then.",
                "Version 1.2 reads e.g. TOML.",
            ),
            ("Reads rab.yml v. two. Then.", "Reads rab.yml v. two."),
        ] {
            assert_eq!(lead_sentence(entry), expected);
        }
    }

    #[test]
    fn blockers_come_from_what_was_read() {
        let blocker = |values: &[(&str, &str)], checks: Option<CheckSummary>| {
            let value = |id: &str| {
                values
                    .iter()
                    .find(|(key, _)| *key == id)
                    .map(|(_, v)| (*v).to_owned())
            };
            visible_blocker(&value, checks.as_ref(), None)
        };
        let clean = [
            ("mergeable", "MERGEABLE"),
            ("merge_state", "CLEAN"),
            ("review_decision", "APPROVED"),
            ("unresolved_review_threads", "0"),
        ];
        assert_eq!(
            blocker(&clean, Some(CheckSummary::default())).as_deref(),
            Some("none")
        );
        // Nothing visible, but the checks were not read: unknown, not "none".
        assert_eq!(blocker(&clean, None), None);
        assert_eq!(blocker(&clean[..3], Some(CheckSummary::default())), None);
        // A blocker that was read is reported whatever else is unknown.
        assert_eq!(
            blocker(&[("mergeable", "CONFLICTING")], None).as_deref(),
            Some("merge conflicts with the base branch")
        );
        assert_eq!(
            blocker(
                &[("merge_state", "blocked"), ("review_decision", "approved")],
                None
            )
            .as_deref(),
            Some("merging is blocked by the base branch's rules")
        );
        let failing = CheckSummary {
            failed: 4,
            failing: vec!["a".into(), "b".into(), "c".into(), "d".into()],
            ..CheckSummary::default()
        };
        assert_eq!(
            blocker(&[("merge_state", "BEHIND")], Some(failing)).as_deref(),
            Some("the branch is behind its base; 4 failing checks (a, b, c, …)")
        );
    }

    #[test]
    fn rab_packages_give_the_tag_and_target() {
        let packages = rab_packages(
            "release:\n  branch: main\npackages:\n  - name: cli\n    registry: crates\n    version: \"1.2.0\"\n    tag: \"v{version}\"\n    paths: [\"crates/**\", \"Cargo.toml\"]\n  - name: site\n    version: 3\n    paths:\n      - \"docs/*.md\"\n",
        )
        .unwrap();
        assert_eq!(packages[0].tag.as_deref(), Some("v1.2.0"));
        assert_eq!(packages[0].registry.as_deref(), Some("crates"));
        // rab's default tag format.
        assert_eq!(packages[1].tag.as_deref(), Some("site-v3"));
        assert_eq!(packages[1].registry, None);
        let touched = |files: &[&str]| -> Vec<String> {
            let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
            rab_touched(&packages, &files)
                .unwrap()
                .iter()
                .map(|p| p.name.clone())
                .collect()
        };
        assert_eq!(touched(&["crates/a/src/lib.rs", "README.md"]), ["cli"]);
        assert_eq!(touched(&["docs/index.md", "Cargo.toml"]), ["cli", "site"]);
        // `*` does not cross a directory.
        assert!(touched(&["docs/guide/cli.md", "LICENSE"]).is_empty());
        assert!(rab_packages("sites: []\n").unwrap().is_empty());
    }

    #[test]
    fn a_fragment_directory_is_named_as_git_names_paths() {
        for (configured, relative) in [
            ("changelog.d", "changelog.d"),
            ("./changelog.d", "changelog.d"),
            ("changelog.d/", "changelog.d"),
            ("./docs//notes/./", "docs/notes"),
            (".\\changes", "changes"),
            (".", ""),
            ("./", ""),
        ] {
            assert_eq!(repository_relative(configured), relative, "{configured}");
        }
    }

    #[test]
    fn a_rab_package_without_paths_ships_its_manifest_directory() {
        // rab's `Package.shipped`: `paths`, else the manifest's directory.
        let packages = rab_packages(
            "packages:\n  - name: nested\n    manifest: crates/demo/Cargo.toml\n    version: \"1.0.0\"\n  - name: emptied\n    manifest: site/package.json\n    version: \"1.0.0\"\n    paths: []\n  - name: root\n    manifest: pyproject.toml\n    version: \"1.0.0\"\n  - name: listed\n    manifest: tools/Cargo.toml\n    version: \"1.0.0\"\n    paths: [\"docs/**\"]\n  - name: nowhere\n    version: \"1.0.0\"\n",
        )
        .unwrap();
        let paths: Vec<&[String]> = packages.iter().map(|p| p.paths.as_slice()).collect();
        assert_eq!(paths[0], ["crates/demo/**"]);
        assert_eq!(paths[1], ["site/**"]);
        assert_eq!(paths[2], ["**"]);
        // Given paths are kept as they are: the manifest's directory is not added.
        assert_eq!(paths[3], ["docs/**"]);
        // No paths and no manifest: nothing to fall back to.
        assert!(paths[4].is_empty());
        let touched = |files: &[&str]| -> Vec<String> {
            let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
            rab_touched(&packages, &files)
                .unwrap()
                .iter()
                .map(|p| p.name.clone())
                .collect()
        };
        assert_eq!(touched(&["crates/demo/src/lib.rs"]), ["nested", "root"]);
        assert_eq!(touched(&["site/src/app/main.ts"]), ["emptied", "root"]);
        assert_eq!(touched(&["tools/src/main.rs"]), ["root"]);
        assert_eq!(touched(&["README.md"]), ["root"]);
    }

    #[test]
    fn manifests_name_their_packages() {
        assert_eq!(
            manifest_name(
                "Cargo.toml",
                "[workspace]\nname = \"no\"\n[package]\nname = \"demo\"\n"
            )
            .as_deref(),
            Some("demo")
        );
        assert_eq!(
            manifest_name("pyproject.toml", "[project]\nname = 'demo-py'\n").as_deref(),
            Some("demo-py")
        );
        assert_eq!(
            manifest_name("package.json", "{\"name\": \"@o/demo\"}").as_deref(),
            Some("@o/demo")
        );
        assert_eq!(
            manifest_name("Cargo.toml", "[workspace]\nmembers = []\n"),
            None
        );
    }
}
