//! Release notes from a supplied history (issue #27): a run that reads a revisions file gives
//! the same release notes as a git run on the same history, with file content from a folder
//! per revision or from a read command, and from a directory that is not a git repository.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SCHEMA: &str = r#"table "users" {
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

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "2026-01-01T12:00:00+00:00")
        .env("GIT_COMMITTER_DATE", "2026-01-01T12:00:00+00:00")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn commit(repo: &Path, message: &str, files: &[(&str, &str)]) {
    for (path, content) in files {
        std::fs::write(repo.join(path), content).unwrap();
    }
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", message]);
}

/// The small repository of the issue: an initial schema tagged `v0.1.0`, a feature, and a
/// renamed column (with `rename_message`).
fn schema_repo(root: &Path, rename_message: &str) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(
        &repo,
        "Initial schema",
        &[
            ("schema.hcl", SCHEMA),
            ("store.py", "def load(path):\n    return path\n"),
        ],
    );
    git(&repo, &["tag", "v0.1.0"]);
    commit(
        &repo,
        "feat: add row counts",
        &[(
            "store.py",
            "def load(path):\n    return path\n\n\ndef count(rows):\n    return len(rows)\n",
        )],
    );
    commit(
        &repo,
        rename_message,
        &[("schema.hcl", &SCHEMA.replace("display_name", "full_name"))],
    );
    repo
}

/// How the exported revisions name themselves and list their files.
#[derive(Clone, Copy)]
struct Export {
    /// Use the git commit ids as revision ids (otherwise `r0`, `r1`, ...).
    git_ids: bool,
    /// List each revision's changed files (otherwise they are found from the folders).
    list_files: bool,
}

/// Write `repo`'s history as a revisions file and a folder per revision under `project`, the
/// way a tool with its own history would supply it. Returns the revision ids, oldest first.
fn export(repo: &Path, project: &Path, export: Export) -> Vec<String> {
    let shas: Vec<String> = git(repo, &["rev-list", "--reverse", "HEAD"])
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut revisions = Vec::new();
    let mut ids = Vec::new();
    for (index, sha) in shas.iter().enumerate() {
        let id = if export.git_ids {
            sha.clone()
        } else {
            format!("r{index}")
        };
        let folder = project.join("snapshots").join(&id);
        for path in git(repo, &["ls-tree", "-r", "--name-only", sha]).lines() {
            let target = folder.join(path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, git(repo, &["show", &format!("{sha}:{path}")])).unwrap();
        }
        let mut revision = json!({
            "id": id,
            "author": git(repo, &["log", "-1", "--format=%an", sha]).trim(),
            "date": git(repo, &["log", "-1", "--format=%aI", sha]).trim(),
            "message": git(repo, &["log", "-1", "--format=%B", sha]).trim(),
        });
        if export.list_files {
            let listing = git(
                repo,
                &[
                    "diff-tree",
                    "--root",
                    "--no-commit-id",
                    "-r",
                    "--name-status",
                    sha,
                ],
            );
            let files: Vec<Value> = listing
                .lines()
                .map(|line| {
                    let (status, path) = line.split_once('\t').unwrap();
                    let status = match status {
                        "A" => "added",
                        "D" => "removed",
                        _ => "modified",
                    };
                    json!({"path": path, "status": status})
                })
                .collect();
            revision["files"] = json!(files);
        }
        revisions.push(revision);
        ids.push(id);
    }
    let document = json!({
        "schema": "verlato.revisions.v1",
        "read": {"dirs": "snapshots"},
        "tags": {"v0.1.0": ids[0]},
        "revisions": revisions,
    });
    std::fs::write(
        project.join("revisions.json"),
        serde_json::to_string_pretty(&document).unwrap(),
    )
    .unwrap();
    ids
}

