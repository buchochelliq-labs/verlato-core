//! Naming the pull requests that local git maps commits to.
//!
//! With the `standard-git` adapter a PR is found from its commit subject. A squash merge's
//! subject is the PR title (`Add export (#12)`). A merge commit's subject only says
//! `Merge pull request #12 from owner/branch`, which is no release-note title. For those the
//! title comes from, in order:
//!
//! 1. the GitHub REST API, read-only, when a token is available (`GITHUB_TOKEN`, `GH_TOKEN` or
//!    `gh auth token`) and the repository is on GitHub (`github_lookup`, `VERLATO_GITHUB_LOOKUP`);
//!    it also brings the PR's body, labels and branches;
//! 2. the merge commit's body, where GitHub writes the PR title for web-UI merges;
//! 3. the PR's own commits (the merged branch's first commit subject);
//! 4. the branch name, humanised (`fix/virtual-workspaces` → "Virtual workspaces").

use regex::Regex;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::git::{Git, GitHubApi};
use crate::models::{Commit, PullRequest};

fn merge_subject() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^merge pull request #(?P<num>\d+) from (?P<branch>\S+)").unwrap()
    })
}

/// `Merge pull request #12 from owner/fix/thing` → `(12, "fix/thing")`. The branch loses its
/// `owner/` prefix (GitHub writes `owner/branch`, or `owner:branch` for forks).
pub fn parse_merge_subject(subject: &str) -> Option<(i64, String)> {
    let captures = merge_subject().captures(subject.trim())?;
    let number = captures["num"].parse().ok()?;
    let raw = &captures["branch"];
    let branch = match raw.split_once([':', '/']) {
        Some((_, rest)) if !rest.is_empty() => rest,
        _ => raw,
    };
    Some((number, branch.to_owned()))
}

/// Whether `title` is a merge commit's subject rather than a description.
pub fn is_merge_title(title: &str) -> bool {
    merge_subject().is_match(title.trim())
}

/// Branch prefixes that say what kind of work a branch holds, not what it does.
const BRANCH_PREFIXES: &[&str] = &[
    "fix",
    "fixes",
    "bugfix",
    "hotfix",
    "feat",
    "feature",
    "features",
    "chore",
    "docs",
    "doc",
    "refactor",
    "perf",
    "test",
    "tests",
    "ci",
    "build",
    "style",
    "release",
    "claude",
    "codex",
    "copilot",
    "dependabot",
    "renovate",
    "wip",
];

