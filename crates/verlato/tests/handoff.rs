//! `verlato handoff` end to end: the executable, a throwaway repository and a fake GitHub API
//! on localhost. Nothing here talks to the real GitHub API, and the fake records every request
//! so the tests can show the command only reads.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

/// The labels rs-rich-cli's release-readiness check requires (`handoffRequiredText`).
const REQUIRED_LABELS: &[&str] = &[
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

struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    /// `main` with one release package, and a `topic` branch (checked out) that fixes it and
    /// adds a fragment in rs-rich-cli's format.
    fn new() -> Self {
        let repo = Repo {
            dir: tempfile::tempdir().unwrap(),
        };
        repo.git(&["init", "-q", "-b", "main"]);
        // Text-patch evidence: the tests need no parser bundle.
        repo.write("verlato.json", r#"{"diff_engine": "git"}"#);
        repo.write(
            "rab.yml",
            "packages:\n  - name: demo-cli\n    registry: crates\n    manifest: crates/demo/Cargo.toml\n    version: \"1.4.0\"\n    tag: \"v{version}\"\n    paths: [\"crates/**\", \"Cargo.toml\"]\n  - name: demo-docs\n    registry: github\n    version: \"1.4.0\"\n    paths: [\"docs/**\"]\n",
        );
        repo.write(
            "crates/demo/Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"1.4.0\"\n",
        );
        repo.write("crates/demo/src/lib.rs", "pub fn export() -> u8 { 1 }\n");
        repo.commit("chore: start");
        repo.git(&["checkout", "-q", "-b", "topic"]);
        repo.write("crates/demo/src/lib.rs", "pub fn export() -> u8 { 2 }\n");
        repo.commit("fix: export an empty board");
        repo.write(
            "changelog.d/2026-12-01-empty-board-export.md",
            "### Fixed\n\n- Empty boards export a header row.\n- Exports keep the board's column order.\n",
        );
        repo.commit("docs: release note for the export fix");
        repo
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(self.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "T")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "T")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    /// Run `verlato` in the repository with a clean environment: no token, no GitHub CLI
    /// sign-in, no ambient Verlato settings, plus `env`.
    fn verlato(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let gh_config = self.path().join(".no-gh-config");
        let mut command = Command::new(env!("CARGO_BIN_EXE_verlato"));
        command.args(args).current_dir(self.path());
        for (name, _) in std::env::vars() {
            if name.starts_with("VERLATO_")
                || name.starts_with("GH_")
                || name.starts_with("GITHUB_")
                || name.to_lowercase().ends_with("_proxy")
            {
                command.env_remove(name);
            }
        }
        command
            .env("GH_CONFIG_DIR", gh_config)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("NO_PROXY", "127.0.0.1,localhost");
        for (name, value) in env {
            command.env(name, value);
        }
        command.output().unwrap()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A recorded forge: canned answers by method and path, and the requests it saw.
struct Forge {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Forge {
    /// Several routes for one method and path answer its requests in order; the last repeats.
    fn serve(routes: Vec<(&'static str, String, String)>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            length = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                let mut words = request_line.split_whitespace();
                let method = words.next().unwrap_or("").to_owned();
                let target = words.next().unwrap_or("");
                let path = target.split('?').next().unwrap_or("").to_owned();
                let request = format!("{method} {path}");
                let earlier = {
                    let mut seen = seen.lock().unwrap();
                    let earlier = seen.iter().filter(|r| **r == request).count();
                    seen.push(request);
                    earlier
                };
                let (status, answer) = routes
                    .iter()
                    .filter(|(m, p, _)| *m == method && *p == path)
                    .take(earlier + 1)
                    .last()
                    .map(|(_, _, body)| (200, body.clone()))
                    .unwrap_or((404, "{\"message\": \"Not Found\"}".into()));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        Forge { url, requests }
    }

    /// Pull request 7 of `o/r` at `head`, as GitHub's REST and GraphQL APIs answer.
    fn pull_request(
        head: &str,
        mergeable_state: &str,
        decision: Value,
        threads_resolved: &[bool],
        checks: Value,
    ) -> Self {
        Self::pull_request_with(
            head,
            mergeable_state,
            decision,
            threads_resolved,
            checks,
            vec![],
        )
    }

    /// The same, with more answers.
    fn pull_request_with(
        head: &str,
        mergeable_state: &str,
        decision: Value,
        threads_resolved: &[bool],
        checks: Value,
        extra: Vec<(&'static str, String, String)>,
    ) -> Self {
        let pr = json!({
            "number": 7,
            "title": "Export an empty board",
            "draft": false,
            "mergeable": mergeable_state != "dirty",
            "mergeable_state": mergeable_state,
            "head": {"ref": "topic", "sha": head},
            "base": {"ref": "main", "sha": "0".repeat(40)},
        });
        let threads: Vec<Value> = threads_resolved
            .iter()
            .map(|resolved| json!({"isResolved": resolved}))
            .collect();
        let review = json!({"data": {"repository": {"pullRequest": {
            "reviewDecision": decision,
            "reviewThreads": {"nodes": threads, "pageInfo": {"hasNextPage": false, "endCursor": null}},
        }}}});
        let runs = checks.as_array().unwrap().len();
        let mut routes = vec![
            ("GET", "/repos/o/r/pulls/7".into(), pr.to_string()),
            ("POST", "/graphql".into(), review.to_string()),
            (
                "GET",
                format!("/repos/o/r/commits/{head}/check-runs"),
                json!({"total_count": runs, "check_runs": checks}).to_string(),
            ),
        ];
        routes.extend(extra);
        Forge::serve(routes)
    }

    fn env(&self) -> Vec<(&str, &str)> {
        vec![
            ("VERLATO_GITHUB_REPO", "o/r"),
            ("VERLATO_GITHUB_API_URL", &self.url),
            ("GITHUB_TOKEN", "test-token"),
        ]
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn run(name: &str, conclusion: &str) -> Value {
    json!({"name": name, "status": "completed", "conclusion": conclusion})
}

fn line<'a>(note: &'a str, label: &str) -> &'a str {
    note.lines()
        .find(|l| l.starts_with(&format!("- {label}")))
        .unwrap_or_else(|| panic!("no {label:?} line in:\n{note}"))
}

#[test]
fn a_clean_pull_request() {
    let repo = Repo::new();
    let head = repo.head();
    let forge = Forge::pull_request(
        &head,
        "clean",
        json!("APPROVED"),
        &[true, true],
        json!([
            run("rust", "success"),
            run("python", "success"),
            run("docs", "skipped")
        ]),
    );
    // No --base: the range starts at the pull request's base branch.
    let output = repo.verlato(&["handoff", "--pr", "7", "--check"], &forge.env());
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{note}\n{}", stderr(&output));
    assert_eq!(
        note.lines().next(),
        Some(format!("<!-- verlato-handoff:{head} -->").as_str())
    );
    for label in REQUIRED_LABELS {
        assert!(note.contains(label), "missing {label:?} in:\n{note}");
    }
    assert_eq!(line(&note, "Head SHA:"), format!("- Head SHA: {head}"));
    assert_eq!(line(&note, "Mergeable:"), "- Mergeable: MERGEABLE");
    assert_eq!(line(&note, "Merge state:"), "- Merge state: CLEAN");
    assert_eq!(
        line(&note, "Review decision:"),
        "- Review decision: APPROVED"
    );
    assert_eq!(
        line(&note, "Unresolved review threads:"),
        "- Unresolved review threads: 0"
    );
    assert_eq!(
        line(&note, "Validation summary:"),
        "- Validation summary: 2 passed, 1 skipped, 0 failed"
    );
    assert_eq!(
        line(&note, "Remaining visible blocker:"),
        "- Remaining visible blocker: none"
    );
    // Change fields, from Verlato's own evidence: the touched release package (rab.yml), its
    // tag and registry, and the fragment the range adds, one entry per list item.
    assert_eq!(
        line(&note, "Packages touched:"),
        "- Packages touched: demo-cli"
    );
    assert_eq!(
        line(&note, "Selected publish tag"),
        "- Selected publish tag: v1.4.0"
    );
    assert_eq!(line(&note, "Publish target:"), "- Publish target: crates");
    assert_eq!(
        line(&note, "Changelog fragments:"),
        "- Changelog fragments: changelog.d/2026-12-01-empty-board-export.md"
    );
    assert_eq!(line(&note, "Breaking changes:"), "- Breaking changes: none");
    assert!(
        line(&note, "Summary:").contains("Empty boards export a header row."),
        "{note}"
    );
    assert!(!note.contains("###"), "{note}");

    assert_eq!(stderr(&output), "");

    // Core only reads: two GETs and the review query, nothing else.
    let mut requests = forge.requests();
    requests.sort();
    assert_eq!(
        requests,
        [
            format!("GET /repos/o/r/commits/{head}/check-runs"),
            "GET /repos/o/r/pulls/7".to_owned(),
            "POST /graphql".to_owned(),
        ]
    );

    // The same inputs give the same note, and the JSON document carries it with its fields.
    let again = repo.verlato(&["handoff", "--pr", "7"], &forge.env());
    assert_eq!(stdout(&again), note);
    let output = repo.verlato(&["handoff", "--pr", "7", "--format", "json"], &forge.env());
    let document: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(document["schema"], "verlato.handoff.v1");
    assert_eq!(document["markdown"], note);
    assert_eq!(
        document["marker"],
        format!("<!-- verlato-handoff:{head} -->")
    );
    assert_eq!(document["pr"], 7);
    assert_eq!(document["base_ref"], "main");
    assert_eq!(document["unknown_required"], json!([]));
    assert_eq!(
        document["checks"],
        json!({"passed": 2, "skipped": 1, "failed": 0, "pending": 0, "failing": []})
    );
    let field = |id: &str| {
        document["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["field"] == id)
            .unwrap_or_else(|| panic!("no field {id}"))
            .clone()
    };
    assert_eq!(
        field("mergeable"),
        json!({"field": "mergeable", "label": "Mergeable:", "value": "MERGEABLE",
               "source": "github", "required": true, "unknown": false})
    );
    assert_eq!(field("publish_tag")["source"], "rab");
    assert_eq!(field("summary")["source"], "verlato");
    let titles: Vec<&str> = document["changesets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        [
            "fix: export an empty board",
            "Empty boards export a header row.",
            "Exports keep the board's column order.",
            "docs: release note for the export fix"
        ]
    );
    assert_eq!(
        line(&note, "Changesets:"),
        "- Changesets: 4 (3 fixed, 1 documentation)"
    );
}

#[test]
fn unresolved_review_threads_block() {
    let repo = Repo::new();
    let head = repo.head();
    let forge = Forge::pull_request(
        &head,
        "blocked",
        json!("CHANGES_REQUESTED"),
        &[true, false, false],
        json!([run("rust", "success")]),
    );
    let output = repo.verlato(&["handoff", "--pr", "7", "--check"], &forge.env());
    let note = stdout(&output);
    // Every field is known, so --check passes: it checks the note, not the pull request.
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(line(&note, "Merge state:"), "- Merge state: BLOCKED");
    assert_eq!(
        line(&note, "Review decision:"),
        "- Review decision: CHANGES_REQUESTED"
    );
    assert_eq!(
        line(&note, "Unresolved review threads:"),
        "- Unresolved review threads: 2"
    );
    assert_eq!(
        line(&note, "Remaining visible blocker:"),
        "- Remaining visible blocker: changes requested in review; 2 unresolved review threads"
    );
}

#[test]
fn a_failing_check_blocks() {
    let repo = Repo::new();
    let head = repo.head();
    let forge = Forge::pull_request(
        &head,
        "unstable",
        // No review is required on the base branch.
        Value::Null,
        &[],
        json!([
            run("rust", "success"),
            run("ci-ok", "failure"),
            {"name": "docs", "status": "in_progress", "conclusion": null},
        ]),
    );
    let output = repo.verlato(
        &[
            "handoff",
            "--pr",
            "7",
            "--validation",
            "cargo test passed locally",
        ],
        &forge.env(),
    );
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(line(&note, "Merge state:"), "- Merge state: UNSTABLE");
    assert_eq!(line(&note, "Review decision:"), "- Review decision: NONE");
    assert_eq!(
        line(&note, "Validation summary:"),
        "- Validation summary: 1 passed, 0 skipped, 1 failed, 1 pending; author: cargo test passed locally"
    );
    assert_eq!(
        line(&note, "Remaining visible blocker:"),
        "- Remaining visible blocker: 1 failing check (ci-ok); 1 check still running"
    );
}

/// A run that a newer run of its workflow cancelled leaves cancelled checks on the head. They
/// are not failures of the pull request.
#[test]
fn a_replaced_run_is_not_counted() {
    let repo = Repo::new();
    let head = repo.head();
    let check = |name: &str, suite: u64, started: &str, conclusion: &str| {
        json!({"name": name, "status": "completed", "conclusion": conclusion,
               "started_at": started, "check_suite": {"id": suite}})
    };
    let checks = json!([
        check("pr body", 11, "2026-12-23T22:57:22Z", "success"),
        check("pr body", 10, "2026-12-23T22:57:18Z", "cancelled"),
        check("rust", 12, "2026-12-23T22:57:18Z", "success"),
    ]);
    let workflows = json!({"total_count": 3, "workflow_runs": [
        {"workflow_id": 1, "event": "pull_request", "head_branch": "topic", "check_suite_id": 11, "run_number": 2},
        {"workflow_id": 1, "event": "pull_request", "head_branch": "topic", "check_suite_id": 10, "run_number": 1},
        {"workflow_id": 2, "event": "pull_request", "head_branch": "topic", "check_suite_id": 12, "run_number": 1},
    ]});
    let note = |extra: Vec<(&'static str, String, String)>| {
        let forge = Forge::pull_request_with(
            &head,
            "clean",
            json!("APPROVED"),
            &[],
            checks.clone(),
            extra,
        );
        let output = repo.verlato(&["handoff", "--pr", "7"], &forge.env());
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        (stdout(&output), stderr(&output))
    };
    let (read, _) = note(vec![(
        "GET",
        "/repos/o/r/actions/runs".into(),
        workflows.to_string(),
    )]);
    assert_eq!(
        line(&read, "Validation summary:"),
        "- Validation summary: 2 passed, 0 skipped, 0 failed"
    );
    assert_eq!(
        line(&read, "Remaining visible blocker:"),
        "- Remaining visible blocker: none"
    );
    // Without the workflow runs nothing says the check was replaced: it is counted, and the
    // note's reader is told why.
    let (unread, said) = note(vec![]);
    assert_eq!(
        line(&unread, "Validation summary:"),
        "- Validation summary: 2 passed, 0 skipped, 1 failed"
    );
    assert!(said.contains("workflow runs could not be read"), "{said}");
}

/// In GitHub Actions the job that writes the note is itself a running check of the head. It does
/// not keep the note from saying that nothing blocks, and neither does its own replaced run.
#[test]
fn the_notes_own_job_is_not_a_blocker() {
    let repo = Repo::new();
    let head = repo.head();
    let url = |run: u64| format!("https://github.com/o/r/actions/runs/{run}/job/1");
    let forge = Forge::pull_request_with(
        &head,
        "clean",
        json!("APPROVED"),
        &[],
        json!([
            run("rust", "success"),
            {"name": "Draft the note", "status": "in_progress", "conclusion": null,
             "details_url": url(77), "check_suite": {"id": 11}},
            {"name": "Draft the note", "status": "completed", "conclusion": "cancelled",
             "details_url": url(76), "check_suite": {"id": 10}},
        ]),
        vec![(
            "GET",
            "/repos/o/r/actions/runs".into(),
            json!({"workflow_runs": [
                {"workflow_id": 1, "event": "pull_request", "head_branch": "topic", "check_suite_id": 11, "run_number": 2},
                {"workflow_id": 1, "event": "pull_request", "head_branch": "topic", "check_suite_id": 10, "run_number": 1},
            ]})
            .to_string(),
        )],
    );
    let mut env = forge.env();
    let outside = stdout(&repo.verlato(&["handoff", "--pr", "7"], &env));
    assert_eq!(
        line(&outside, "Remaining visible blocker:"),
        "- Remaining visible blocker: 1 check still running"
    );
    env.extend([
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_RUN_ID", "77"),
        ("GITHUB_JOB", "note"),
    ]);
    let output = repo.verlato(&["handoff", "--pr", "7"], &env);
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        line(&note, "Validation summary:"),
        "- Validation summary: 1 passed, 0 skipped, 0 failed"
    );
    assert_eq!(
        line(&note, "Remaining visible blocker:"),
        "- Remaining visible blocker: none"
    );
}

#[test]
fn without_a_token_every_state_field_is_unknown() {
    let repo = Repo::new();
    let forge = Forge::pull_request(&repo.head(), "clean", json!("APPROVED"), &[], json!([]));
    // The repository and API are configured, but there is no token: no request is made.
    let env = [
        ("VERLATO_GITHUB_REPO", "o/r"),
        ("VERLATO_GITHUB_API_URL", forge.url.as_str()),
    ];
    let args = ["handoff", "--pr", "7", "--base", "main"];
    let output = repo.verlato(&args, &env);
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        note.lines().next(),
        Some("<!-- verlato-handoff:unknown -->")
    );
    for label in [
        "Head SHA:",
        "Mergeable:",
        "Merge state:",
        "Review decision:",
        "Unresolved review threads:",
        "Validation summary:",
        "Remaining visible blocker:",
    ] {
        assert_eq!(line(&note, label), format!("- {label} unknown"));
    }
    // The change fields need no forge.
    assert_eq!(
        line(&note, "Selected publish tag"),
        "- Selected publish tag: v1.4.0"
    );
    assert!(stderr(&output).contains("No GitHub lookup for pull request #7"));
    assert_eq!(forge.requests(), Vec::<String>::new());

    // --check prints the note and fails, naming the unknown required fields.
    let output = repo.verlato(&[&args[..], &["--check"]].concat(), &env);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), note);
    assert!(
        stderr(&output).contains(
            "required field(s) unknown: head_sha, mergeable, merge_state, review_decision, \
             unresolved_review_threads, validation_summary, remaining_blocker"
        ),
        "{}",
        stderr(&output)
    );

    // Without --base there is no range either: the base branch is not known.
    let output = repo.verlato(&["handoff", "--pr", "7"], &env);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("Provide --base"),
        "{}",
        stderr(&output)
    );
    // github_lookup: "off" is the same as no token, even with one.
    let output = repo.verlato(
        &args,
        &[&forge.env()[..], &[("VERLATO_GITHUB_LOOKUP", "off")]].concat(),
    );
    assert_eq!(stdout(&output), note);
    assert_eq!(forge.requests(), Vec::<String>::new());
}

#[test]
fn a_failed_lookup_guesses_nothing() {
    let repo = Repo::new();
    let head = repo.head();
    // The REST API answers; the review query and the check runs do not (404).
    let pr = json!({"mergeable": null, "mergeable_state": "unknown",
                    "head": {"sha": head}, "base": {"ref": "main"}});
    let computed = json!({"mergeable": true, "mergeable_state": "clean",
                          "head": {"sha": head}, "base": {"ref": "main"}});
    // Four answers without a mergeability: the first request and every retry.
    let mut routes = vec![("GET", "/repos/o/r/pulls/7".to_owned(), pr.to_string()); 4];
    routes.push(("GET", "/repos/o/r/pulls/7".into(), computed.to_string()));
    let forge = Forge::serve(routes);
    let output = repo.verlato(&["handoff", "--pr", "7", "--check"], &forge.env());
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(1));
    // It gives up after a few tries.
    let asked = |r: &&String| *r == "GET /repos/o/r/pulls/7";
    assert_eq!(forge.requests().iter().filter(asked).count(), 4);
    assert_eq!(line(&note, "Head SHA:"), format!("- Head SHA: {head}"));
    // GitHub had not computed mergeability yet: unknown, not "MERGEABLE".
    for label in [
        "Mergeable:",
        "Merge state:",
        "Review decision:",
        "Unresolved review threads:",
        "Validation summary:",
        "Remaining visible blocker:",
    ] {
        assert_eq!(line(&note, label), format!("- {label} unknown"));
    }
    // The local head is not the pull request's: said, not hidden.
    repo.git(&["checkout", "-q", "main"]);
    let stale = repo.verlato(&["handoff", "--pr", "7", "--base", "main"], &forge.env());
    assert!(
        stderr(&stale).contains("not the pull request's head"),
        "{}",
        stderr(&stale)
    );
    assert_eq!(line(&stdout(&stale), "Changesets:"), "- Changesets: 0");
    let errors = stderr(&output);
    assert!(errors.contains("has not computed"), "{errors}");
    assert!(
        errors.contains("review threads could not be read"),
        "{errors}"
    );
    assert!(errors.contains("check runs could not be read"), "{errors}");
    assert!(!errors.contains("test-token"), "{errors}");
}

