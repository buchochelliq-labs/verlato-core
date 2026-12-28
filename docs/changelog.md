# Changelog

Notable changes to Verlato, newest first. The repository's own `CHANGELOG.md` also holds the
release notes Verlato drafted for itself while it was developed.

## Unreleased

### Added
- The `codex-cli` and `claude-code` providers record how many tokens each call used:
  `prompt_tokens`, `completion_tokens` and, where the command says it, `cached_tokens`, the part of
  `prompt_tokens` that was read from or written to a cache. Codex runs with `--json` for this. A count
  that a command does not give is left out, never zero.
- Release notes from a history that isn't git: `--revisions FILE` reads the range from a revisions
  file (`verlato.revisions.v1`) that lists the revisions oldest first, with their id, author, date,
  message, changed files and tags. A file's content at a revision comes from a folder per revision
  (`--revision-dirs`, or the file's `read.dirs`; the changed files can then be left out and are
  found by comparing the folders) or from a read command (`--read-cmd 'hg cat -r {rev} -- {path}'`),
  which runs without a shell: the command line is split with shell quoting rules first, and `{rev}`
  and `{path}` are replaced inside their own arguments. `--base`, `--head`, `--from-latest-tag`,
  `--from-root` and `--or-root` work on the supplied revisions and tags, and the IntentumDiff and
  `git` engines, grouping, classification and the SemVer bump give the same release notes as a git
  run on the same changes. It works with `scan`, `generate`, `reconcile`, every `draft` command and
  `commit conventional`, and the editor service takes `revisions`, `revision_dirs` and
  `read_command` parameters; `handoff` and the MCP server still read git. The guide has Mercurial
  and plain-folder examples (#27).

### Changed
- The `claude-code` provider runs Claude Code with no tools and no MCP servers (`--tools ""` and
  `--strict-mcp-config`), because a question needs neither. Each call sends far fewer tokens, and no
  longer connects to the MCP servers you have set up. A Claude Code that is too old for these options
  gives an error that says to update it.
- `model-kit`, the crate that calls models, has [its own repository](https://github.com/buchochelliq-labs/model-kit). Verlato uses it at a
  pinned commit, and works as before.

## 0.2.0-beta.4 (2026-12-27)

The fourth pre-release: PyPI `verlato-core` 0.2.0b4 (`pip install --pre verlato-core`), GitHub Releases
`v0.2.0-beta.4`, and the VS Code extension 0.2.3 as a Pre-Release on the Visual Studio Marketplace and Open
VSX (it downloads the 0.2.0-beta.4 runtime).

### Added
- `verlato handoff` prints a release handoff note for a range (`--base`/`--head`) or a pull request
  (`--pr`), as Markdown or JSON (`--format json`, `verlato.handoff.v1`): what the change is (summary,
  changesets, packages touched, breaking changes, fragments, and the publish tag and target from
  `rab.yml`) and the pull request's state (head SHA, mergeable, merge state, review decision, unresolved
  review threads, the head's check runs, the remaining visible blocker). State comes only from the
  read-only GitHub lookup or from the caller (`--state-file`, `--field id=value`, `--validation`); a
  field with no source is `unknown`, and `--check` exits 1 when a required field is. The fields and
  labels come from `handoff` in `verlato.json`; the note starts with `<!-- verlato-handoff:<head sha> -->`
  so a workflow can find and update the comment it posted. Verlato only prints the note: the guide has an
  example workflow that posts it. The change fields describe the range as committed at `--head`: only
  the fragments the range adds or changes are applied, read at the head and not from the checkout, and a
  `rab.yml` package with no `paths` ships its manifest's directory, as in rab. The summary is the first
  sentence of each of the first two entries, and a check that a newer run of the same workflow replaced
  is not counted, and in GitHub Actions neither is the job that writes the note. While GitHub is still
  computing an open pull request's mergeability, the lookup asks again for a few seconds (#62).
- A release-note fragment can be written as a changelog section with no front matter: a heading that
  names the section (`### Fixed`), then one entry per list item. Each entry is a standalone item in that
  section. Before, such a file became one entry whose text began with the heading (#62).
- Schemas, data models and infrastructure follow per-language semver rulesets (`semver_rules`): a
  removed or renamed definition, a required field added or made required, or a narrowed or changed
  type is a major change; a widened type, an optional field or a new top-level definition is minor.
  Both revisions of the file are parsed and its definitions compared by qualified name
  (`users.email`, `aws_instance.web`). The findings (`model_changes`) and the level they imply
  (`rule_bump`) are in the semantic evidence, and the item's SemVer is raised to at least that
  level, whatever the commit message or a model says. The `declarative` preset applies to `hcl`,
  `proto` and `graphql` by default, and a third-party model language is opted in by its plugin id.
  Levels, node types, type attributes, requiredness and type families are configurable, and
  `VERLATO_SEMVER_RULES=off` turns the rules off (#24).
- Release notes name each semver-rule finding with its change, type changes included ("changed the
  type of `users.email` from `varchar(512)` to `varchar(255)`"), and a rule-decided major item is
  followed by the reason ("Major bump: `users.display_name` renamed to `users.full_name`;
  `users.email` type narrowed."), which its `bump_reason` also gives. A decided break is no longer
  hedged as a possible one (#25).

- VS Code: release-note fragments in the extension. **Add a Release-Note Fragment...** (command palette,
  the Release Notes view's title menu and its **More** menu, or a change's menu) asks what the fragment is
  for (a new entry, or a change in the draft, replacing or adding to its line), which section, and the
  text, and writes it through the runtime (`fragment.new`) in `changelog.fragments.directory`. In the
  draft, a fragment's own entry is labelled **Fragment** and a change it rewrote **From a fragment**; each
  can be opened or deleted from the change's menu. The write bar says how many fragments a changelog
  write will use, and after writing the view says whether they were deleted, archived or kept
  (`changelog.fragments.on_apply`), as with `verlato draft apply`.

### Changed
- Releases can be started from GitHub: the *start release* workflow (Actions → start release) runs
  rab's `release.py tag` on `main`, a dry run by default, and pushes the tags with a GitHub App's token so the
  release workflow starts. Starting from a machine with `release.py tag` still works.

## 0.2.0-beta.3 (2026-12-23)

The third pre-release: PyPI `verlato-core` 0.2.0b3 (`pip install --pre verlato-core`), GitHub Releases
`v0.2.0-beta.3`, and the VS Code extension 0.2.2 as a Pre-Release on the Visual Studio Marketplace and Open
VSX (it downloads the 0.2.0-beta.3 runtime).

### Added
- Draft items carry a `bump_reason`: why the item bumps the version as much as it does, from its kind,
  what decided it (a Conventional Commit type, a label, the semantic review) and the findings that can
  break callers. A major item whose sentence doesn't name those findings ends with `Major bump: …` in the
  rendered notes. `changelog.bump_reasons: false` (or `VERLATO_BUMP_REASONS=0`) turns both off (#25).

### Changed
- IntentumDiff 0.0.3b5 (core `05bbdab9`, parser bundle from `intentumdiff-python` 0.0.3b5). Files with
  no bundled parser are reviewed as text instead of being reported as `no_parser` (core #343); some
  modifications lose a duplicate sub-expression addition from their evidence; renames and moves in
  declarative blocks, value-update descriptions and many parsers improve. None of the open upstream
  issues Verlato works around (core #311, #330, #331, #332) is fixed yet, so the workarounds stay.
- A pull request is one item, titled like the pull request: from GitHub's read-only API when a token is
  available (`github_lookup: "off"` turns it off), otherwise from the merge commit's body, the branch's
  commits or the branch name. Areas stay in the item's evidence; `split_prs_by_area: true` restores one
  item per area. In the prose style a PR's line is its title, plus the first sentence of its
  description when known. Items that used to be split get new ids (#37, #38, #42).
- Everything that calls a model (providers, privacy modes, request audits, the model log) moved into a
  new crate, `crates/model-kit`, with no Verlato prompts or wording, so other programs can use it.
  Verlato's settings, logs, schemas and audit hashes are unchanged; `verlato::providers` keeps its
  names, prompts and the stub and mock providers.
- Dependencies: `shlex` 2.0.1 and `sha2` 0.11.3 (audit hashes unchanged); the extension builds with
  TypeScript 7.

### Fixed
- Renames in declarative sources are possible API breaks (#23). Terraform blocks are named by their
  address (`aws_instance.web`, `data.aws_ami.base`, `module.net`, `var.region`, `output.ip`), so renamed,
  added and removed resources, data sources, modules, variables and outputs are symbols, and they count
  as API instead of data keys. A modification that changes a definition's name, as the engine reports a
  renamed data-model column, is a rename.
- A breaking item's sentence marks the findings that break callers `(breaking change)`, instead of
  marking them `(possible breaking change)` and putting `(breaking change)` after a compatible addition
  (#25).
- Cached semantic reviews are keyed by the parser bundle too: a fingerprint of
  `parser_manifest.json` and every `.wasm` joins the cache key, so adding, upgrading or rebuilding a
  parser re-reviews the commits instead of serving the old review. `doctor engine` reports it as
  `parser_bundle_fingerprint` (#22).
- A first release, with no tag yet, can be drafted: `--from-root` ranges over every commit, the
  first included, and `--from-latest-tag --or-root` (or `--from-latest-published --or-root`) falls
  back to it when there is no tag. The base is `(root)`, also accepted by `--base`, the editor
  service and the MCP server. The root commit is reviewed against the empty tree, so its files and
  definitions are additions rather than `root-commit` unreviewed files. The VS Code extension
  starts an untagged repository with ten commits or fewer at the start of history, and offers
  **Start of history** in **Since** when there are no tags (#26).
- A range that starts at a squash-merged, tagged release no longer brings back the released pull
  requests: Verlato starts at the first-parent commit with the tag's tree, and says so (#36).

### Documentation
- A [What's new in Verlato 0.2](https://buchochelliq-labs.github.io/verlato-core/whats-new/) page with
  real before-and-after output: prose vs evidence summaries, what a model is given vs a raw diff, the
  extension before and after its redesign, default vs custom changelog sections, and native vs Python
  timings on a 28-commit range.
- New generated captures: the summary styles side by side, custom sections with a fragment, and
  `draft json --stats`; every screenshot and recording regenerated. The READMEs show the new features.
- The technical guide explains using `model-kit` on its own.

## 0.2.0-beta.2 (2026-12-21)

The second pre-release: PyPI `verlato-core` 0.2.0b2 (`pip install --pre verlato-core`), GitHub Releases
`v0.2.0-beta.2`, and the VS Code extension 0.2.1 as a Pre-Release on the Visual Studio Marketplace and Open
VSX (it downloads the 0.2.0-beta.2 runtime).

### Changed
- The VS Code extension's side bar was redesigned around one flow: draft, review, write.
  - The main view is now **Release Notes** (was *Control*). Before the first draft it says what
    Verlato does, shows an example, and has one button, **Draft release notes**, starting at the
    latest tag. With no folder open, the Verlato view offers **Open Folder**.
  - A draft shows review progress (one segment per change), filters (*Needs review*, *Ready*,
    *Left out*) and each change with the line as it will be written first. Warnings such as a
    possible breaking change are on the change itself, no longer inside a collapsed section.
  - New: **Edit** a line in place. **Reword** shows the model's suggestion on the change it
    belongs to. The version name is suggested from the draft's SemVer impact.
  - Plain names: *Since* / *Up to* for base and head, *change* for changeset, *Approve*,
    *Leave out*, *Suggest a commit message*, *Discard review decisions*. Statuses read *Needs
    review*, *Ready*, *Approved*, *Edited*, *Left out*.
  - Verlato's colours are unchanged and are now readable in light VS Code themes too. The new
    `verlato.appearance` setting (`verlato`, the default, or `editor`) makes the views follow
    the VS Code colour theme instead, including light and high-contrast themes.
  - Errors say what happened and what to do, with buttons (start Ollama or choose another
    model, initialize a repository, download the runtime).
  - Fewer interruptions: success notifications appear only when the Release Notes view is not
    on screen, and the preview panel no longer opens after every review action.
- Commands were renamed and now all work from the Command Palette: **Draft Release Notes** uses
  the view's range without asking; commands that act on one change ask which change;
  **Choose AI Model...** is one pick instead of a sequence of about fifteen prompts (the other
  model settings are in the Settings editor, now grouped into sections). The view's title bar
  has icon buttons for Draft, Preview and Refresh.
- The *Sources* view is now **Repository**, with **Draft Notes Since This** / **Up To This** on
  tags, branches and commits; *Activity* is **Activity Log**. The status bar item shows how
  many changes need review.
- In a repository with no tags and ten commits or fewer, the range starts at the first commit
  instead of failing on `HEAD~10`.
- IntentumDiff 0.0.3b2 (core `97bb60cf`, parser bundle from `intentumdiff-python` 0.0.3b2). Swapped
  references and retitled sections are reported as changes, not renames (core #316, #166); repeated
  Terraform blocks pair in order, so editing one of two `provider` blocks no longer reports changes in
  the other; CMake, JSON and LaTeX parser fixes.
- A file the parser could not read (usually incomplete or invalid syntax, such as a half-typed YAML
  list) is recorded as unreviewed with the kind `parse_error` and the parser's message, instead of
  `no_parser` (core #314).
- A title that starts with a work-in-progress marker (`wip settings`, `WIP: settings`, `[wip] …`,
  `tmp …`) is treated as vague: the release note describes the semantic facts or the changed files.
- Without a model, release notes now read as release notes. Each item's summary is a sentence
  written from its title and its semantic evidence ("Updated app helpers. Removed `gone` (possible
  breaking change); added optional parameters to `greet`; added `fresh`.") instead of the
  diagnostic evidence summary, and each rendered entry is that sentence followed by its PR. The
  evidence summary stays in the item's evidence (`evidence_summary`). The new `summary_style`
  setting (`VERLATO_SUMMARY_STYLE`) selects `prose` (the default) or `evidence`, the previous
  behaviour.

### Added
- Configurable changelog sections (`changelog.sections` in `verlato.json`): titles, order, and
  aliases that merge change kinds into one section; `changelog.hide` leaves sections out of the
  rendered notes. Breaking changes are listed first unless placed explicitly and can never be
  hidden. Unconfigured output is unchanged.
- `draft apply` keeps the section headings an existing changelog already uses ("### 🚀 Features",
  "#### Bug Fixes") for the matching sections of a new entry, unless a title is configured.
- Release-note fragments: Markdown files in `changelog.d/` (`changelog.fragments.directory`) that
  replace or extend the summary of the PR or commit they name, set its section, or add a
  standalone entry. Towncrier-style names (`12.fixed.md`) work without front matter. `draft
  apply` to a changelog deletes, archives or keeps the fragments it used
  (`changelog.fragments.on_apply`). New `verlato fragment new` / `fragment list` commands and
  `fragment.new` / `fragment.list` service methods; `draft json` shows each item's `fragments`.
- `conventional_commits`: `infer` (default), `bucket` (changes without a Conventional Commit or a
  kind label go under Other) or `require` (they are flagged, and `draft apply` refuses until each
  is reviewed, hidden or described by a fragment).
- `draft json --stats` (and `"stats": true` for `draft.get`): counts by section, SemVer impact and
  suggested bump, pull requests, fragments, hidden items, summary provenance, and the changes
  `conventional_commits` flagged.

### Fixed
- Inserting a new entry into an existing changelog no longer drops the file's final newline: the
  rest of the file is kept byte for byte.
- The VS Code extension's **Install IntentumDiff** action installs `verlato-core`; it named a PyPI
  package that does not exist.
- The extension's store page shows its screenshot again.
- While drafting through the background service, the extension says **Drafting release notes** instead of
  *Working*, and a short list of changes no longer spreads down the view.

### Removed
- The base picker's multi-select tree in the VS Code extension. A range always started at one
  ref; *Since* is now a single list of tags, pull requests, branches and commits.

## 0.2.0-beta.1 (2026-11-19)

The first release, published as a **pre-release** on every channel: PyPI `verlato-core` 0.2.0b1
(`pip install --pre verlato-core`), GitHub Releases `v0.2.0-beta.1`, and the VS Code extension 0.2.0 as a
Pre-Release on the Visual Studio Marketplace and Open VSX (it downloads the 0.2.0-beta.1 runtime).

### Changed
- Verlato is now licensed under Apache-2.0 (previously MIT), and the repository is `buchochelliq-labs/verlato-core`.
- Verlato is now a native (Rust) program, with the IntentumDiff engine linked in-process. The Python
  implementation is retired; every command, the editor service and the MCP server run natively.
- The Python package is published as `verlato-core` (`pip install verlato-core`; the command and the
  module are still `verlato`). It is a thin wrapper over the native runtime (PyO3 bindings, abi3 wheels for
  CPython 3.12+). It ships the IntentumDiff parser bundle and has no runtime dependencies
  (`intentumdiff-python` and `fastmcp` are no longer needed).
- Unknown commands are usage errors (exit code 2) instead of being handed to `verlato-py`.
- The VS Code extension (0.2.0, publisher `buchochelliq-labs`) is published to the Visual Studio
  Marketplace and Open VSX. When it finds no matching `verlato`, it downloads the native runtime for
  its platform from the GitHub release of its version and verifies it against `SHA256SUMS`
  (`verlato.runtime.autoDownload`, command **Verlato: Download Runtime**).
- IntentumDiff 0.0.3 (core `1c4bdbc5`, parser bundle from `intentumdiff-python` 0.0.3b1). Verlato
  drops the workarounds for the engine gaps 0.0.3 fixed (core#297, #298, #299, #300, #301, #250):
  - Signature changes come from the engine's `CHANGE_SIGNATURE`, so a new required parameter is now
    detected; an appended optional parameter is still a compatible ("extended") change. A
    signature change is behavioural, not a refactoring.
  - A modified statement's semantic-diff edit carries the engine's own change text (`old -> new`)
    instead of the `before`/`after` snippets Verlato sliced from the sources; added and deleted
    nodes keep their source snippet. Moves inside a modified statement are left to the engine.
  - A file whose review the engine reports as `incomplete` is recorded as unreviewed, never as a
    clean review; a file over the size limits is recorded as `too_large` instead of `no_parser`.

### Added
- Cross-file move/rename detection runs natively (`semantic_cross_file`, `VERLATO_SEMANTIC_CROSS_FILE`,
  VS Code `verlato.semanticCrossFile`, which had no effect before). It is opt-in: it roughly doubles
  review time.
- `semantic_max_nodes` (`VERLATO_SEMANTIC_MAX_NODES`) raises the engine's size limit so very large
  files are reviewed.
- A documentation site (Zensical, `mkdocs.yml`, published to GitHub Pages): getting started, a user guide
  from the CLI to the VS Code extension, a reference (CLI, `verlato.json`, environment variables, service
  and MCP protocol, Python API, output formats) and a technical guide. The CLI reference is generated
  from `verlato --help` (`scripts/gen_cli_reference.py`), and the screenshots from the real CLI and the
  extension's view code (`scripts/screenshots/`).
- Every command and option now has a description in `verlato --help`.
- Python API: `verlato.run(argv)`, `verlato.call(method, params, repo=...)`, `verlato.engine_version()`,
  `verlato.parser_bundle()`.
- Release bundles on GitHub Releases: `verlato-v<version>-<target>.tar.gz` (`.zip` on Windows) with the
  `verlato` executable and the parser bundle in `wasm/`, plus `SHA256SUMS`. Usable from the VS Code extension
  via `verlato.cliPath`.
- Releases are made with rab (`rab.yml`, `.github/workflows/release.yml`); see `docs/technical/releasing.md`.
- Extension points for embedding binaries (`verlato::cli::run_with` and `verlato::extensions`): forge adapters,
  model providers, a policy hook, event sinks, extra subcommands and service methods. Verlato is open core; see
  `docs/open-core.md`.

### Removed
- The `verlato-py` command, `VERLATO_PYTHON_CLI`/`VERLATO_TRACE_DELEGATION`, the `mcp` extra, and
  in-process registration of suggestion cache backends (only `json` was ever available to the CLI).

## 0.1.x

The original Python implementation (the `verlato` package before the Rust runtime, earlier
named ReleasePilot): PR-first grouping, Conventional Commit parsing, deterministic
classification, IntentumDiff semantic evidence, model providers, suggestions, the stdio
service, the MCP server and the VS Code extension. Its behaviour is preserved by the
[golden parity suite](technical/testing.md#the-golden-parity-suite).