fn verlato(cwd: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_verlato"));
    command.args(args).current_dir(cwd);
    for (key, _) in std::env::vars() {
        if key.starts_with("VERLATO_") || key.starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    let wasm = std::env::var("VERLATO_INTENTUMDIFF_WASM_DIR").unwrap_or_default();
    command
        .env("VERLATO_DIFF_ENGINE", "git")
        .env("VERLATO_MODEL_PROVIDER", "stub")
        .env("VERLATO_SEMANTIC_CACHE_PATH", "off")
        .env("VERLATO_SEMANTIC_PARALLELISM", "1")
        .env("VERLATO_INTENTUMDIFF_WASM_DIR", wasm)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    match stdin {
        None => command.output().unwrap(),
        Some(input) => {
            use std::io::Write;
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
            child.wait_with_output().unwrap()
        }
    }
}

fn draft(cwd: &Path, args: &[&str]) -> Value {
    let mut full = vec!["draft", "json", "--version", "1.0.0", "--stats"];
    full.extend_from_slice(args);
    let output = verlato(cwd, &full, None);
    assert!(
        output.status.success(),
        "verlato {full:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

/// (section, semver, summary, bump reason) of every item, in order.
fn classified(document: &Value) -> Vec<(String, String, String, String)> {
    document["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|section| {
            section["items"].as_array().unwrap().iter().map(|item| {
                let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                (
                    text(&section["kind"]),
                    text(&item["semver"]),
                    text(&item["summary"]),
                    text(&item["bump_reason"]),
                )
            })
        })
        .collect()
}

/// A project directory that is not a git repository, as a Mercurial or plain-folder one is.
fn project(root: &Path) -> PathBuf {
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    assert!(!project.join(".git").exists());
    project
}

const RENAME: &str = "refactor(schema)!: rename users.display_name to users.full_name";

#[test]
fn supplied_folders_give_the_release_notes_git_gives() {
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), RENAME);
    let project = project(root.path());
    export(
        &repo,
        &project,
        Export {
            git_ids: false,
            list_files: true,
        },
    );
    let from_git = draft(&repo, &["--from-latest-tag"]);
    let supplied = draft(
        &project,
        &["--revisions", "revisions.json", "--from-latest-tag"],
    );
    assert_eq!(supplied["base_ref"], "v0.1.0");
    assert_eq!(classified(&supplied), classified(&from_git));
    assert_eq!(supplied["stats"], from_git["stats"]);
    // The renamed column since v0.1.0 makes it a major release.
    assert_eq!(supplied["stats"]["suggested_bump"], "major");
    let items = classified(&supplied);
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(items[0].0, "breaking");
    assert_eq!(items[0].1, "major");
    assert_eq!(items[1].1, "minor");
    // The same range by explicit base and head.
    let explicit = draft(
        &project,
        &[
            "--revisions",
            "revisions.json",
            "--base",
            "r0",
            "--head",
            "r2",
        ],
    );
    assert_eq!(classified(&explicit), items);
}

#[test]
fn a_read_command_gives_the_same_document_as_git() {
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), RENAME);
    let project = project(root.path());
    export(
        &repo,
        &project,
        Export {
            git_ids: true,
            list_files: true,
        },
    );
    // A read command instead of the folders: `cat` of a path built from {rev} and {path}.
    let snapshots = project.join("snapshots");
    let read_cmd = format!("cat -- '{}'/{{rev}}/{{path}}", snapshots.display());
    let supplied = draft(
        &project,
        &[
            "--revisions",
            "revisions.json",
            "--read-cmd",
            &read_cmd,
            "--from-latest-tag",
        ],
    );
    let from_git = draft(&repo, &["--from-latest-tag"]);
    // With the git commit ids as revision ids, the whole document is the same, item ids,
    // patches and rendered notes included.
    assert_eq!(supplied, from_git);
    assert_eq!(supplied["stats"]["suggested_bump"], "major");
}

#[test]
fn changed_files_can_come_from_the_folders() {
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), RENAME);
    let project = project(root.path());
    export(
        &repo,
        &project,
        Export {
            git_ids: true,
            list_files: false,
        },
    );
    let supplied = draft(
        &project,
        &["--revisions", "revisions.json", "--from-latest-tag"],
    );
    assert_eq!(supplied, draft(&repo, &["--from-latest-tag"]));
    // Without files, the content has to come from folders.
    let output = verlato(
        &project,
        &[
            "draft",
            "json",
            "--revisions",
            "revisions.json",
            "--read-cmd",
            "cat {rev}/{path}",
            "--from-latest-tag",
        ],
        None,
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("files is required when file content comes from a read command"));
}