#[test]
fn a_mergeability_github_is_still_computing_is_asked_for_again() {
    let repo = Repo::new();
    let pr = |mergeable: Value, state: &str| {
        json!({"state": "open", "mergeable": mergeable, "mergeable_state": state,
               "head": {"sha": repo.head()}, "base": {"ref": "main"}})
        .to_string()
    };
    let path = "/repos/o/r/pulls/7";
    let forge = Forge::serve(vec![
        ("GET", path.into(), pr(Value::Null, "unknown")),
        ("GET", path.into(), pr(json!(true), "clean")),
    ]);
    let output = repo.verlato(&["handoff", "--pr", "7"], &forge.env());
    let note = stdout(&output);
    assert_eq!(line(&note, "Mergeable:"), "- Mergeable: MERGEABLE");
    assert_eq!(line(&note, "Merge state:"), "- Merge state: CLEAN");
    assert!(!stderr(&output).contains("has not computed"));
    let asked = |r: &&String| *r == "GET /repos/o/r/pulls/7";
    assert_eq!(forge.requests().iter().filter(asked).count(), 2);
}

#[test]
fn a_closed_pull_request_is_not_waited_for() {
    let repo = Repo::new();
    for (merged, how) in [(true, "merged"), (false, "closed")] {
        let pr = json!({"state": "closed", "merged": merged,
                        "mergeable": null, "mergeable_state": "unknown",
                        "head": {"sha": repo.head()}, "base": {"ref": "main"}});
        let forge = Forge::serve(vec![("GET", "/repos/o/r/pulls/7".into(), pr.to_string())]);
        let output = repo.verlato(&["handoff", "--pr", "7"], &forge.env());
        assert_eq!(line(&stdout(&output), "Mergeable:"), "- Mergeable: unknown");
        let errors = stderr(&output);
        assert!(
            errors.contains(&format!("Pull request #7 is already {how}")),
            "{errors}"
        );
        assert!(!errors.contains("run again"), "{errors}");
        let asked = |r: &&String| *r == "GET /repos/o/r/pulls/7";
        assert_eq!(forge.requests().iter().filter(asked).count(), 1);
    }
}

