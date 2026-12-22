"""Pull requests merged with merge commits: one item per PR, titled like the PR, readable lines.

End to end through the installed package, on a small history merged the way GitHub merges
pull requests (`Merge pull request #N from owner/branch`, often with an empty body).
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

pytest.importorskip("verlato._native", reason="the verlato package is not installed (maturin develop)")

_GIT_DATE = "2026-01-01T12:00:00+00:00"


def _git(repo: Path, *args: str) -> str:
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update({
        "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_AUTHOR_NAME": "Tester",
        "GIT_AUTHOR_EMAIL": "t@example.com",
        "GIT_COMMITTER_NAME": "Tester",
        "GIT_COMMITTER_EMAIL": "t@example.com",
        "GIT_AUTHOR_DATE": _GIT_DATE,
        "GIT_COMMITTER_DATE": _GIT_DATE,
    })
    return subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True, text=True, env=env).stdout


def _commit(repo: Path, message: str, files: dict[str, str]) -> None:
    for path, content in files.items():
        (repo / path).parent.mkdir(parents=True, exist_ok=True)
        (repo / path).write_text(content)
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", message)


def _merge_pr(repo: Path, number: int, branch: str, commits: list[tuple[str, dict[str, str]]]) -> None:
    _git(repo, "checkout", "-q", "-b", branch)
    for message, files in commits:
        _commit(repo, message, files)
    _git(repo, "checkout", "-q", "main")
    _git(repo, "merge", "-q", "--no-ff", "-m", f"Merge pull request #{number} from acme/{branch}", branch)


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q", "-b", "main")
    _commit(repo, "init", {
        "web/app.ts": "export function greet(name: string): string {\n  return 'hi ' + name;\n}\n",
        "server/handler.py": "def handle(req):\n    return req\n",
        "README.md": "# Demo\n",
    })
    _git(repo, "tag", "v1.0.0")
    # Touches the frontend, the backend and the docs: one PR, so one item.
    _merge_pr(repo, 7, "feat/farewells", [
        ("Say goodbye as well as hello", {
            "web/app.ts": (
                "export function greet(name: string): string {\n  return 'hi ' + name;\n}\n\n"
                "export function farewell(name: string): string {\n  return 'bye ' + name;\n}\n"
            ),
            "server/handler.py": "def handle(req):\n    return req\n\n\ndef bye(req):\n    return None\n",
        }),
        ("Document farewells", {"README.md": "# Demo\n\nSays hello and goodbye.\n"}),
    ])
    _merge_pr(repo, 8, "fix/quiet-outside-git", [
        ("Stay quiet in folders that aren't git repositories", {
            "server/handler.py": "def handle(req):\n    return req or {}\n\n\ndef bye(req):\n    return None\n",
        }),
    ])
    return repo


def _verlato(repo: Path, *args: str, **env: str) -> subprocess.CompletedProcess:
    run_env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    run_env.update({
        "VERLATO_MODEL_PROVIDER": "stub",
        "VERLATO_SEMANTIC_CACHE_PATH": "off",
        "VERLATO_STATE_PATH": str(repo.parent / "state.json"),
        # No network: titles come from local git.
        "VERLATO_GITHUB_LOOKUP": "off",
        **env,
    })
    result = subprocess.run(
        [sys.executable, "-m", "verlato", *args], cwd=repo, env=run_env, capture_output=True, text=True, timeout=600
    )
    assert result.returncode == 0, result.stderr[-2000:]
    return result


def _items(repo: Path, **env: str) -> list[dict]:
    draft = json.loads(_verlato(repo, "draft", "json", "--base", "v1.0.0", **env).stdout)
    return [item for section in draft["sections"] for item in section["items"]]


@pytest.mark.parametrize("engine", ["intentumdiff", "git"])
def test_one_item_per_pr_titled_like_the_pr(repo: Path, engine: str):
    items = _items(repo, VERLATO_DIFF_ENGINE=engine)
    assert sorted((item["pr_number"], item["title"]) for item in items) == [
        (7, "Say goodbye as well as hello"),
        (8, "Stay quiet in folders that aren't git repositories"),
    ]
    farewells = next(item for item in items if item["pr_number"] == 7)
    assert sorted(farewells["files"]) == ["README.md", "server/handler.py", "web/app.ts"]
    assert farewells["grouping_reason"] == "Grouped by PR #7."


def test_preview_lines_read_as_release_notes(repo: Path):
    preview = _verlato(repo, "draft", "preview", "--base", "v1.0.0", "--version", "v1.1.0").stdout
    assert "Merge pull request" not in preview
    assert "IntentumDiff semantic review" not in preview
    assert "[source" not in preview
    assert "- Say goodbye as well as hello (PR #7).\n" in preview
    assert "- Stay quiet in folders that aren't git repositories (PR #8).\n" in preview


def test_provenance_carries_each_items_commits_and_evidence(repo: Path):
    preview = _verlato(
        repo, "draft", "preview", "--base", "v1.0.0", "--version", "v1.1.0", "--include-provenance"
    ).stdout
    head = _git(repo, "rev-parse", "--short=7", "HEAD").strip()
    assert "Range: `v1.0.0..HEAD`" in preview
    assert "[source" not in preview
    line = next(line for line in preview.splitlines() if "(PR #8)" in line)
    assert f"[commit {head}; evidence: IntentumDiff semantic review:" in line


def test_item_ids_do_not_depend_on_the_title_source(repo: Path):
    # The checksum is keyed on the merge subject, so a better title (here: from the merge
    # commit's body, as the GitHub API would give it) keeps the item's id and review state.
    before = {item["pr_number"]: item["id"] for item in _items(repo)}
    _git(repo, "checkout", "-q", "-b", "fix/body")
    _commit(repo, "x", {"server/extra.py": "X = 1\n"})
    _git(repo, "checkout", "-q", "main")
    _git(repo, "merge", "-q", "--no-ff", "-m", "Merge pull request #9 from acme/fix/body\n\nAdd the extra module", "fix/body")
    after = {item["pr_number"]: (item["id"], item["title"]) for item in _items(repo)}
    assert after[9][1] == "Add the extra module"
    assert {number: after[number][0] for number in before} == before


def test_split_prs_by_area_restores_the_old_grouping(repo: Path):
    (repo / "verlato.json").write_text(json.dumps({"split_prs_by_area": True}))
    titles = sorted(item["title"] for item in _items(repo) if item["pr_number"] == 7)
    assert titles == ["Say goodbye as well as hello [backend]", "Say goodbye as well as hello [frontend]"]
    titles = sorted(
        item["title"] for item in _items(repo, VERLATO_SPLIT_PRS_BY_AREA="0") if item["pr_number"] == 7
    )
    assert titles == ["Say goodbye as well as hello"]


def test_branch_prefixes_choose_the_section(repo: Path):
    # Merge commits carry no Conventional Commit; the PR's branch says what it is (#39).
    preview = _verlato(repo, "draft", "preview", "--base", "v1.0.0", "--version", "v1.1.0").stdout
    assert "### Added\n- Say goodbye as well as hello (PR #7).\n" in preview
    assert "### Fixed\n- Stay quiet in folders that aren't git repositories (PR #8).\n" in preview
    signals = {item["pr_number"]: item["commit_signals"] for item in _items(repo)}
    assert "branch:fix" in signals[8]
    assert "branch:feat" in signals[7]
