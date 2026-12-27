"""IntentumDiff 0.0.3 behaviours Verlato relies on, end to end through the installed package.

Each test commits a small change to a scratch repository and checks the semantic evidence the
native runtime derives from the engine's review: signature changes (core #297), cross-file
moves (core #298/#250), and the size limits for very large files (core #301).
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


def _repo(tmp_path: Path, before: dict[str, str], after: dict[str, str | None]) -> Path:
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q")
    for path, content in before.items():
        (repo / path).parent.mkdir(parents=True, exist_ok=True)
        (repo / path).write_text(content)
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", "init")
    _git(repo, "tag", "v1.0.0")
    for path, content in after.items():
        if content is None:
            (repo / path).unlink()
        else:
            (repo / path).parent.mkdir(parents=True, exist_ok=True)
            (repo / path).write_text(content)
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", "change")
    return repo


def _semantic(repo: Path, **env: str) -> dict:
    run_env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    run_env.update({
        "VERLATO_DIFF_ENGINE": "intentumdiff",
        "VERLATO_MODEL_PROVIDER": "stub",
        "VERLATO_SEMANTIC_CACHE_PATH": "off",
        **env,
    })
    result = subprocess.run(
        [sys.executable, "-m", "verlato", "scan", "--base", "v1.0.0"],
        cwd=repo, env=run_env, capture_output=True, text=True, timeout=300,
    )
    assert result.returncode == 0, result.stderr[-2000:]
    items = json.loads(result.stdout)
    assert len(items) == 1, items
    return items[0]["evidence"]["diff_summary"]["semantic"]


_FETCH = "def fetch(limit, page=1):\n    return [limit, page]\n"


@pytest.mark.parametrize(
    ("signature", "verdict", "extended", "changed"),
    [
        ("def fetch(limit, page=1, offset=0):", "additive", ["fetch in api.py"], []),
        ("def fetch(limit, page=1, **options):", "additive", ["fetch in api.py"], []),
        ("def fetch(limit, page, offset=0):", "behavioral", [], ["fetch in api.py"]),
        ("def fetch(offset=0, limit=10, page=1):", "behavioral", [], ["fetch in api.py"]),
    ],
)
def test_signature_changes_come_from_the_engine(tmp_path: Path, signature, verdict, extended, changed):
    new = _FETCH.replace("def fetch(limit, page=1):", signature)
    semantic = _semantic(_repo(tmp_path, {"api.py": _FETCH}, {"api.py": new}))
    assert semantic["refactorings"] == ["CHANGE_SIGNATURE"]
    assert semantic["extended_signatures"] == extended
    assert semantic["signature_changes"] == changed
    # A parameter-shape change is never reported as a behavior-preserving refactoring.
    assert semantic["verdict"] == verdict
    assert semantic["meaningful_files"] == ["api.py"] and semantic["refactor_only_files"] == []


_UTILS = 'def parse_date(s):\n    return s.split("-")\n\n\ndef slug(s):\n    return s.lower()\n'
_DATES = 'def today():\n    return "2026"\n'


@pytest.mark.parametrize("enabled", ["0", "1"])
def test_cross_file_moves_are_opt_in(tmp_path: Path, enabled: str):
    repo = _repo(
        tmp_path,
        {"shop/utils.py": _UTILS, "shop/dates.py": _DATES},
        {"shop/utils.py": "def slug(s):\n    return s.lower()\n",
         "shop/dates.py": _DATES + '\n\ndef parse_date(s):\n    return s.split("-")\n'},
    )
    semantic = _semantic(repo, VERLATO_SEMANTIC_CROSS_FILE=enabled)
    if enabled == "0":
        assert semantic["cross_file"] == []
        return
    assert [(c["change_type"], c["symbol_name"], c["symbol_kind"], c["old_file"], c["new_file"])
            for c in semantic["cross_file"]] == [
        # Top-level names lose the engine's synthetic `module.` qualifier (core #311).
        ("MOVE_TO_MODULE", "parse_date", "function", "shop/utils.py", "shop/dates.py"),
    ]
    assert "cross-file: parse_date (move to module)" in semantic["summary"]


def test_large_files_are_too_large_until_the_limit_is_raised(tmp_path: Path):
    functions = [f"def f{i}(a, b):\n    if a > b:\n        return a * {i} + b\n    return b - {i}\n" for i in range(2500)]
    before = "".join(functions)
    functions[17] = functions[17].replace("a * 17", "a * 71")
    repo = _repo(tmp_path, {"big.py": before}, {"big.py": "".join(functions)})

    default = _semantic(repo)
    assert default["files_unreviewed"] == 1 and not default["complete"]
    assert default["unreviewed"][0]["kind"] == "too_large"

    raised = _semantic(repo, VERLATO_SEMANTIC_MAX_NODES="200000")
    assert raised["complete"] and raised["files_reviewed"] == 1
    assert raised["meaningful_files"] == ["big.py"]


@pytest.mark.parametrize(
    ("path", "before", "after"),
    [
        ("cfg/settings.yaml", "a:\n  b: 1\n", "a:\n  b: [1, \n"),
        ("data.xml", "<a>\n  <b>1</b>\n</a>\n", "<a>\n  <b>1</b\n"),
    ],
)
def test_files_the_parser_cannot_read_are_parse_errors(tmp_path: Path, path: str, before: str, after: str):
    """A half-typed file has a parser but no tree (core #314): `parse_error`, not `no_parser`."""
    semantic = _semantic(_repo(tmp_path, {path: before}, {path: after}))
    assert semantic["files_unreviewed"] == 1 and not semantic["complete"]
    [unreviewed] = semantic["unreviewed"]
    assert unreviewed["path"] == path
    assert unreviewed["kind"] == "parse_error", unreviewed
    assert "plugin returned error (new)" in unreviewed["reason"]


_TERRAFORM = """resource "aws_instance" "web" {
  ami           = "ami-123"
  instance_type = "t3.micro"
}

output "ip" {
  value = aws_instance.web.public_ip
}
"""


def _draft(repo: Path, format: str, **env: str) -> str:
    run_env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    run_env.update({
        "VERLATO_DIFF_ENGINE": "intentumdiff",
        "VERLATO_MODEL_PROVIDER": "stub",
        "VERLATO_SEMANTIC_CACHE_PATH": "off",
        **env,
    })
    result = subprocess.run(
        [sys.executable, "-m", "verlato", "draft", format, "--base", "v1.0.0"],
        cwd=repo, env=run_env, capture_output=True, text=True, timeout=300,
    )
    assert result.returncode == 0, result.stderr[-2000:]
    return result.stdout


def _draft_items(repo: Path, **env: str) -> list[dict]:
    draft = json.loads(_draft(repo, "json", **env))
    return [item for section in draft["sections"] for item in section["items"]]


def _terraform_rename(tmp_path: Path) -> Path:
    renamed = _TERRAFORM.replace('"web"', '"app"').replace("aws_instance.web", "aws_instance.app")
    added = renamed + '\nresource "aws_s3_bucket" "logs" {\n  bucket = "logs"\n}\n'
    return _repo(tmp_path, {"main.tf": _TERRAFORM}, {"main.tf": added})


def test_terraform_renames_are_possible_api_breaks_without_rules(tmp_path: Path):
    """Issue #23: a renamed Terraform resource is named by its address and flagged."""
    repo = _terraform_rename(tmp_path)
    semantic = _semantic(repo, VERLATO_SEMVER_RULES="off")
    assert semantic["renamed_symbols"] == ["aws_instance.web -> aws_instance.app in main.tf"]
    assert semantic["added_symbols"] == ["aws_s3_bucket.logs in main.tf"]
    assert "non_api_symbols" not in semantic
    assert "model_changes" not in semantic
    assert "possible API break" in semantic["summary"]
    [item] = _draft_items(repo, VERLATO_SEMVER_RULES="off")
    assert "(possible breaking change)" in item["summary"]
    assert item["status"] == "needs-review"
    assert "`aws_instance.web` renamed to `aws_instance.app` may break callers" in item["bump_reason"]


def test_terraform_renames_are_major_under_the_default_rules(tmp_path: Path):
    """Issue #24: the built-in `hcl` ruleset decides a renamed resource is a major change."""
    repo = _terraform_rename(tmp_path)
    semantic = _semantic(repo)
    findings = [(c["symbol"], c["rule"], c["bump"]) for c in semantic["model_changes"]]
    assert findings == [
        ("aws_instance.app", "renamed", "major"),
        ("aws_s3_bucket.logs", "added", "minor"),
    ]
    assert semantic["model_changes"][0]["old_symbol"] == "aws_instance.web"
    assert semantic["rule_bump"] == "major"
    assert "possible API break" not in semantic["summary"]
    [item] = _draft_items(repo)
    assert item["semver"] == "major"
    assert item["summary"] == "Renamed `aws_instance.web` to `aws_instance.app`; added `aws_s3_bucket.logs`."
    assert item["bump_reason"] == (
        "Major bump: a breaking change (semver rules); `aws_instance.web` renamed to `aws_instance.app`."
    )


_SCHEMA = """table "users" {
  schema = schema.public
  column "email" {
    type = varchar(512)
    null = false
  }
  column "display_name" {
    type = text
  }
}
"""


def _schema_history(tmp_path: Path) -> Path:
    """The issue #24 history, in an HCL schema: three `wip` commits after the tag."""
    repo = _repo(tmp_path, {"schema.hcl": _SCHEMA}, {"schema.hcl": _SCHEMA.replace("display_name", "full_name")})
    _git(repo, "commit", "-q", "--amend", "-m", "wip")
    narrowed = _SCHEMA.replace("display_name", "full_name").replace("varchar(512)", "varchar(255)")
    (repo / "schema.hcl").write_text(narrowed)
    _git(repo, "commit", "-q", "-am", "wip")
    nickname = '  column "nickname" {\n    type = text\n    null = true\n  }\n'
    (repo / "schema.hcl").write_text(narrowed.replace('  column "email" {', nickname + '  column "email" {'))
    _git(repo, "commit", "-q", "-am", "wip")
    return repo


def test_schema_changes_set_the_release_level_and_say_why(tmp_path: Path):
    """Issues #24 and #25: added, renamed and narrowed columns, end to end."""
    repo = _schema_history(tmp_path)
    (repo / "verlato.json").write_text(json.dumps({"semver_rules": {"hcl": "declarative"}}))
    [item] = _draft_items(repo)
    assert item["semver"] == "major"
    assert item["summary"] == (
        "Renamed `users.display_name` to `users.full_name`; changed the type of `users.email` "
        "from `varchar(512)` to `varchar(255)`; added `users.nickname`."
    )
    assert item["bump_reason"] == (
        "Major bump: a breaking change (semver rules); `users.display_name` renamed to "
        "`users.full_name`; `users.email` type narrowed."
    )
    preview = _draft(repo, "preview")
    assert (
        "- Renamed `users.display_name` to `users.full_name`; changed the type of `users.email` from "
        "`varchar(512)` to `varchar(255)`; added `users.nickname`. Major bump: `users.display_name` "
        "renamed to `users.full_name`; `users.email` type narrowed."
    ) in preview


def test_semver_rules_are_configurable(tmp_path: Path):
    """Issue #24: `semver_rules` levels override the preset, and a language can be turned off."""
    repo = _schema_history(tmp_path)
    (repo / "verlato.json").write_text(json.dumps({
        "semver_rules": {"hcl": {"bumps": {"renamed": "minor", "type_narrowed": "minor"}}},
    }))
    [item] = _draft_items(repo)
    assert item["semver"] == "minor"
    assert item["bump_reason"] == (
        "Minor bump: a behaviour change (semver rules); `users.display_name` renamed to "
        "`users.full_name`; `users.email` type narrowed; optional `users.nickname` added."
    )
    (repo / "verlato.json").write_text(json.dumps({"semver_rules": {"hcl": "off"}}))
    assert "model_changes" not in _semantic(repo)


def test_breaking_items_explain_their_bump(tmp_path: Path):
    """Issue #25: the note marks the finding that breaks callers, and the item says why."""
    before = 'def display_name(user):\n    return user["name"]\n'
    after = 'def full_name(user):\n    return user["name"]\n\n\ndef nickname(user):\n    return ""\n'
    repo = _repo(tmp_path, {"users.py": before}, {"users.py": after})
    _git(repo, "commit", "-q", "--amend", "-m", "refactor!: wip")
    [item] = _draft_items(repo)
    assert item["semver"] == "major"
    assert item["bump_reason"] == (
        "Major bump: a breaking change (marked by its commit or PR); "
        "`display_name` renamed to `full_name`."
    )
    assert "`display_name` to `full_name` (breaking change)" in item["summary"]
    assert "possible breaking change" not in item["summary"]
