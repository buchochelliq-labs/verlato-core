# Semantic evidence

Verlato's change evidence comes from [IntentumDiff](https://github.com/buchochelliq-labs/intentumdiff-core),
a semantic diff engine that parses both sides of every changed file (with WebAssembly parsers
for dozens of languages and file formats) and compares their structure rather than their
text. Verlato links the engine in-process (`intentumdiff-rust-core`, pinned in `Cargo.toml`)
and reviews every collected commit as `parent..sha`, each changed file in parallel. The
[IntentumDiff documentation](https://buchochelliq-labs.github.io/intentumdiff-docs/) describes
the engine's change types, groups and supported languages in full.

## What a review gives Verlato

For each commit, Verlato keeps a **digest**:

- **change groups**: meaningful changes, behaviour-preserving refactorings, moved code,
  formatting that was ignored, and suppressed noise;
- **symbol changes**: functions, methods and classes added, removed, renamed or with a changed
  signature;
- **guardrail violations**: changes to protected settings declared in the repository's
  `intentumdiff.yaml`;
- **unreviewed files**, with the engine's reason (they are reported, never silently dropped).
  Each has a kind: `no_parser`, `parse_error` (the parser could not read a side, usually
  incomplete or invalid syntax), `too_large`, `incomplete` or `pipeline_error`; see
  [Troubleshooting](../guide/troubleshooting.md#a-file-is-not-semantically-reviewed).

Only structure and definition names are kept: no source bodies, literal values or
IntentumDiff's raw change descriptions. Digests are cached per commit in
`.verlato_semantic_cache.json` (commits are immutable, so later runs only review new
commits). The cache key holds the commit range, the engine version, the review options and a
fingerprint of the parser bundle (SHA-256 over `parser_manifest.json` and every `.wasm`), so
adding or upgrading a parser re-reviews the commits it affects instead of serving reviews made
with the old one. The root commit is reviewed against the empty tree, so the files it holds are
additions. Files the engine cannot parse fall back to path and status evidence.

## Verdicts

The digests of a changeset's commits (restricted to its files) are folded into a verdict:

| Verdict | Meaning | Effect when no Conventional Commit or label decides |
|---|---|---|
| `style-only` | formatting or noise only | kind `internal`, SemVer `none`, confidence at least 0.88 |
| `refactor-only` | moves and refactorings, no meaningful edits | kind `refactoring`, SemVer `patch`, confidence at least 0.82 |
| `additive` | only additions | kind `added`, SemVer `minor` when symbols were added |
| `behavioral` | meaningful edits, removals or signature changes | kind `changed` |
| `unreviewed` | nothing could be reviewed | no effect |

Authored Conventional Commits and labels keep precedence. The review adds signals on top,
recorded in the item's `commit_signals`:

| Signal | When | Effect |
|---|---|---|
| `semantic:<verdict>` | always | |
| `semantic:partial` | some files could not be reviewed | |
| `semantic:api-break-candidate` | symbols on the [public surface](#the-public-surface) removed, renamed or re-signatured outside tests | confidence capped below 0.8, so `needs-review` |
| `semantic:guardrail` | a protected setting changed | confidence capped below 0.8, so `needs-review` |
| `semantic:conflict` | a `feat:`, `fix:` or `perf:` commit whose changes are formatting only | confidence capped at 0.7, so `needs-review` |
| `release-mechanics` | only a version bump, derived activation events or reordered menus in `package.json`, the package's version in `package-lock.json`, changelogs and tests | kind `internal`, SemVer `none` |

### The public surface

A possible API break is a change a caller can see. Each symbol the review names gets a
**visibility**, read from its definition's line in the source:

| Visibility | What | API break? |
|---|---|---|
| `exported` | `export`ed (TypeScript/JavaScript, also via `export { … }` or `export default`), `pub` (Rust), a capitalised name (Go) | yes |
| `public` | a public member of an exported class; a top-level Python name (unless `__all__` leaves it out); a Rust trait method | yes |
| `private` | a `private`, `protected` or `#` member, a member of a class that isn't exported, a Python `_name` member | no |
| `local` | a local variable or parameter | no |
| `internal` | a module-level name that isn't exported; `pub(crate)` | no |
| `addressable` | a Terraform `resource`, `data` source, `module`, `variable` or `output`, named by its address (`aws_instance.web`, `data.aws_ami.base`, `module.net`, `var.region`, `output.ip`) | yes |
| `data` | a Markdown heading, a JSON, YAML or TOML key, or another HCL block (`locals`, nested blocks) | no |
| (unknown) | other languages | yes, as before |

On top of that, the repository decides what its API is:

- **A VS Code extension** (a root `package.json` with `engines.vscode`) exports nothing to
  callers. Its code is not an API; its manifest is. Removing or renaming a contributed
  **command**, **setting** or **view** id is reported as a possible break (`Renamed
  `demo.run` to `demo.start` (possible breaking change)`). Regrouping
  `contributes.configuration` into sections, or adding ids, is not.
- **`public_api`** in `verlato.json`: `false` for an application with no public API (no code
  symbol is ever a break), `true` to treat an extension's exported code as API too.

Symbols that are not API are kept in the evidence (`non_api_symbols` in the semantic block) and
left out of the release-note sentence.

### Renames in declarative sources

Declarative sources are reviewed like code:

- **Terraform:** blocks are named by the address Terraform uses, so a renamed resource reads
  `Renamed `aws_instance.web` to `aws_instance.app` (possible breaking change)`. Terraform
  destroys and recreates a renamed resource, and every reference to the old address breaks.
- **Data models and other declarative parsers:** when the engine reports a definition whose
  name changed as a modification rather than a rename (a renamed column of a data model, for
  example), Verlato records it as a rename of that definition, with the same possible-break
  signal as a renamed function.

A possible break doesn't change the SemVer level on its own: like a renamed function, it caps
the item's confidence so a reviewer decides. The item's `bump_reason` names it ("review:
`aws_instance.web` renamed to `aws_instance.app` may break callers").

## What models see

When Verlato asks a model to write (summaries, suggestions in every strategy, `draft prompt`,
commit intent inference and Conventional Commit drafting), it sends IntentumDiff's **semantic
diff**, not the raw patch. For each file the model gets the meaningful changes with their
enclosing symbol, the refactorings and moved code, and the formatting that was ignored:

```text
Semantic diff (IntentumDiff, structure):
src/taskboard/tasks.py (python, modified) @6ecd58bfa5ac:
  - meaningful in add: addition expression_statement; addition if_statement
src/taskboard/tasks.py (python, modified) @25865576cf24:
  - refactoring RENAME_SYMBOL: open_tasks -> pending: refactoring function_definition open_tasks -> pending
  - ignored as formatting/noise (noise:1)
src/taskboard/tasks.py (python, modified) @249231ac5bdd:
  - meaningful in import_from_statement: addition import_from_statement
  - meaningful in Task: addition expression_statement
  - meaningful in Board: addition function_definition overdue
```

(That is the "fix: reject tasks with empty titles" changeset of the demo repository used for
the screenshots: three commits, one of them the rename, one a vague `wip`.)

The prompt tells the model to base the entry on this semantic diff and never to present moved
code, refactorings or formatting as new behaviour. Tool-calling models get
`verlato_get_file_semantic_diff` and `verlato_search_semantic_diff` instead of patch tools,
and the `full-diff-json` strategy sends a `semantic_diff` per file instead of a `patch`.

The [privacy mode](../guide/privacy.md) sets the detail level:

- Under `metadata-only` (default), the semantic diff carries structure and identifier names
  only.
- When the mode lets the provider see source content (`local-summary-then-ai` with a local
  model, or `trusted-provider-patch`), it also includes IntentumDiff's change descriptions
  (at most 160 characters each). A modified statement reads old -> new, for example
  `modification assignment start [start = page * per_page + 1 -> start = page * per_page]`.
  An added or deleted node carries its own source text (at most 120 characters), for example
  `` addition function_definition handle (added `def handle(req): return req`) ``.
- Raw patches are only sent with the legacy `git` engine.

Prompt budgets and model request records report `evidence_source` and
`semantic_diff_detail`, so you can see which evidence a request used.

## The legacy `git` engine

With `diff_engine: "git"` there is no semantic review. Evidence is compact path and patch
evidence: files grouped by area, change statuses, possible public API changes, migrations and
config changes, docs-only and tests-only changes, and a few representative hunk lines per
file. It needs no parser bundle.

## Engine versions

`verlato doctor engine` reports the linked engine build (`intentumdiff-core@<revision>`) and
where its parser bundle was found. The parser bundle must match the engine revision:
`scripts/fetch_intentumdiff_parsers.sh` pins the bundle, and both are updated together (see
[Releasing](releasing.md#the-parser-bundles-pin)).