#[test]
fn a_supplied_history_can_start_at_its_first_revision() {
    // #26 for a plain-folder project: no tag yet, so the first release starts at the root.
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), RENAME);
    let project = project(root.path());
    export(
        &repo,
        &project,
        Export {
            git_ids: true,
            list_files: true,
        },
    );
    let supplied = draft(&project, &["--revisions", "revisions.json", "--from-root"]);
    assert_eq!(supplied["base_ref"], "(root)");
    assert_eq!(supplied, draft(&repo, &["--from-root"]));
    // The root revision is in the range: three commits, with the initial schema added.
    let commits: usize = supplied["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["items"].as_array().unwrap())
        .map(|item| item["commit_shas"].as_array().unwrap().len())
        .sum();
    assert_eq!(commits, 3);
}

#[test]
fn the_stdio_service_takes_a_supplied_history() {
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), RENAME);
    let project = project(root.path());
    export(
        &repo,
        &project,
        Export {
            git_ids: true,
            list_files: true,
        },
    );
    let snapshots = project.join("snapshots").display().to_string();
    let request = json!({
        "id": 1,
        "method": "draft.get",
        "params": {
            "base": "v0.1.0",
            "version": "1.0.0",
            "revisions": "revisions.json",
            "read_command": ["cat", "--", format!("{snapshots}/{{rev}}/{{path}}")],
        },
    });
    let output = verlato(&project, &["service"], Some(&format!("{request}\n")));
    assert!(output.status.success(), "{output:?}");
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["ok"], true, "{response}");
    let from_git = draft(&repo, &["--base", "v0.1.0"]);
    assert_eq!(classified(&response["result"]), classified(&from_git));
}

