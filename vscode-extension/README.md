# Verlato for VS Code

Diff-first release notes. Understands your code changes. Writes your releases.

Verlato drafts your changelog and GitHub release notes from the commits since your last
release, and lets you review them in the side bar. It is powered by the
[IntentumDiff](https://github.com/buchochelliq-labs/intentumdiff-core) semantic diff engine:
every changeset shows whether it is behavioural, additive, a refactoring or move, or
formatting only, and which symbols were added, removed, renamed or re-signatured. Changesets
with possible API breaks, protected-config changes, or commit messages that contradict the
review are routed to **needs-review**.

> **Powered by [IntentumDiff](https://github.com/buchochelliq-labs/intentumdiff-core)
> ([docs](https://buchochelliq-labs.github.io/intentumdiff-docs/)) and your agent.**
> IntentumDiff supplies the evidence; your agent supplies the words. Use Claude Code, Codex
> or GitHub Copilot through Verlato's MCP server, or a model of your choice, local by
> default.

![Drafting, reviewing and writing release notes in the Release Notes view](media/workflow.gif)

## What's new in 0.2.3

- **Release-note fragments:** **Verlato: Add a Release-Note Fragment...** (or a change's menu)
  walks you through the section and text and writes the fragment for you. Fragments show in the
  draft, labelled **Fragment** or **From a fragment**, can be opened or deleted there, and are
  used up when you write the changelog.
- **Schemas and data models decide the version:** in Terraform, protobuf and GraphQL files, a
  removed, renamed or newly required field, or a narrowed type, is a major change, and the notes
  say exactly what changed ("changed the type of `users.email` from `varchar(512)` to
  `varchar(255)`"). Other languages can be added with `semver_rules` in `verlato.json`.

## What's new in 0.2.2

- **First releases:** in a repository with no tags yet, **Since** offers **Start of history**,
  and a small untagged repository starts there, so the first commit is no longer left out.
- **Why a change is major:** hover over a change's **major change** label to see why it bumps
  the version that much, and which findings break callers.
- **Terraform and data models:** renamed resources, data sources, modules, variables, outputs
  and model columns are flagged as possible breaking changes for review, instead of reading as
  "Updated main.tf."
- **IntentumDiff 0.0.3b5:** files without a parser are reviewed as text, and renames and moves
  in declarative files are recognised more often. Cached reviews are redone when the parsers
  change.

## What's new in 0.2.1

- **Redesigned around draft, review, write.** A first-run screen with one **Draft release
  notes** button, review progress and filters, warnings on the change they concern, **Edit**
  in place, **Reword** with a model, and a pinned bar that writes the notes.
- **Release notes that read like release notes without a model:** "Rejected tasks with empty
  titles. Renamed `open_tasks` to `pending` (possible breaking change); added `overdue`."
  instead of the raw evidence.
- **No setup:** the native runtime downloads itself and is checked against the release's
  `SHA256SUMS`.
- **Readable in every theme:** `verlato.appearance` follows your VS Code theme, light or dark.
- A status bar item counts the changes that need review, and **Verlato: Get Started** walks
  through the flow.

| Before (0.2.0) | 0.2.1 |
|---|---|
| <img src="https://raw.githubusercontent.com/buchochelliq-labs/verlato-core/main/docs/assets/showcase/vscode-before-0.2.0-beta.1.png" width="280" alt="The Control view in 0.2.0"> | <img src="https://raw.githubusercontent.com/buchochelliq-labs/verlato-core/main/docs/assets/screenshots/vscode-control.png" width="280" alt="The Release Notes view in 0.2.1"> |

See [What's new in Verlato 0.2](https://buchochelliq-labs.github.io/verlato-core/whats-new/)
for more before-and-after examples.

## Features

![A change with what Verlato found in the code](media/semantic-review.png)

- **Release Notes view:** one button drafts the notes since your latest tag. Review each
  change with what Verlato found in the code; **Approve** it, **Edit** the line in place, or
  leave it out. A progress bar shows what still needs review.
- **Reword:** ask a model (local Ollama by default; or GitHub Models, the Codex or Claude Code
  CLIs, LiteLLM, or a plugin) for better wording in the tone you choose, and use the suggestion
  you like. Models see the semantic diff, never raw patches, unless you allow it.
- **Write:** add the release to `CHANGELOG.md` or a release file in one click.
- **Release-note fragments:** **Add a Release-Note Fragment...** writes a note in your own words
  to `changelog.d/`, for a new entry or a change in the draft. Fragments are labelled in the
  draft, open or delete from a change's menu, and are used and cleaned up when you write the
  changelog, as the CLI does.
- **Conventional Commits:** suggest a Conventional Commit message for any commit from its diff.
- **Releases, Repository and Activity Log views:** the notes as they will be written, the tags,
  branches and commits a range can start from, and every command and model call.
- **MCP:** start Verlato's MCP server for Copilot agent mode.
- Verlato's own colours by default; set `verlato.appearance` to `editor` to follow your VS Code
  theme, light or dark.

> **Pre-Release.** Verlato 0.2.3 is a pre-release (it runs Verlato 0.2.0-beta.4). Choose
> *Install Pre-Release Version* on this page.

## Requirements

Nothing else to install. The extension runs Verlato's native `verlato` program: when it finds
none on `PATH`, it downloads the bundle for your platform (Linux x64/arm64, macOS, Windows x64)
from the matching [GitHub release](https://github.com/buchochelliq-labs/verlato-core/releases),
checks it against the release's `SHA256SUMS`, and keeps it in its storage. To manage it
yourself, `pip install --pre verlato-core` or set **`verlato.cliPath`**, and turn off
`verlato.runtime.autoDownload`. Run **Verlato: Check IntentumDiff Engine** to check the
installation, and **Verlato: Download Runtime** to download it again.

## Getting started

1. Open a git repository and click the Verlato icon in the activity bar.
2. Click **Draft release notes**. The range starts at your latest tag; change **Since**,
   **Up to** or the version name first if you need to.
3. Review the changes, starting with **Needs review**.
4. Write the notes to **CHANGELOG.md** or the **Release file**.

**Verlato: Get Started** opens a short walkthrough.

## Settings

The most useful settings:

| Setting | Default | Purpose |
|---|---|---|
| `verlato.cliPath` | `verlato` | the `verlato` executable (`verlato`: find or download it) |
| `verlato.runtime.autoDownload` | `true` | download the native runtime when none is found |
| `verlato.diffEngine` | `intentumdiff` | `intentumdiff` semantic review, or `git` text patches |
| `verlato.modelProvider` | `ollama` | the model provider, or `configured` to use `verlato.json` |
| `verlato.ollamaModel` | `gemma4:latest` | the Ollama model |
| `verlato.modelPrivacy` | `metadata-only` | what models may see |
| `verlato.suggestionTone` | `release-note` | `release-note`, `concise`, `technical` or `customer-facing` |
| `verlato.appearance` | `verlato` | `verlato` colours, or `editor` to follow the VS Code theme |

Every setting and command is described in the
[VS Code extension guide](https://buchochelliq-labs.github.io/verlato-core/guide/vscode/).

## Documentation

<https://buchochelliq-labs.github.io/verlato-core/>: getting started, the full user guide,
and the reference for the CLI, configuration and protocols.

## Feedback

Verlato is in beta. Report a bug, a release-notes draft that was wrong or unclear, or an idea on
[GitHub](https://github.com/buchochelliq-labs/verlato-core/issues/new/choose); each kind has its own form.

## Development

From the repository's `vscode-extension/` directory:

```sh
npm ci
npm run build
npm test
npx @vscode/vsce package
```

Press **F5** from the repository root to start an Extension Development Host. See
[Building from source](https://buchochelliq-labs.github.io/verlato-core/technical/building/#the-vs-code-extension).

## License

Apache-2.0. See [LICENSE](LICENSE).
