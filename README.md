# Verlato

**Release notes you can trust, drafted from what your code actually changed.**

Verlato reads the commits between two refs, groups them into pull-request-sized changesets,
works out what each one did, and drafts a changelog entry and GitHub release notes for you to
review and apply. It is powered by the [IntentumDiff](https://github.com/buchochelliq-labs/intentumdiff-core)
semantic diff engine: every commit is reviewed structurally, so Verlato knows whether a change
is behavioural, additive, a refactoring or move, or formatting only, and which functions,
methods and classes were added, removed, renamed or re-signatured. A vague `wip` commit that
renames a public function is flagged as a possible breaking change.

Use it from the **command line**, the **VS Code extension** or any **MCP client**. Models are
optional and local by default; they see the semantic diff, never your raw patches, unless you
allow it.

**Documentation: <https://buchochelliq-labs.github.io/verlato-core/>**

> **Powered by [IntentumDiff](https://github.com/buchochelliq-labs/intentumdiff-core)
> ([docs](https://buchochelliq-labs.github.io/intentumdiff-docs/)) and your agent.**
> IntentumDiff supplies the evidence: what each commit actually changed. Your agent supplies
> the words: Claude Code, Codex, GitHub Copilot or any other
> [MCP client](https://buchochelliq-labs.github.io/verlato-core/guide/mcp/), or a
> [model of your choice](https://buchochelliq-labs.github.io/verlato-core/guide/models/),
> local by default.

![Drafting, reviewing and writing release notes in the Verlato VS Code view](docs/assets/recordings/vscode-workflow.gif)

## What's new in 0.2

- **Release notes that read like release notes, with no model.** Each line is written from the
  title and the semantic review, and a vague `wip` commit is described by what it did:

  | Before (the evidence, word for word) | 0.2 |
  |---|---|
  | `fix: reject tasks with empty titles: IntentumDiff semantic review: additive changes only; 1 file(s) reviewed; groups: meaningful:4, refactoring:1, noise:1; added: overdue; renamed: open_tasks -> pending; …` | ``Rejected tasks with empty titles. Renamed `open_tasks` to `pending` (possible breaking change); added `overdue`.`` |

- **One line per pull request, titled like the pull request**, not `Merge pull request #12 from …`,
  and ranges that start right after a squash-merged release.
- **A VS Code view built around draft, review, write:** one button to draft, warnings on the
  change they concern, Edit in place, Reword with a model, and a pinned bar that writes
  `CHANGELOG.md`.

  | 0.2.0-beta.1 | 0.2 |
  |---|---|
  | <img src="docs/assets/showcase/vscode-before-0.2.0-beta.1.png" width="300" alt="The Control view before the redesign"> | <img src="docs/assets/screenshots/vscode-control.png" width="300" alt="The Release Notes view in 0.2"> |

- **Your changelog's own sections:** rename, merge, reorder and hide sections, keep the
  headings your `CHANGELOG.md` already uses, write notes by hand in `changelog.d/`
  (`verlato fragment new`), require Conventional Commits, and get stats with
  `draft json --stats`.
- **One native program**, about three times faster than the old Python implementation on a
  real 28-commit range, with wheels, release bundles and the extension for Linux, macOS and
  Windows.

More, with real before-and-after output:
[What's new in Verlato 0.2](https://buchochelliq-labs.github.io/verlato-core/whats-new/).

## Install

Verlato 0.2.0-beta.2 is a **pre-release**, so installers need to be told to accept it:

```sh
pip install --pre verlato-core   # CPython 3.12+; Linux, macOS, Windows (PyPI: 0.2.0b2)
```

The VS Code extension is on the Visual Studio Marketplace and Open VSX as a **Pre-Release**
version: choose *Switch to Pre-Release Version* on its page (or *Install Pre-Release*).

Or download a self-contained bundle (the `verlato` executable plus its parser bundle) for your
platform from [GitHub Releases](https://github.com/buchochelliq-labs/verlato-core/releases), or
[build from source](https://buchochelliq-labs.github.io/verlato-core/technical/building/).
The VS Code extension is in [`vscode-extension/`](vscode-extension/).

## Quickstart

From inside a git repository with at least one tag:

```sh
verlato draft preview --from-latest-tag --version v1.1.0
```

![Previewing and applying release notes with the verlato command line](docs/assets/recordings/cli-draft.gif)

Then review the items, apply the notes, and record the release:

```sh
verlato draft json --from-latest-tag                                 # items, evidence, semantic review
verlato draft review --from-latest-tag --id <item-id> --status accepted --summary "..."
verlato draft apply --from-latest-tag --version v1.1.0 --target changelog
git tag -a v1.1.0 -m v1.1.0
verlato generate --base <previous-tag> --head v1.1.0
verlato state mark-published --version v1.1.0 --all-unpublished
```

Write a note by hand, or shape the sections, and preview again:

```sh
verlato fragment new --pr 12 --section added "Export a board as CSV, including each task's tags."
verlato draft json --from-latest-tag --stats    # per-section counts, suggested SemVer bump
```

Want better wording? Run a local [Ollama](https://ollama.com) model and try
`verlato draft suggest --from-latest-tag --all-visible --preview`, or connect an agent such as
Claude Code, Codex or GitHub Copilot to `verlato serve`
([the MCP server](https://buchochelliq-labs.github.io/verlato-core/guide/mcp/)).

## Learn more

- [What's new in 0.2](https://buchochelliq-labs.github.io/verlato-core/whats-new/)
- [Getting started](https://buchochelliq-labs.github.io/verlato-core/getting-started/)
- User guide: [the command line](https://buchochelliq-labs.github.io/verlato-core/guide/cli/),
  [the VS Code extension](https://buchochelliq-labs.github.io/verlato-core/guide/vscode/),
  [changelog sections and fragments](https://buchochelliq-labs.github.io/verlato-core/guide/changelog/),
  [models](https://buchochelliq-labs.github.io/verlato-core/guide/models/),
  [privacy modes](https://buchochelliq-labs.github.io/verlato-core/guide/privacy/),
  [the MCP server](https://buchochelliq-labs.github.io/verlato-core/guide/mcp/)
- Reference: [CLI](https://buchochelliq-labs.github.io/verlato-core/reference/cli/),
  [`verlato.json`](https://buchochelliq-labs.github.io/verlato-core/reference/configuration/),
  [environment variables](https://buchochelliq-labs.github.io/verlato-core/reference/environment/),
  [Python API](https://buchochelliq-labs.github.io/verlato-core/reference/python/)
- Technical guide: [architecture](https://buchochelliq-labs.github.io/verlato-core/technical/architecture/),
  [semantic evidence](https://buchochelliq-labs.github.io/verlato-core/technical/semantic-evidence/),
  [extension points](https://buchochelliq-labs.github.io/verlato-core/technical/extending/)

The documentation's source is in [`docs/`](docs/); build it with
`pip install zensical==0.0.74 && zensical build --strict`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). In short: `cargo test --workspace`, `pytest` (after
`pip install -e '.[dev]'`) and `npm test` in `vscode-extension/`.

## License and open core

Verlato is licensed under the [Apache License, Version 2.0](LICENSE); see also
[NOTICE](NOTICE). Releases before the relicensing were published under the MIT License.

Verlato is open core: everything one developer needs is here and free. Team and organisation
features are built separately on core's public extension points; see
[Open core](https://buchochelliq-labs.github.io/verlato-core/open-core/).