#[test]
fn supplied_histories_are_checked() {
    let root = tempfile::tempdir().unwrap();
    let project = project(root.path());
    let run = |revisions: Value, extra: &[&str]| -> String {
        std::fs::write(project.join("revisions.json"), revisions.to_string()).unwrap();
        let mut args = vec![
            "draft",
            "json",
            "--revisions",
            "revisions.json",
            "--from-root",
        ];
        args.extend_from_slice(extra);
        let output = verlato(&project, &args, None);
        assert!(!output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let escape =
        json!({"revisions": [{"id": "r1", "files": [{"path": "../secret", "status": "added"}]}]});
    assert!(run(escape, &[]).contains("must not contain empty, . or .. components"));
    let unknown = json!({"revisions": [{"id": "r1", "files": [{"path": "a", "status": "moved"}]}]});
    assert!(run(unknown, &[]).contains("unknown file status"));
    let twice = json!({"revisions": [{"id": "r1", "files": []}, {"id": "r1", "files": []}]});
    assert!(run(twice, &[]).contains("is listed twice"));
    let missing =
        json!({"revisions": [{"id": "r1", "files": [{"path": "a.py", "status": "added"}]}]});
    assert!(run(missing, &[]).contains("lists a.py as changed, but the file is not there"));
    let failing =
        json!({"revisions": [{"id": "r1", "files": [{"path": "a.py", "status": "added"}]}]});
    assert!(run(failing, &["--read-cmd", "false {rev} {path}"])
        .contains("The read command failed for a.py at revision r1"));
    let tag = json!({"tags": {"v1": "nope"}, "revisions": [{"id": "r1", "files": []}]});
    assert!(run(tag, &[]).contains("Tag \"v1\" names revision \"nope\", which is not listed"));
    // A read command needs both placeholders.
    let listed = json!({"revisions": [{"id": "r1", "files": []}]});
    assert!(run(listed, &["--read-cmd", "cat {path}"]).contains("must contain {rev}"));
    // `handoff` reads git and has no --revisions.
    let output = verlato(
        &project,
        &["handoff", "--revisions", "revisions.json", "--from-root"],
        None,
    );
    assert_eq!(output.status.code(), Some(2));
}

/// With the IntentumDiff engine (when a parser bundle is provisioned), the renamed column is
/// found by the semantic review, not by the commit message: a `wip` commit is still major.
#[test]
fn intentumdiff_reviews_supplied_revisions_as_it_reviews_git() {
    let Ok(wasm) = std::env::var("VERLATO_INTENTUMDIFF_WASM_DIR") else {
        eprintln!("skipped: VERLATO_INTENTUMDIFF_WASM_DIR is not set");
        return;
    };
    if wasm.is_empty() || !Path::new(&wasm).join("parser_manifest.json").is_file() {
        eprintln!("skipped: no parser bundle in VERLATO_INTENTUMDIFF_WASM_DIR");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), "wip");
    let project = project(root.path());
    export(
        &repo,
        &project,
        Export {
            git_ids: false,
            list_files: true,
        },
    );
    let config = json!({"diff_engine": "intentumdiff", "semver_rules": {"hcl": "declarative"}});
    for dir in [&repo, &project] {
        std::fs::write(dir.join("verlato.json"), config.to_string()).unwrap();
    }
    let run = |cwd: &Path, args: &[&str]| {
        let mut full = vec![
            "--diff-engine",
            "intentumdiff",
            "draft",
            "json",
            "--stats",
            "--from-latest-tag",
        ];
        full.extend_from_slice(args);
        let output = verlato(cwd, &full, None);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let from_git = run(&repo, &[]);
    let supplied = run(&project, &["--revisions", "revisions.json"]);
    assert_eq!(classified(&supplied), classified(&from_git));
    assert_eq!(supplied["stats"]["suggested_bump"], "major");
    let items = classified(&supplied);
    assert!(
        items.iter().any(|(_, semver, summary, _)| semver == "major"
            && summary.contains("Renamed `users.display_name` to `users.full_name`")),
        "{items:?}"
    );
}

/// The Mercurial flow of the guide, when `hg` is installed: the history from `hg log`, file
/// content from `hg cat`, and the same release notes as git gives for the same changes.
#[test]
fn a_mercurial_history_gives_the_release_notes_git_gives() {
    let hg_available = Command::new("hg")
        .arg("--version")
        .env("HGRCPATH", "/dev/null")
        .output()
        .is_ok_and(|o| o.status.success());
    if !hg_available {
        eprintln!("skipped: hg is not installed");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let repo = schema_repo(root.path(), RENAME);
    let hg_repo = root.path().join("hg");
    std::fs::create_dir_all(&hg_repo).unwrap();
    let hg = |args: &[&str]| {
        let output = Command::new("hg")
            .args(args)
            .current_dir(&hg_repo)
            .env("HGRCPATH", "/dev/null")
            .env("HGUSER", "Tester <t@example.com>")
            .env("HGPLAIN", "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "hg {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    hg(&["init"]);
    // Replay the git history into Mercurial.
    let shas = git(&repo, &["rev-list", "--reverse", "HEAD"]);
    for sha in shas.split_whitespace() {
        for path in git(&repo, &["ls-tree", "-r", "--name-only", sha]).lines() {
            std::fs::write(
                hg_repo.join(path),
                git(&repo, &["show", &format!("{sha}:{path}")]),
            )
            .unwrap();
        }
        let message = git(&repo, &["log", "-1", "--format=%B", sha]);
        hg(&["commit", "-q", "-A", "-m", message.trim()]);
    }
    let template = "{dict(node, author, desc, file_adds, file_mods, file_dels)|json}\n";
    let revisions: Vec<Value> = hg(&["log", "-r", "0:.", "-T", template])
        .lines()
        .map(|line| {
            let rev: Value = serde_json::from_str(line).unwrap();
            let mut files = Vec::new();
            for (key, status) in [
                ("file_adds", "added"),
                ("file_mods", "modified"),
                ("file_dels", "removed"),
            ] {
                for path in rev[key].as_array().unwrap() {
                    files.push(json!({"path": path, "status": status}));
                }
            }
            json!({"id": rev["node"], "author": rev["author"], "message": rev["desc"], "files": files})
        })
        .collect();
    let document = json!({
        "schema": "verlato.revisions.v1",
        "read": {"command": ["hg", "cat", "-r", "{rev}", "--", "{path}"]},
        "tags": {"v0.1.0": revisions[0]["id"]},
        "revisions": revisions,
    });
    std::fs::write(hg_repo.join("revisions.json"), document.to_string()).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_verlato"));
    let output = command
        .args([
            "draft",
            "json",
            "--version",
            "1.0.0",
            "--stats",
            "--revisions",
            "revisions.json",
            "--from-latest-tag",
        ])
        .current_dir(&hg_repo)
        .env("VERLATO_DIFF_ENGINE", "git")
        .env("VERLATO_MODEL_PROVIDER", "stub")
        .env("VERLATO_SEMANTIC_CACHE_PATH", "off")
        .env("HGRCPATH", "/dev/null")
        .env("HGPLAIN", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let supplied: Value = serde_json::from_slice(&output.stdout).unwrap();
    let from_git = draft(&repo, &["--from-latest-tag"]);
    assert_eq!(classified(&supplied), classified(&from_git));
    assert_eq!(supplied["stats"]["suggested_bump"], "major");
}
