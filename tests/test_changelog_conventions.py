"""Changelog conventions end to end: the section taxonomy (`changelog.sections` / `hide`), an
existing changelog's headings, release-note fragments, `conventional_commits` and draft stats.

Unconfigured behaviour is the parity suite's; these tests pin the configured behaviour with
reviewed expected values, through the installed package, with the git diff engine.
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


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q")
    _commit(repo, "init", {"README.md": "# Demo\n"})
    _git(repo, "tag", "v1.0.0")
    _commit(repo, "feat: add export endpoint", {"src/export.py": "def export(rows):\n    return rows\n"})
    _commit(repo, "fix: handle empty export", {"src/export.py": "def export(rows):\n    return rows or []\n"})
    _commit(repo, "docs: write the guide", {"docs/guide.md": "# Guide\n"})
    _commit(repo, "Update misc helper", {"src/misc.py": "X = 1\n"})
    _commit(repo, "refactor!: drop legacy API", {"src/legacy.py": "VALUE = 2\n"})
    return repo


def _run(repo: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    env.update({
        "VERLATO_DIFF_ENGINE": "git",
        "VERLATO_MODEL_PROVIDER": "stub",
        "VERLATO_SEMANTIC_CACHE_PATH": "off",
        "VERLATO_STATE_PATH": str(repo.parent / "state.json"),
    })
    result = subprocess.run(
        [sys.executable, "-m", "verlato", *args], cwd=repo, env=env, capture_output=True, text=True, timeout=600
    )
    if check:
        assert result.returncode == 0, result.stderr[-2000:]
    return result


def _preview(repo: Path) -> str:
    out = _run(repo, "draft", "preview", "--base", "v1.0.0", "--version", "v1.1.0").stdout
    return out.split("\n", 1)[1].strip()  # drop the dated heading


def _config(repo: Path, config: dict) -> None:
    (repo / "verlato.json").write_text(json.dumps(config))


_SECTIONS = {
    "sections": [{"id": "features", "title": "✨ Features", "aliases": ["added"]}, {"id": "fixed", "title": "🐛 Bug Fixes"}],
    "hide": ["documentation"],
}


def _sha(repo: Path, grep: str) -> str:
    return _git(repo, "log", "--format=%h", "-1", "--grep", grep).strip()


def test_unconfigured_sections_are_keep_a_changelog(repo: Path) -> None:
    assert _preview(repo) == (
        "### Breaking Changes\n- Dropped legacy API (breaking change).\n\n"
        "### Added\n- Added export endpoint.\n- Updated misc helper.\n\n"
        "### Documentation\n- Write the guide."
    )


def test_configured_sections_titles_order_and_hiding(repo: Path) -> None:
    _config(repo, {"changelog": _SECTIONS})
    # Breaking changes come first and can't be hidden; "documentation" is hidden.
    assert _preview(repo) == (
        "### Breaking Changes\n- Dropped legacy API (breaking change).\n\n"
        "### ✨ Features\n- Added export endpoint.\n- Updated misc helper."
    )
    doc = json.loads(_run(repo, "draft", "json", "--base", "v1.0.0", "--version", "v1.1.0").stdout)
    assert [(s["kind"], s["title"], s.get("hidden", False)) for s in doc["sections"]] == [
        ("breaking", "Breaking Changes", False),
        ("features", "✨ Features", False),
        ("documentation", "Documentation", True),
    ]


def test_breaking_changes_cannot_be_hidden(repo: Path) -> None:
    _config(repo, {"changelog": {"hide": ["breaking"]}})
    result = _run(repo, "draft", "preview", "--base", "v1.0.0", check=False)
    assert result.returncode != 0
    assert "holds breaking changes, which are never hidden" in result.stderr


def test_conventional_commits_bucket_and_require(repo: Path) -> None:
    _config(repo, {"conventional_commits": "bucket"})
    assert _preview(repo).endswith("### Other\n- Updated misc helper.")
    _config(repo, {"conventional_commits": "require"})
    doc = json.loads(_run(repo, "draft", "json", "--base", "v1.0.0", "--stats").stdout)
    (unconventional,) = doc["stats"]["unconventional"]
    result = _run(repo, "draft", "apply", "--base", "v1.0.0", "--version", "v1.1.0", check=False)
    assert result.returncode != 0
    assert 'conventional_commits is "require": 1 change(s)' in result.stderr
    assert f"Update misc helper ({unconventional})" in result.stderr
    _run(repo, "draft", "review", "--base", "v1.0.0", "--id", unconventional, "--status", "accepted")
    _run(repo, "draft", "apply", "--base", "v1.0.0", "--version", "v1.1.0")
    assert "- Updated misc helper." in (repo / "CHANGELOG.md").read_text()


def test_fragments_override_extend_and_add_entries(repo: Path) -> None:
    _config(repo, {"changelog": _SECTIONS})
    created = json.loads(_run(repo, "fragment", "new", "--pr", "12", "--section", "security", "Rotated the signing key").stdout)
    assert created["path"] == "changelog.d/pr-12.md"
    assert (repo / "changelog.d/pr-12.md").read_text() == "---\nsection: security\npr: 12\n---\nRotated the signing key\n"
    _run(repo, "fragment", "new", "--commit", _sha(repo, "empty export"), "--append", "Empty boards export a header row.")
    (repo / "changelog.d/legacy.md").write_text(
        f"---\ncommit: {_sha(repo, 'legacy')}\nsection: fixed\n---\nRemoved the legacy API; use `export` instead.\n"
    )
    assert [f["path"] for f in json.loads(_run(repo, "fragment", "list").stdout)] == [
        "changelog.d/empty-boards-export-a-header-row.md",
        "changelog.d/legacy.md",
        "changelog.d/pr-12.md",
    ]
    assert _preview(repo) == (
        # The fragment names "fixed", but a breaking change stays in Breaking Changes.
        "### Breaking Changes\n- Removed the legacy API; use `export` instead.\n\n"
        "### ✨ Features\n- Added export endpoint. Empty boards export a header row.\n- Updated misc helper.\n\n"
        "### Security\n- Rotated the signing key (PR #12)."
    )
    doc = json.loads(_run(repo, "draft", "json", "--base", "v1.0.0", "--version", "v1.1.0", "--stats").stdout)
    items = {i["title"]: i for s in doc["sections"] for i in s["items"]}
    assert items["Rotated the signing key"]["id"].startswith("fr_")
    assert items["Rotated the signing key"]["summary_source"] == "Release-note fragment (changelog.d/pr-12.md)"
    assert items["feat: add export endpoint"]["fragments"] == ["changelog.d/empty-boards-export-a-header-row.md"]
    assert "fragments" not in items["Update misc helper"]
    stats = doc["stats"]
    assert stats["summary_provenance"] == {"fragment": 3, "human": 0, "model": 0, "prose": 2, "evidence": 0}
    # 4 detected changesets plus the standalone fragment; the hidden Documentation section's
    # item is not rendered but isn't a hidden item either.
    assert (stats["items"], stats["visible"], stats["fragments"], stats["suggested_bump"]) == (5, 5, 3, "major")

    # Applying to the changelog consumes the fragments (delete by default).
    applied = json.loads(_run(repo, "draft", "apply", "--base", "v1.0.0", "--version", "v1.1.0").stdout)
    assert applied["fragments"] == {"action": "deleted", "paths": doc["fragments"]}
    assert list((repo / "changelog.d").iterdir()) == []
    assert "- Rotated the signing key (PR #12)." in (repo / "CHANGELOG.md").read_text()


def test_fragments_can_be_archived(repo: Path) -> None:
    _config(repo, {"changelog": {"fragments": {"directory": ".changes", "on_apply": "archive"}}})
    _run(repo, "fragment", "new", "Rotated the signing key")
    applied = json.loads(_run(repo, "draft", "apply", "--base", "v1.0.0", "--version", "v1.1.0").stdout)
    assert applied["fragments"] == {"action": "archived", "paths": [".changes/rotated-the-signing-key.md"]}
    assert (repo / ".changes/archive/v1.1.0/rotated-the-signing-key.md").is_file()


def test_apply_keeps_an_existing_changelogs_headings(repo: Path) -> None:
    existing = (
        "# Changelog\n\n## [1.0.0] - 2025-12-01\n\n### ⚠️ Breaking Changes\n- Old break\n\n"
        "### 🚀 Features\n- Old feature\n\n### Docs\n- Old docs\n"
    )
    (repo / "CHANGELOG.md").write_text(existing)
    _run(repo, "draft", "apply", "--base", "v1.0.0", "--version", "v1.1.0")
    text = (repo / "CHANGELOG.md").read_text()
    entry, rest = text.split("## [1.0.0]", 1)
    assert "### ⚠️ Breaking Changes\n- Dropped legacy API (breaking change)." in entry
    assert "### 🚀 Features\n- Added export endpoint.\n- Updated misc helper." in entry
    assert "### Docs\n- Write the guide." in entry
    assert "### Added" not in entry and "### Documentation" not in entry
    # The rest of the file is untouched.
    assert "## [1.0.0]" + rest == existing[existing.index("## [1.0.0]"):]
    # A configured title wins over the file's heading.
    _config(repo, {"changelog": {"sections": [{"id": "added", "title": "New"}]}})
    (repo / "CHANGELOG.md").write_text(existing)
    _run(repo, "draft", "apply", "--base", "v1.0.0", "--version", "v1.1.0")
    assert "### New\n- Added export endpoint." in (repo / "CHANGELOG.md").read_text()


def test_invalid_config_is_explained(repo: Path) -> None:
    _config(repo, {"conventional_commits": "strict"})
    result = _run(repo, "draft", "preview", "--base", "v1.0.0", check=False)
    assert result.returncode != 0
    assert 'expected "infer", "bucket" or "require"' in result.stderr