#[test]
fn the_caller_can_pass_the_state() {
    let repo = Repo::new();
    let head = repo.head();
    // What `gh pr view --json headRefOid,mergeable,mergeStateStatus,reviewDecision` prints,
    // plus the workflow's own counts.
    repo.write(
        ".git/state.json",
        &json!({
            "headRefOid": head,
            "mergeable": "MERGEABLE",
            "mergeStateStatus": "CLEAN",
            "reviewDecision": "REVIEW_REQUIRED",
            "unresolved_review_threads": 0,
            "checks": [
                {"name": "rust", "status": "COMPLETED", "conclusion": "SUCCESS"},
                {"name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED"},
            ],
        })
        .to_string(),
    );
    let args = [
        "handoff",
        "--base",
        "main",
        "--state-file",
        ".git/state.json",
        "--check",
    ];
    let output = repo.verlato(&args, &[]);
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(line(&note, "Head SHA:"), format!("- Head SHA: {head}"));
    assert_eq!(line(&note, "Merge state:"), "- Merge state: CLEAN");
    assert_eq!(
        line(&note, "Validation summary:"),
        "- Validation summary: 1 passed, 1 skipped, 0 failed"
    );
    assert_eq!(
        line(&note, "Remaining visible blocker:"),
        "- Remaining visible blocker: a required review is missing"
    );
    // Flags win over the file.
    let output = repo.verlato(
        &[
            &args[..],
            &[
                "--field",
                "review_decision=APPROVED",
                "--field",
                "publish_target=crates.io",
            ],
        ]
        .concat(),
        &[],
    );
    let note = stdout(&output);
    assert_eq!(
        line(&note, "Review decision:"),
        "- Review decision: APPROVED"
    );
    assert_eq!(
        line(&note, "Publish target:"),
        "- Publish target: crates.io"
    );
    assert_eq!(
        line(&note, "Remaining visible blocker:"),
        "- Remaining visible blocker: none"
    );

    // A plain range: the head is git's, the pull request's state is unknown.
    let output = repo.verlato(&["handoff", "--base", "main", "--format", "json"], &[]);
    let document: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        document["marker"],
        format!("<!-- verlato-handoff:{head} -->")
    );
    assert_eq!(
        document["unknown_required"],
        json!([
            "mergeable",
            "merge_state",
            "review_decision",
            "unresolved_review_threads",
            "validation_summary",
            "remaining_blocker"
        ])
    );
}

