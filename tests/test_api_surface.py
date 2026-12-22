"""Possible API breaks only for symbols callers can see, and release mechanics as Internal.

End to end through the installed package with the IntentumDiff engine, on small synthetic
repositories: a VS Code extension (whose API is its manifest) and a TypeScript library (whose
API is what it exports).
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


def _commit(repo: Path, message: str, files: dict[str, str]) -> None:
    for path, content in files.items():
        (repo / path).parent.mkdir(parents=True, exist_ok=True)
        (repo / path).write_text(content)
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", message)


def _manifest(version: str = "0.0.5", commands: tuple[str, ...] = ("demo.run",), events: bool = True,
              grouped: bool = False) -> str:
    properties = {"demo.mode": {"type": "string", "default": "a"}}
    configuration: object = (
        [{"title": "General", "properties": properties}, {"title": "Advanced", "properties": {}}]
        if grouped
        else {"title": "Demo", "properties": properties}
    )
    manifest = {
        "name": "demo",
        "version": version,
        "engines": {"vscode": "^1.74.0"},
        "main": "./out/extension.js",
        "contributes": {
            "commands": [{"command": c, "title": c} for c in commands],
            "configuration": configuration,
        },
    }
    if events:
        manifest["activationEvents"] = [f"onCommand:{c}" for c in commands]
    return json.dumps(manifest, indent=2) + "\n"


def _lock(version: str) -> str:
    return json.dumps({"name": "demo", "version": version, "lockfileVersion": 3,
                       "packages": {"": {"name": "demo", "version": version}}}, indent=2) + "\n"


_EXTENSION = """\
import * as vscode from 'vscode';

export function activate(context: vscode.ExtensionContext) {
  const option = 'a';
  context.subscriptions.push(vscode.commands.registerCommand('demo.run', () => run(option)));
}

export function run(option: string): string {
  return new Explainer().explain(option);
}

class Explainer {
  private ensureConsent(host: string): boolean {
    return host.length > 0;
  }
  explain(text: string): string {
    return this.ensureConsent(text) ? text : '';
  }
}
"""


@pytest.fixture
def extension(tmp_path: Path) -> Path:
    repo = tmp_path / "extension"
    repo.mkdir()
    _git(repo, "init", "-q", "-b", "main")
    _commit(repo, "init", {
        "package.json": _manifest(),
        "package-lock.json": _lock("0.0.5"),
        "CHANGELOG.md": "# Changelog\n\n## Unreleased\n\n- Things.\n",
        "src/extension.ts": _EXTENSION,
    })
    _git(repo, "tag", "v0.0.5")
    # A local rename, a private method's new signature, and an exported function renamed: none
    # of them is an API of an extension.
    _commit(repo, "Ask for consent per host (#1)", {
        "src/extension.ts": _EXTENSION.replace("const option = 'a';", "const type = 'a';")
        .replace("run(option))", "run(type))")
        .replace("ensureConsent(host: string)", "ensureConsent(host: string, origin: string)")
        .replace("this.ensureConsent(text)", "this.ensureConsent(text, text)"),
    })
    _commit(repo, "Group the settings into sections (#2)", {"package.json": _manifest(grouped=True)})
    _commit(repo, "Prepare 0.0.6: version bump (#3)", {
        "package.json": _manifest("0.0.6", grouped=True),
        "package-lock.json": _lock("0.0.6"),
        "CHANGELOG.md": "# Changelog\n\n## 0.0.6\n\n- Things.\n",
    })
    _commit(repo, "Drop activation events VS Code derives (#4)", {
        "package.json": _manifest("0.0.6", grouped=True, events=False),
        "test/activation.test.ts": "it('activates', () => {});\n",
    })
    _commit(repo, "Rename the run command (#5)", {
        "package.json": _manifest("0.0.6", ("demo.start",), events=False, grouped=True),
    })
    return repo


def _items(repo: Path, base: str, **env: str) -> dict[int, dict]:
    run_env = {key: value for key, value in os.environ.items() if not key.startswith("VERLATO_")}
    run_env.update({
        "VERLATO_MODEL_PROVIDER": "stub",
        "VERLATO_DIFF_ENGINE": "intentumdiff",
        "VERLATO_SEMANTIC_CACHE_PATH": "off",
        "VERLATO_STATE_PATH": str(repo.parent / f"state-{repo.name}.json"),
        "VERLATO_GITHUB_LOOKUP": "off",
        **env,
    })
    result = subprocess.run(
        [sys.executable, "-m", "verlato", "draft", "json", "--base", base],
        cwd=repo, env=run_env, capture_output=True, text=True, timeout=600,
    )
    assert result.returncode == 0, result.stderr[-2000:]
    draft = json.loads(result.stdout)
    return {
        item["pr_number"]: {**item, "section": section["title"]}
        for section in draft["sections"]
        for item in section["items"]
    }


def _breaks(item: dict) -> bool:
    return "semantic:api-break-candidate" in item["commit_signals"]


def test_an_extensions_api_is_its_manifest(extension: Path):
    items = _items(extension, "v0.0.5")
    # Locals, private methods and the extension's code are no API; regrouped settings and a
    # removed `## Unreleased` heading are not either.
    for number in (1, 2, 3, 4):
        assert not _breaks(items[number]), (number, items[number]["evidence_summary"])
        assert "possible" not in items[number]["summary"], items[number]["summary"]
    # Renaming a contributed command is the extension's breaking change.
    assert _breaks(items[5]), items[5]["evidence_summary"]
    assert "Renamed `demo.run` to `demo.start` (possible breaking change)" in items[5]["summary"]


def test_release_mechanics_are_internal(extension: Path):
    items = _items(extension, "v0.0.5")
    for number in (3, 4):
        assert items[number]["section"] == "Internal", items[number]
        assert items[number]["semver"] == "none"
        assert "release-mechanics" in items[number]["commit_signals"]
    # A real change of the manifest is not.
    assert items[5]["section"] != "Internal"


_LIBRARY = """\
export function render(a: number): number {
  return helper(a);
}

function helper(a: number): number {
  const doubled = a * 2;
  return doubled;
}
"""


def test_a_librarys_api_is_what_it_exports(tmp_path: Path):
    repo = tmp_path / "library"
    repo.mkdir()
    _git(repo, "init", "-q", "-b", "main")
    _commit(repo, "init", {"src/index.ts": _LIBRARY})
    _git(repo, "tag", "v1")
    _commit(repo, "Tidy the helper (#1)", {
        "src/index.ts": _LIBRARY.replace("function helper(a: number)", "function helper(a: number, b = 0)")
        .replace("const doubled = a * 2;\n  return doubled;", "const twice = a * 2;\n  return twice + b;"),
    })
    _commit(repo, "Change render (#2)", {
        "src/index.ts": _LIBRARY.replace("render(a: number)", "render(a: number, b: number)")
        .replace("function helper(a: number)", "function helper(a: number, b = 0)")
        .replace("const doubled = a * 2;\n  return doubled;", "const twice = a * 2;\n  return twice + b;"),
    })
    items = _items(repo, "v1")
    assert not _breaks(items[1]), items[1]["evidence_summary"]
    assert _breaks(items[2]), items[2]["evidence_summary"]
    # `public_api: false` says there is no API at all.
    (repo / "verlato.json").write_text(json.dumps({"public_api": False}))
    assert not _breaks(_items(repo, "v1")[2])