/// `fix/virtual-workspaces` → "Virtual workspaces"; `claude/ux-settings-rename` → "Ux settings
/// rename". `None` when nothing but a prefix or a generated suffix is left.
pub fn humanize_branch(branch: &str) -> Option<String> {
    let mut parts: Vec<&str> = branch.split('/').filter(|p| !p.is_empty()).collect();
    while parts.len() > 1 && BRANCH_PREFIXES.contains(&parts[0].to_lowercase().as_str()) {
        parts.remove(0);
    }
    let last = parts.last()?;
    let words: Vec<&str> = last
        .split(['-', '_', '.'])
        .filter(|w| !w.is_empty())
        // Issue numbers and generated suffixes ("issue-34", "isxeqm"-style ids are kept: they
        // can't be told from words).
        .filter(|w| !w.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if words.is_empty() || (words.len() == 1 && BRANCH_PREFIXES.contains(&words[0])) {
        return None;
    }
    let text = words.join(" ");
    let mut chars = text.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// The first line of a merge commit's body, when it reads like a title.
fn title_from_body(body: &str) -> Option<String> {
    let line = body.lines().map(str::trim).find(|l| !l.is_empty())?;
    (!is_merge_title(line) && !line.starts_with("Co-authored-by:") && line.len() <= 200)
        .then(|| line.to_owned())
}

fn pr_reference() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\(#(\d+)\)").unwrap())
}

/// The subject of the oldest commit the merged branch adds on its own line that touches the
/// merge's diff. Commits that only carry other PRs (a squashed release brought in from the base
/// branch, `Release 0.0.4 (#152)`) or whose files are not in the merge's diff (an earlier PR
/// of a long-lived branch) are passed over; the oldest remaining commit is the fallback.
fn title_from_branch_commits(git: &Git, commit: &Commit, number: i64) -> Option<String> {
    let merged = commit.merged_parents.first()?;
    let parent = commit.parent_sha.as_deref()?;
    let log = git
        .run(&[
            "log",
            "--no-merges",
            "--first-parent",
            "--reverse",
            "--name-only",
            "--format=%x1e%s",
            &format!("{parent}..{merged}"),
        ])
        .ok()?;
    let merge_files: Vec<&str> = commit.files.iter().map(|f| f.path.as_str()).collect();
    let candidates: Vec<(&str, bool)> = log
        .split('\x1e')
        .filter_map(|record| {
            let mut lines = record.lines();
            let subject = lines.next()?.trim();
            let foreign = pr_reference()
                .captures_iter(subject)
                .any(|c| c[1].parse::<i64>().ok() != Some(number));
            if subject.is_empty() || foreign || is_merge_title(subject) {
                return None;
            }
            let touches = lines.any(|path| merge_files.contains(&path.trim()));
            Some((subject, touches))
        })
        .collect();
    candidates
        .iter()
        .find(|(_, touches)| *touches)
        .or_else(|| candidates.first())
        .map(|(subject, _)| (*subject).to_owned())
}

/// The title of a PR known only from its merge commit, without the network.
pub fn offline_title(git: &Git, commit: &Commit, number: i64, branch: &str) -> Option<String> {
    title_from_body(&commit.body)
        .or_else(|| title_from_branch_commits(git, commit, number))
        .or_else(|| humanize_branch(branch))
}

/// Read-only GitHub lookups for PRs found by local git.
pub struct Lookup {
    api: GitHubApi,
}

impl Lookup {
    pub fn new(api: GitHubApi) -> Self {
        Self { api }
    }

    /// The read-only API client, for other read-only lookups (`verlato handoff`).
    pub fn api(&self) -> &GitHubApi {
        &self.api
    }

    /// The lookup for the repository in `git`, if one is configured and possible: `mode` (from
    /// `VERLATO_GITHUB_LOOKUP` or `github_lookup`) is not `off`, the repository is on GitHub
    /// (`VERLATO_GITHUB_REPO` or an `origin` on github.com), and a token is available.
    pub fn from_environment(git: &Git, mode: &str) -> Option<Self> {
        if mode.trim().eq_ignore_ascii_case("off") {
            return None;
        }
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let repo = env("VERLATO_GITHUB_REPO")
            .or_else(|| github_repo(&git.remote_origin_url().unwrap_or_default()))?;
        let token = env("GITHUB_TOKEN")
            .or_else(|| env("GH_TOKEN"))
            .or_else(gh_auth_token)?;
        if crate::extensions::check_forge("github", true).is_err() {
            return None;
        }
        Some(Self::new(GitHubApi {
            repo,
            token,
            api_base: env("VERLATO_GITHUB_API_URL")
                .unwrap_or_else(|| "https://api.github.com".into())
                .trim_end_matches('/')
                .to_owned(),
        }))
    }

    /// Fill each PR's title, body, labels and branches from the API. The first failure stops
    /// the lookups (offline, rate-limited, no access) and is reported once; the PRs then keep
    /// what local git found.
    pub fn enrich(&self, prs: &mut HashMap<String, PullRequest>) {
        let mut numbers: Vec<i64> = prs.values().map(|pr| pr.number).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let mut found: HashMap<i64, PullRequest> = HashMap::new();
        for number in numbers {
            match self.api.pull_request_details(number) {
                Ok(pr) => {
                    found.insert(number, pr);
                }
                Err(error) => {
                    eprintln!(
                        "verlato: GitHub PR lookup stopped ({error:#}); titles come from local git. \
                         Set VERLATO_GITHUB_LOOKUP=off to skip it."
                    );
                    break;
                }
            }
        }
        for pr in prs.values_mut() {
            let Some(remote) = found.get(&pr.number) else {
                continue;
            };
            if !remote.title.is_empty() {
                pr.title = remote.title.clone();
            }
            pr.body = remote.body.clone();
            pr.labels = remote.labels.clone();
            if !remote.head_ref.is_empty() {
                pr.head_ref = remote.head_ref.clone();
            }
            pr.base_ref = remote.base_ref.clone();
        }
    }
}

/// `owner/name` of a github.com remote URL.
pub fn github_repo(remote: &str) -> Option<String> {
    let url = crate::git::normalize_remote_url(remote.trim())?;
    let path = url.strip_prefix("https://github.com/")?;
    let mut parts = path.trim_end_matches('/').splitn(3, '/');
    let (owner, name) = (parts.next()?, parts.next()?);
    (!owner.is_empty() && !name.is_empty()).then(|| format!("{owner}/{name}"))
}

/// `gh auth token`, when the GitHub CLI is installed and signed in.
fn gh_auth_token() -> Option<String> {
    let output = Command::new("gh")
        .args(["auth", "token"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !token.is_empty()).then_some(token)
}

/// Give merge-commit PRs found by local git a real title (see the module docs) and their
/// branch. `lookup` is the optional GitHub API.
pub fn name_pull_requests(
    git: &Git,
    commits: &[Commit],
    prs: &mut HashMap<String, PullRequest>,
    lookup: Option<&Lookup>,
) {
    if prs.is_empty() {
        return;
    }
    for commit in commits {
        let Some(pr) = prs.get_mut(&commit.sha) else {
            continue;
        };
        if let Some((number, branch)) = parse_merge_subject(&pr.title) {
            pr.head_ref = branch.clone();
            if let Some(title) = offline_title(git, commit, number, &branch) {
                pr.title = title;
            }
        }
    }
    if let Some(lookup) = lookup {
        lookup.enrich(prs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway repository with a fixed identity, isolated from the host's git config.
    struct Repo {
        dir: tempfile::TempDir,
    }

    impl Repo {
        fn new() -> Self {
            let repo = Repo {
                dir: tempfile::tempdir().unwrap(),
            };
            repo.git(&["init", "-q", "-b", "main"]);
            repo.commit("init", "README.md", "# demo\n");
            repo
        }

        fn git(&self, args: &[&str]) -> String {
            let output = Command::new("git")
                .args(args)
                .current_dir(self.dir.path())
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

        fn commit(&self, message: &str, path: &str, content: &str) {
            let file = self.dir.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "-m", message]);
        }

        /// A PR branch with `commits` (subject, path), merged into main like GitHub does.
        fn merge_pr(&self, number: i64, branch: &str, commits: &[(&str, &str)], body: &str) {
            self.git(&["checkout", "-q", "-b", branch]);
            for (subject, path) in commits {
                self.commit(subject, path, subject);
            }
            self.git(&["checkout", "-q", "main"]);
            let message = format!("Merge pull request #{number} from o/{branch}\n\n{body}");
            self.git(&["merge", "-q", "--no-ff", "-m", &message, branch]);
        }

        fn named(&self, lookup: Option<&Lookup>) -> Vec<PullRequest> {
            let git = Git::new(self.dir.path());
            let commits = git.collect_commits("v0", "main").unwrap();
            let mut prs =
                crate::git::map_commits_to_prs(&crate::git::PrAdapter::StandardGit, &commits)
                    .unwrap();
            name_pull_requests(&git, &commits, &mut prs, lookup);
            let mut prs: Vec<PullRequest> = prs.into_values().collect();
            prs.sort_by_key(|pr| pr.number);
            prs
        }
    }

    #[test]
    fn merge_commit_prs_get_real_titles_offline() {
        let repo = Repo::new();
        repo.git(&["tag", "v0"]);
        // Merged in the web UI: the PR title is in the merge commit's body.
        repo.merge_pr(
            1,
            "feat/csv-export",
            &[("wip", "a.txt")],
            "Export reports as CSV",
        );
        // Merged through the API: the body is empty, the branch's commits name it.
        repo.merge_pr(
            2,
            "fix/virtual-workspaces",
            &[
                ("Tell VS Code the extension needs a folder on disk", "b.txt"),
                ("Address review comments", "b.txt"),
            ],
            "",
        );
        // A long-lived branch: it brings in a squashed release from main and an earlier PR's
        // commit that is already on main; its own commit is the one in the merge's diff.
        repo.git(&["checkout", "-q", "-b", "agent/long-lived"]);
        repo.commit("Release 0.0.4 (#9)", "c.txt", "release");
        repo.git(&["checkout", "-q", "main"]);
        repo.commit("Release 0.0.4 (#9)", "c.txt", "release");
        repo.git(&["checkout", "-q", "agent/long-lived"]);
        repo.commit("Keep image editors fresh", "d.txt", "fresh");
        repo.git(&["checkout", "-q", "main"]);
        repo.git(&[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "Merge pull request #3 from o/agent/long-lived",
            "agent/long-lived",
        ]);
        let prs = repo.named(None);
        // (#9, the squashed release committed on main, is a PR of its own.)
        let titles: Vec<(&str, &str, &str)> = prs
            .iter()
            .filter(|p| p.number != 9)
            .map(|p| (p.title.as_str(), p.head_ref.as_str(), p.subject.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                (
                    "Export reports as CSV",
                    "feat/csv-export",
                    "Merge pull request #1 from o/feat/csv-export"
                ),
                (
                    "Tell VS Code the extension needs a folder on disk",
                    "fix/virtual-workspaces",
                    "Merge pull request #2 from o/fix/virtual-workspaces"
                ),
                (
                    "Keep image editors fresh",
                    "agent/long-lived",
                    "Merge pull request #3 from o/agent/long-lived"
                ),
            ]
        );
    }

    #[test]
    fn branch_name_is_the_last_resort() {
        let repo = Repo::new();
        repo.git(&["tag", "v0"]);
        // The branch only holds a merge, so there is no commit subject to use.
        repo.git(&["checkout", "-q", "-b", "side"]);
        repo.commit("side work", "s.txt", "1");
        repo.git(&["checkout", "-q", "-b", "fix/quiet-outside-git", "main"]);
        repo.git(&[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "Merge branch 'side'",
            "side",
        ]);
        repo.git(&["checkout", "-q", "main"]);
        repo.git(&[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "Merge pull request #4 from o/fix/quiet-outside-git",
            "fix/quiet-outside-git",
        ]);
        let prs = repo.named(None);
        // "side work" is the side branch's commit, not on the PR branch's own line.
        assert_eq!(prs[0].title, "Quiet outside git");
    }

    /// Serve `responses` (path → (status, body)) on localhost, one connection at a time.
    fn serve(responses: Vec<(&'static str, u16, String)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = request_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("")
                    .to_owned();
                let (status, body) = responses
                    .iter()
                    .find(|(p, _, _)| path == *p)
                    .map(|(_, s, b)| (*s, b.clone()))
                    .unwrap_or((404, "{\"message\": \"Not Found\"}".into()));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        format!("http://{address}")
    }

    fn lookup(api_base: String) -> Lookup {
        Lookup::new(GitHubApi {
            repo: "o/r".into(),
            token: "token".into(),
            api_base,
        })
    }

    #[test]
    fn the_github_api_names_prs_when_reachable() {
        std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
        let repo = Repo::new();
        repo.git(&["tag", "v0"]);
        repo.merge_pr(5, "fix/visible-change-types", &[("wip", "a.txt")], "");
        repo.merge_pr(6, "feat/other", &[("Other work", "b.txt")], "");
        let pr5 = serde_json::json!({
            "title": "Fix Configure Visible Change Types",
            "body": "Configure Visible Change Types works again.",
            "labels": [{"name": "bug"}],
            "head": {"ref": "fix/visible-change-types"},
            "base": {"ref": "release"},
        });
        let api = serve(vec![("/repos/o/r/pulls/5", 200, pr5.to_string())]);
        let prs = repo.named(Some(&lookup(api)));
        assert_eq!(prs[0].title, "Fix Configure Visible Change Types");
        assert_eq!(prs[0].body, "Configure Visible Change Types works again.");
        assert_eq!(prs[0].labels, ["bug"]);
        assert_eq!(prs[0].base_ref, "release");
        // The subject stays, for the checksum.
        assert_eq!(
            prs[0].subject,
            "Merge pull request #5 from o/fix/visible-change-types"
        );
        // #6 failed (404): the lookups stop and it keeps its local title.
        assert_eq!(prs[1].title, "Other work");
        assert!(prs[1].labels.is_empty());
    }

    #[test]
    fn an_unreachable_api_leaves_local_titles() {
        std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
        let repo = Repo::new();
        repo.git(&["tag", "v0"]);
        repo.merge_pr(5, "fix/thing", &[("Fix the thing", "a.txt")], "");
        // Nothing listens on a port that was bound and released.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let prs = repo.named(Some(&lookup(format!("http://127.0.0.1:{port}"))));
        assert_eq!(prs[0].title, "Fix the thing");
    }

    #[test]
    fn lookups_need_a_github_repository_and_can_be_turned_off() {
        let repo = Repo::new();
        let git = Git::new(repo.dir.path());
        assert!(Lookup::from_environment(&git, "off").is_none());
        if std::env::var("VERLATO_GITHUB_REPO").is_err() {
            // No origin on GitHub: no lookup, whatever tokens exist.
            assert!(Lookup::from_environment(&git, "auto").is_none());
        }
    }

    #[test]
    fn item_ids_do_not_depend_on_what_the_api_added() {
        // Offline, a merge-commit PR has its local title and no labels; online, its real title
        // and an area label. Same item, same id: review decisions must survive either way.
        let files = vec![crate::models::ChangedFile {
            path: "server/handler.py".into(),
            status: "modified".into(),
            patch: String::new(),
        }];
        let group = |title: &str, labels: &[&str]| crate::models::ChangeGroup {
            pr: Some(PullRequest {
                number: 9,
                title: title.into(),
                labels: labels.iter().map(|l| (*l).to_owned()).collect(),
                files: files.clone(),
                subject: "Merge pull request #9 from o/fix/handler".into(),
                ..PullRequest::default()
            }),
            commits: vec![Commit {
                sha: "b".repeat(40),
                message: "Merge pull request #9 from o/fix/handler".into(),
                files: files.clone(),
                ..Commit::default()
            }],
            files: files.clone(),
            grouping_reason: "Grouped by PR #9.".into(),
        };
        let classify = |g: &crate::models::ChangeGroup| {
            crate::classifier::classify(g, "v1", "HEAD", None, crate::prose::SummaryStyle::Prose)
        };
        let offline = classify(&group("Handler", &[]));
        let online = classify(&group("Handle empty requests", &["api", "bug"]));
        assert_eq!(online.classification.area, "api");
        assert_eq!(offline.classification.area, "backend");
        assert_eq!(online.id, offline.id);
        assert_eq!(online.checksum, offline.checksum);
    }

    #[test]
    fn merge_subjects() {
        assert_eq!(
            parse_merge_subject(
                "Merge pull request #194 from buchochelliq-labs/fix/virtual-workspaces"
            ),
            Some((194, "fix/virtual-workspaces".into()))
        );
        assert_eq!(
            parse_merge_subject("Merge pull request #7 from someone:topic"),
            Some((7, "topic".into()))
        );
        assert_eq!(parse_merge_subject("Add export (#12)"), None);
        assert!(is_merge_title("merge pull request #3 from a/b"));
    }

    #[test]
    fn branches_read_as_titles() {
        assert_eq!(
            humanize_branch("fix/virtual-workspaces").as_deref(),
            Some("Virtual workspaces")
        );
        assert_eq!(
            humanize_branch("claude/ux-settings-rename").as_deref(),
            Some("Ux settings rename")
        );
        assert_eq!(
            humanize_branch("feature/12-csv_export").as_deref(),
            Some("Csv export")
        );
        assert_eq!(humanize_branch("topic").as_deref(), Some("Topic"));
        assert_eq!(humanize_branch("fix/123"), None);
        assert_eq!(humanize_branch("fix"), None);
    }

    #[test]
    fn github_remotes() {
        assert_eq!(
            github_repo("git@github.com:o/r.git").as_deref(),
            Some("o/r")
        );
        assert_eq!(
            github_repo("https://github.com/o/r").as_deref(),
            Some("o/r")
        );
        assert_eq!(github_repo("https://gitlab.com/o/r.git"), None);
        assert_eq!(github_repo(""), None);
    }

    #[test]
    fn bodies_give_titles_unless_they_are_merge_lines() {
        assert_eq!(
            title_from_body("\nTell VS Code the extension needs a folder on disk\n\nMore.")
                .as_deref(),
            Some("Tell VS Code the extension needs a folder on disk")
        );
        assert_eq!(title_from_body(""), None);
        assert_eq!(title_from_body("Co-authored-by: A <a@b>"), None);
    }
}
