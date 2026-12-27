# Changelog sections and fragments

Out of the box Verlato writes [Keep a Changelog](https://keepachangelog.com/)-style entries:
one section per kind of change, in a fixed order, under built-in titles. This page shows how
to make the notes match your project: rename, merge, reorder or hide sections, keep the
headings your changelog already uses, write notes by hand with fragments, and decide what
happens to commits that don't follow Conventional Commits.

## Sections

Every change item has a **kind** (see [Concepts](concepts.md#from-commits-to-release-notes)).
Unconfigured, each kind is its own section:

| Kind | Title | Kind | Title |
|---|---|---|---|
| `breaking` | Breaking Changes | `documentation` | Documentation |
| `added` | Added | `performance` | Performance |
| `changed` | Changed | `refactoring` | Refactoring |
| `deprecated` | Deprecated | `tests` | Tests |
| `removed` | Removed | `build` | Build |
| `fixed` | Fixed | `internal` | Internal |
| `security` | Security | `other` | Other |

`changelog.sections` in `verlato.json` changes that. Each entry is a section id, or an object
with an `id`, an optional `title` and optional `aliases`: other kinds (or their synonyms, such
as `feat` for `added`) that are listed in the same section. Listed sections come first, in
the order given; kinds you don't list keep their own section, after them, in the built-in
order. `changelog.hide` leaves sections out of the rendered notes (their items still appear
in `draft json`, in a section marked `"hidden": true`).

```json
{
  "changelog": {
    "sections": [
      {"id": "features", "title": "✨ Features", "aliases": ["added"]},
      {"id": "fixed", "title": "🐛 Bug Fixes"},
      {"id": "maintenance", "title": "🧹 Maintenance", "aliases": ["refactoring", "build", "internal"]}
    ],
    "hide": ["tests", "documentation"]
  }
}
```

```text
### Breaking Changes
- Dropped the legacy API (breaking change).

### ✨ Features
- Added the export endpoint.

### 🐛 Bug Fixes
- Fixed handling of empty exports.

### 🧹 Maintenance
- Updated the build scripts.
```

In the demo repository, sections like these and a fragment for PR 12 give:

![Custom sections and a fragment in the taskboard demo](../assets/screenshots/cli-changelog-sections.png)

**Breaking changes are protected.** They are listed first unless you place their section
yourself, and a section that holds them can't be hidden: `"hide": ["breaking"]` is a
configuration error. A fragment can't move a breaking change into another section either, so
every breaking change is listed under its breaking-changes heading and counted as `major` in
the draft stats.

## Keeping your changelog's headings

When `draft apply` writes into an existing `CHANGELOG.md`, it looks at the section headings
already in the file and reuses them for the matching sections of the new entry: a project
that writes `### 🚀 Features` and `### 🐛 Bug Fixes` keeps getting those, not `### Added` and
`### Fixed`. A heading is matched to a kind by its words ("Features", "Bug Fixes", "Breaking
Changes", "Docs"), ignoring emoji and punctuation. A `title` set in `changelog.sections` wins
over the file's heading. Everything else in the file is left byte for byte as it was.

## Fragments

A fragment is a small Markdown file, written by a person, that describes a change in the
release notes. Fragments live in `changelog.d/` (set `changelog.fragments.directory` to use
another folder, such as `.changes`). The text is the release-note entry; optional front
matter says which change it describes and how:

```markdown
---
section: added        # the change kind (and so its section); synonyms like feat work
pr: 12                # the pull request it describes
commit: 3f2a9c1       # or a commit of the change (at least 7 hex digits)
breaking: false       # true marks the change as breaking
mode: replace         # replace (default) the inferred summary, or append to it
---
Export a board as CSV, including each task's tags.
```

Towncrier-style names work without front matter: `12.fixed.md` describes PR 12 and files it
under Fixed.

A fragment can also be written the way a changelog section is, with no front matter: a
heading that names the section, then its entries. Each list item (or paragraph) is an entry
of its own, in the heading's section. This is the format of repositories that name fragments
`<date>-<a-few-words>.md`:

```markdown
### Fixed

- Empty boards export a header row.
- Exports keep the board's column order.
```

The heading can be of any level and may use a synonym or your changelog's own wording
(`## Bug Fixes`, `### Features`). Several headings in one file each start a section. Front
matter, when there is some, still applies to every entry, and its `section` wins over the
heading. A heading that names no section (`### Export`) leads its entries' text instead
(`Export: Boards export as CSV.`), and their section is `changed` unless front matter says
otherwise. In `fragment list`, the entries after a file's first carry `entry` (1, 2, ...);
`draft apply` deletes or archives the file once, whichever entries it used.

- A fragment that names a PR or commit in the range **replaces** that change's summary (or,
  with `mode: append`, follows it), and its `section` sets the change's section.
- Any other fragment becomes a **standalone entry**, with an `fr_…` id that can be reviewed
  like any other item.
- `draft json` shows which fragments shaped each item (`fragments`), the summary source
  becomes "Release-note fragment (…)", and the document lists every fragment it used.

Write one from the command line, or from the extension through the service's `fragment.new`:

```sh
verlato fragment new --pr 12 --section fixed "Handle empty exports."
verlato fragment new --commit 3f2a9c1 --append "Empty boards export a header row."
verlato fragment list
```

In VS Code, **Add a Release-Note Fragment...** asks the same questions and writes the file through the
runtime; the draft labels fragments and can open or delete them (see
[the VS Code guide](vscode.md#release-note-fragments)).

When `draft apply` writes a `changelog`-format target, the fragments the draft used are
**deleted** (the default), **archived** to `changelog.d/archive/<version>/`, or **kept**:

```json
{"changelog": {"fragments": {"directory": "changelog.d", "on_apply": "archive"}}}
```

`README.md`, `template.md` and dotfiles in the folder are ignored, so you can keep notes for
contributors there.

## Which evidence wins

For an item's section and summary, Verlato uses the first of these that applies:

1. **Release-note fragments**, written by a person.
2. **Conventional Commits** authored in the changeset (`feat:`, `fix!:`, …), then intents a
   model inferred for low-signal commits when `commit_intent_inference` is on.
3. **PR labels** that name a kind, such as `fix`, `feature`, `docs`, `security` or
   `breaking-change` (`bug` and `enhancement` don't name one).
4. **The semantic diff**: whether the change is behavioural, additive or a refactoring. It
   also caps confidence and flags possible API breaks.
5. **File status and paths**: added or deleted files. A change that touches only
   documentation or only tests is filed under Documentation or Tests whatever the levels
   above say, unless it is breaking or a security change.
6. **Model suggestions**, which can improve the wording and help classify low-confidence
   items, but never decide on their own.

One rule holds at every level: a breaking change stays a breaking change. A reviewer's edit
(`draft review --summary`) always wins over all of these for the summary.

## Histories without Conventional Commits

`conventional_commits` decides what happens to a change that has neither a Conventional
Commit message nor a PR label that names its kind:

| Value | Effect |
|---|---|
| `infer` (default) | classify it from file statuses, paths and the semantic diff |
| `bucket` | list it under Other (breaking and security changes keep their section) |
| `require` | classify it as `infer` does, but flag it; `draft apply` refuses until each flagged change is accepted, edited or hidden, or a fragment describes it |

Flagged changes carry the commit signal `unconventional` and appear in the draft stats.

## Draft stats

`verlato draft json --stats` (or `"stats": true` in the service's `draft.get`) adds a `stats`
object: item counts (all, visible, hidden), each section's count and whether it is rendered,
counts by SemVer impact and the suggested version bump, the number of pull requests and
fragments, where each visible summary came from (`fragment`, `human`, `model`, `prose`,
`evidence`), and the ids of changes flagged by `conventional_commits`. See
[Output formats](../reference/output-formats.md#draft-stats).

![Draft stats for the demo draft](../assets/screenshots/cli-draft-stats.png){ width="520" }
