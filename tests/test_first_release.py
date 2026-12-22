"""First releases: a range from the start of history (issue #26), end to end through the package.

A repository's first release has no tag to start from. ``--from-root`` (and ``--or-root`` after
``--from-latest-tag``) range over every commit up to the head, the root commit included, and the
root commit is reviewed against the empty tree, so its definitions are additions.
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


def _git(repo: Path, *args: str) -> None:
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
    subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True, env=env)


def _repo(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q")
    (repo / "store.py").write_text("def load(path):\n    return path\n\n\ndef save(path):\n    return path\n")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", "Initial model store")
    (repo / "stats.py").write_text("def count(rows):\n    return len(rows)\n")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", "feat: add row counts")
    return repo


def _run(repo: Path, *args: str, engine: str = "git", check: bool = True) -> subprocess.CompletedProcess[str]:
    env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    env.update({
        "VERLATO_DIFF_ENGINE": engine,
        "VERLATO_MODEL_PROVIDER": "stub",
        "VERLATO_SEMANTIC_CACHE_PATH": "off",
    })
    result = subprocess.run(
        [sys.executable, "-m", "verlato", *args], cwd=repo, env=env, capture_output=True, text=True, timeout=300,
    )
    if check:
        assert result.returncode == 0, result.stderr[-2000:]
    return result


def _items(document: dict) -> list[dict]:
    return [item for section in document["sections"] for item in section["items"]]


def test_latest_tag_without_a_tag_points_at_from_root(tmp_path: Path):
    repo = _repo(tmp_path)
    result = _run(repo, "draft", "json", "--from-latest-tag", check=False)
    assert result.returncode != 0
    assert "No reachable tag found from HEAD" in result.stderr
    assert "--from-root" in result.stderr


@pytest.mark.parametrize("flags", [("--from-root",), ("--from-latest-tag", "--or-root"), ("--base", "(root)")])
def test_a_root_range_includes_the_first_commit(tmp_path: Path, flags: tuple[str, ...]):
    repo = _repo(tmp_path)
    document = json.loads(_run(repo, "draft", "json", *flags).stdout)
    assert document["base_ref"] == "(root)"
    titles = [item["title"] for item in _items(document)]
    assert titles == ["Initial model store", "feat: add row counts"]
    assert all(item["base_ref"] == "(root)" for item in _items(document))


def test_or_root_keeps_the_tag_when_there_is_one(tmp_path: Path):
    repo = _repo(tmp_path)
    _git(repo, "tag", "v1.0.0", "HEAD~1")
    document = json.loads(_run(repo, "draft", "json", "--from-latest-tag", "--or-root").stdout)
    assert document["base_ref"] == "v1.0.0"
    assert [item["title"] for item in _items(document)] == ["feat: add row counts"]


def test_the_root_commit_is_reviewed_against_the_empty_tree(tmp_path: Path):
    repo = _repo(tmp_path)
    items = json.loads(_run(repo, "scan", "--from-root", engine="intentumdiff").stdout)
    root = next(item for item in items if item["content"]["title"] == "Initial model store")
    semantic = root["evidence"]["diff_summary"]["semantic"]
    assert semantic["unreviewed"] == [], semantic
    assert sorted(semantic["added_symbols"]) == ["load in store.py", "save in store.py"]
    assert semantic["verdict"] == "additive"


def test_the_service_accepts_a_root_base(tmp_path: Path):
    repo = _repo(tmp_path)
    request = {"id": 1, "method": "draft.get", "params": {"base": "(root)", "head": "HEAD"}}
    env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    env.update({"VERLATO_DIFF_ENGINE": "git", "VERLATO_MODEL_PROVIDER": "stub"})
    result = subprocess.run(
        [sys.executable, "-m", "verlato", "service"], cwd=repo, env=env, input=json.dumps(request) + "\n",
        capture_output=True, text=True, timeout=300,
    )
    assert result.returncode == 0, result.stderr[-2000:]
    response = json.loads(result.stdout.splitlines()[-1])
    document = response["result"]
    assert document["base_ref"] == "(root)"
    assert len(_items(document)) == 2