#[test]
fn the_fields_and_labels_are_configurable() {
    let repo = Repo::new();
    repo.write(
        "verlato.json",
        &json!({
            "diff_engine": "git",
            "handoff": {
                "title": "Ready to merge?",
                "fields": [
                    "head_sha",
                    {"field": "publish_target", "label": "Registry:"},
                    {"field": "owner", "label": "Release owner:", "required": true},
                    {"field": "mergeable", "required": false},
                ],
                "labels": {"head_sha": "Commit:"},
                "values": {"publish_target": "crates.io"},
            },
        })
        .to_string(),
    );
    let output = repo.verlato(&["handoff", "--base", "main", "--check"], &[]);
    let head = repo.head();
    assert_eq!(
        stdout(&output),
        format!(
            "<!-- verlato-handoff:{head} -->\n## Ready to merge?\n\n- Commit: {head}\n\
             - Registry: crates.io\n- Release owner: unknown\n- Mergeable: unknown\n"
        )
    );
    // Only the required unknown field fails the check.
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("required field(s) unknown: owner\n"));
    let output = repo.verlato(
        &[
            "handoff",
            "--base",
            "main",
            "--check",
            "--field",
            "owner=ada",
        ],
        &[],
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("- Release owner: ada\n"));

    repo.write(
        "verlato.json",
        r#"{"diff_engine": "git", "handoff": {"fields": ["head_sha", "head_sha"]}}"#,
    );
    let output = repo.verlato(&["handoff", "--base", "main"], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("listed twice"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_headed_fragment_reads_as_entries_in_a_draft() {
    let repo = Repo::new();
    let output = repo.verlato(&["draft", "preview", "--base", "main"], &[]);
    let notes = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // The heading names the section; each list item is an entry. No "### Fixed - …" line.
    assert!(
        notes.contains("- Empty boards export a header row."),
        "{notes}"
    );
    assert!(
        notes.contains("- Exports keep the board's column order."),
        "{notes}"
    );
    assert!(!notes.contains("### Fixed -"), "{notes}");
    let listed: Value =
        serde_json::from_str(&stdout(&repo.verlato(&["fragment", "list"], &[]))).unwrap();
    assert_eq!(
        listed,
        json!([
            {"path": "changelog.d/2026-12-01-empty-board-export.md", "section": "fixed",
             "pr": null, "commit": null, "breaking": false, "mode": "replace",
             "text": "Empty boards export a header row."},
            {"path": "changelog.d/2026-12-01-empty-board-export.md", "section": "fixed",
             "pr": null, "commit": null, "breaking": false, "mode": "replace",
             "text": "Exports keep the board's column order.", "entry": 1},
        ])
    );
}

/// The change fields describe the range as of `--head`: a fragment that is only in the
/// checkout (not committed in the range) is not in the summary, the changeset count or the
/// breaking changes, and the fragments are read at the head, not from the working directory.
#[test]
fn fragments_are_scoped_to_the_range_and_read_at_the_head() {
    let repo = Repo::new();
    let field = |document: &Value, id: &str| {
        document["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["field"] == id)
            .unwrap_or_else(|| panic!("no field {id}"))["value"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let handoff = |args: &[&str]| -> Value {
        let mut all = vec!["handoff", "--base", "main", "--format", "json"];
        all.extend_from_slice(args);
        let output = repo.verlato(&all, &[]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        serde_json::from_str(&stdout(&output)).unwrap()
    };
    let committed = handoff(&[]);
    assert_eq!(field(&committed, "breaking"), "none");

    // A fragment nobody committed, and an uncommitted edit of the one the range adds.
    repo.write(
        "changelog.d/2026-12-02-not-in-the-range.md",
        "---\nsection: removed\nbreaking: true\n---\nThe legacy exporter is gone.\n",
    );
    repo.write(
        "changelog.d/2026-12-01-empty-board-export.md",
        "### Fixed\n\n- An edit that was never committed.\n",
    );
    let dirty = handoff(&[]);
    for id in ["summary", "changesets", "breaking", "fragments"] {
        assert_eq!(field(&dirty, id), field(&committed, id), "{id}");
    }
    assert_eq!(dirty["changesets"], committed["changesets"]);
    assert_eq!(field(&dirty, "breaking"), "none");
    assert_eq!(
        dirty["fragments"],
        json!(["changelog.d/2026-12-01-empty-board-export.md"])
    );

    // --head names the commit before the fragment was added: no fragment is in that range,
    // so none shapes its change fields, whatever the checkout holds.
    repo.git(&["stash", "-q", "--include-untracked"]);
    let earlier = handoff(&["--head", "topic~1"]);
    assert_eq!(earlier["fragments"], json!([]));
    assert_eq!(field(&earlier, "changesets"), "1 (1 fixed)");
    assert!(
        !field(&earlier, "summary").contains("Empty boards export a header row."),
        "{earlier}"
    );
    let titles: Vec<&str> = earlier["changesets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["fix: export an empty board"]);
}

/// A fragment whose file name has a non-ASCII character is one of the range's: Git quotes
/// such a name in its line output, and the names are read NUL-separated, unquoted.
#[test]
fn a_fragment_with_a_non_ascii_name_is_in_the_ranges_fragments() {
    let repo = Repo::new();
    repo.write(
        "changelog.d/2026-12-03-sécurité.md",
        "---\nsection: removed\nbreaking: true\n---\nThe unsigned import is gone.\n",
    );
    repo.commit("chore: note the removal");
    let output = repo.verlato(&["handoff", "--base", "main", "--format", "json"], &[]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let document: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        document["fragments"],
        json!([
            "changelog.d/2026-12-01-empty-board-export.md",
            "changelog.d/2026-12-03-sécurité.md"
        ])
    );
    let text = document.to_string();
    assert!(text.contains("The unsigned import is gone."), "{document}");
    let breaking = document["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["field"] == "breaking")
        .unwrap()["value"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(breaking, "none", "{document}");
}

/// The fragment directory may be configured as `./changelog.d` (or with a trailing `/`):
/// Git lists its files without the `./`, and the range's fragments are found all the same.
#[test]
fn a_fragment_directory_written_with_a_dot_slash_finds_the_ranges_fragments() {
    let repo = Repo::new();
    let handoff = |repo: &Repo| -> Value {
        let output = repo.verlato(&["handoff", "--base", "main", "--format", "json"], &[]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        serde_json::from_str(&stdout(&output)).unwrap()
    };
    let plain = handoff(&repo);
    assert_eq!(
        plain["fragments"],
        json!(["changelog.d/2026-12-01-empty-board-export.md"])
    );
    for directory in ["./changelog.d", "changelog.d/", "./changelog.d/"] {
        repo.write(
            "verlato.json",
            &format!(
                r#"{{"diff_engine": "git", "changelog": {{"fragments": {{"directory": "{directory}"}}}}}}"#
            ),
        );
        let dotted = handoff(&repo);
        assert_eq!(dotted["fragments"], plain["fragments"], "{directory}");
        assert_eq!(dotted["changesets"], plain["changesets"], "{directory}");
        assert_eq!(dotted["fields"], plain["fields"], "{directory}");
    }
}

/// A `rab.yml` package without `paths` (or with an empty list) ships its manifest's
/// directory, as rab's own `Package.shipped` says: a change there touches the package.
#[test]
fn a_package_without_paths_ships_its_manifest_directory() {
    let repo = Repo::new();
    repo.write(
        "rab.yml",
        "packages:\n  - name: demo-cli\n    registry: crates\n    manifest: crates/demo/Cargo.toml\n    version: \"1.4.0\"\n    tag: \"v{version}\"\n  - name: demo-site\n    registry: npm\n    manifest: site/package.json\n    version: \"2.0.0\"\n    paths: []\n",
    );
    repo.commit("chore: rab falls back to the manifest directories");
    let output = repo.verlato(&["handoff", "--base", "main"], &[]);
    let note = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // crates/demo/src/lib.rs changed: demo-cli, whose manifest is crates/demo/Cargo.toml.
    // Nothing under site/ changed, and rab.yml at the root belongs to neither.
    assert_eq!(
        line(&note, "Packages touched:"),
        "- Packages touched: demo-cli"
    );
    assert_eq!(
        line(&note, "Selected publish tag"),
        "- Selected publish tag: v1.4.0"
    );
    assert_eq!(line(&note, "Publish target:"), "- Publish target: crates");
}
