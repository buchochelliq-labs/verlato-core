# Output formats

Commands print JSON (pretty-printed) or Markdown on stdout. Diagnostics, progress and model
telemetry go to stderr, so stdout can always be parsed.

## Draft documents

`verlato draft json`, the service's `draft.get` and the MCP `verlato_get_draft_document` return:

```json
{
  "version": "v1.1.0",
  "generated_on": "2026-11-10",
  "repository_url": null,
  "base_ref": "v1.0.0",
  "head_ref": "HEAD",
  "targets": [
    {"name": "changelog", "path": "CHANGELOG.md", "format": "changelog"},
    {"name": "github-release", "path": ".github/release.md", "format": "github-release"}
  ],
  "sections": [
    {"kind": "added", "title": "Added", "items": [ "...draft items..." ]}
  ],
  "rendered": {"changelog": "### v1.1.0 (2026-11-10)\n...", "github-release": "## v1.1.0 - 2026-11-10\n..."},
  "item_count": 4
}
```

`repository_url` is the web URL of the `origin` remote, when it has one (the extension links
PRs, commits and files with it). Sections follow the order Breaking Changes, Added,
Changed, Deprecated, Removed, Fixed, Security, Documentation, Performance, Refactoring,
Tests, Build, Internal, Other.

With [changelog conventions](../guide/changelog.md) configured, a section's `kind` is its
section id and its `title` the configured title, sections follow the configured order, a
section left out by `changelog.hide` has `"hidden": true`, and the document lists the
release-note fragments it used in `fragments`. Neither key appears otherwise.

### Draft items

| Field | Meaning |
|---|---|
| `id` | stable item ID (`ci_` + 12 hex digits) |
| `title`, `summary` | the entry; `summary` is the edited summary when there is one |
| `original_summary` | the generated summary |
| `summary_source`, `classification_source` | human-readable: where the summary and the classification came from |
| `evidence_summary` | one-line description of the changed-file evidence |
| `kind`, `area`, `audience`, `semver` | the classification ([Concepts](../guide/concepts.md#from-commits-to-release-notes)) |
| `confidence` | 0 to 1 |
| `pr_number`, `commit_shas`, `base_ref`, `head_ref` | provenance |
| `files` | changed paths |
| `commit_signals` | signals behind the classification, such as `conventional:fix`, `semantic:additive`, `semantic:api-break-candidate`, `semantic:rule:type_narrowed` (a [semver rule](configuration.md#semver_rules) that fired), `diff-fallback` |
| `derived_conventional_commits` | Conventional Commit metadata inferred for the item's commits |
| `grouping_reason` | why these commits form one changeset |
| `status`, `hidden` | the [review status](../guide/concepts.md#review-status) |
| `reviewed_by`, `reviewed_at`, `edited_summary` | the reviewer's decision |
| `summary_provenance` | for applied suggestions: provider, model, prompt hash, tone, style, response metadata and time |
| `diff_engine` | `intentumdiff` or `git` |
| `bump_reason` | why the item bumps the version as much as it does: its kind, what decided it, the [semver-rule](configuration.md#semver_rules) findings that set the level and the findings that can break callers, e.g. `Major bump: a breaking change (semver rules); `users.display_name` renamed to `users.full_name`; `users.email` type narrowed.`, `Major bump: a breaking change (marked by its commit or PR); `users.display_name` renamed to `users.full_name`.` or `Patch bump: a behaviour change; review: `aws_instance.web` renamed to `aws_instance.app` may break callers.` (`changelog.bump_reasons`) |
| `fragments` | the release-note fragments that wrote or extended the item (only when there are any) |
| `semantic` | the IntentumDiff review (below), or `null` with the `git` engine |

### The semantic block

```json
{
  "engine": "intentumdiff",
  "engine_version": "intentumdiff-core@05bbdab9445f",
  "verdict": "additive",
  "complete": true,
  "files_reviewed": 1,
  "files_unreviewed": 0,
  "group_counts": {"MEANINGFUL_CHANGE": 4, "REFACTORING": 1, "NOISE_SUPPRESSED": 1},
  "languages": ["python"],
  "meaningful_files": ["src/taskboard/tasks.py"],
  "style_only_files": [],
  "refactor_only_files": [],
  "added_symbols": ["overdue in src/taskboard/tasks.py"],
  "removed_symbols": [],
  "renamed_symbols": ["open_tasks -> pending in src/taskboard/tasks.py"],
  "signature_changes": [],
  "refactorings": ["RENAME_SYMBOL"],
  "cross_file": [],
  "guardrails": [],
  "unreviewed": [],
  "errors": [],
  "notes": [],
  "summary": "IntentumDiff semantic review: additive changes only; ...",
  "extended_signatures": []
}
```

`verdict` is one of `behavioral`, `additive`, `refactor-only`, `style-only` and `unreviewed`
(see [Semantic evidence](../technical/semantic-evidence.md)).

For a file whose language has a [semver ruleset](configuration.md#semver_rules), the block
also has the ruleset's findings, highest level first, and the highest level they imply:

```json
{
  "model_changes": [
    {"symbol": "users.full_name", "old_symbol": "users.display_name", "change": "renamed",
     "file": "schema.hcl", "rule": "renamed", "bump": "major"},
    {"symbol": "users.email", "change": "type_changed", "before": "varchar(512)",
     "after": "varchar(255)", "file": "schema.hcl", "rule": "type_narrowed", "bump": "major"},
    {"symbol": "users.nickname", "change": "added", "file": "schema.hcl",
     "rule": "added_optional", "bump": "minor"}
  ],
  "rule_bump": "major"
}
```

`change` is `renamed`, `removed`, `added`, `type_changed` or `made_required`; `rule` is the
rule that fired and `bump` the level the ruleset gives it. `before` and `after` are the types of
a type change, and `old_symbol` the old name of a renamed definition. Both keys are left out
when there are no findings.

### Draft stats

`draft json --stats` and `draft.get` with `"stats": true` add:

```json
"stats": {
  "items": 5, "visible": 5, "hidden": 0,
  "sections": [
    {"id": "breaking", "title": "Breaking Changes", "items": 1, "hidden_items": 0, "rendered": true},
    {"id": "documentation", "title": "Documentation", "items": 1, "hidden_items": 0, "rendered": false}
  ],
  "semver": {"major": 1, "minor": 1, "patch": 1, "none": 2},
  "suggested_bump": "major",
  "pull_requests": 1,
  "summary_provenance": {"fragment": 2, "human": 0, "model": 0, "prose": 3, "evidence": 0},
  "fragments": 2,
  "unconventional": ["ci_cc54b89dbf65"]
}
```

`semver`, `pull_requests` and `summary_provenance` count visible items (not hidden by review).
`summary_provenance` says where each summary came from: a fragment, a reviewer's edit, a
model, or Verlato's own sentence (`prose`) or evidence text (`evidence`, with
`summary_style: evidence`). `unconventional` lists the changes `conventional_commits` flagged.

## Rendered Markdown

The `github-release` format (`draft preview`, `render --format github-release`):

```markdown
## v1.1.0 - 2026-11-10

### Added
- Export a board as CSV (PR #12).

### Fixed
- Rejected tasks with empty titles. Renamed `open_tasks` to `pending` (possible breaking change); added `overdue`.
```

Each entry is the item's summary followed by its PR. The breaking-change marker sits on the
findings that can break callers, not on compatible additions: `(breaking change)` on a breaking
item, `(possible breaking change)` otherwise. A major item whose sentence doesn't name the
findings that make it major (an edited or model-written summary) ends with them:
`Major bump: `users.display_name` renamed to `users.full_name`.` With `summary_style: "evidence"` an entry
reads `- <title> (PR #12): <summary>` instead, as in Verlato 0.1 (see
[Summaries](../guide/concepts.md#summaries)).

The `changelog` format uses `### v1.1.0 (2026-11-10)` as the release heading. With
`--include-confidence` / `--include-provenance`, each entry ends with the item's confidence,
commits and evidence summary, `[confidence 0.74; commit 3f2a9c1; evidence: IntentumDiff
semantic review: …]`, and the range is printed once above the sections (`Range:
`v1.0.0..HEAD``). With `summary_style: "evidence"` the provenance is the range on each entry
(`[confidence 0.74; source v1.0.0..HEAD]`), as in Verlato 0.1.

## Other JSON documents

| Command | Shape |
|---|---|
| `scan`, `generate` | an array of change items as stored in state |
| `reconcile` | `{"unpublished": [...items], "count": n}` |
| `draft apply` | `{"target", "path", "format", "action", "bytes_written"}`; `action` is `create`, `insert`, `replace` or `prepend` for a changelog (`replace` for other formats), and `fragments: {"action": "deleted", "archived" or "kept", "paths"}` is added when release-note fragments were used |
| `fragment new` | the fragment written: `path`, `section`, `pr`, `commit`, `breaking`, `mode`, `text` |
| `fragment list` | an array of fragments, as `fragment new` prints them; a file written as a section with several entries is one fragment per entry, the later ones with `entry` (1, 2, ...) |
| `handoff --format json` | [the handoff document](#the-handoff-document) |
| `draft review` | the updated change item |
| `draft suggest --preview` | the run (`provider`, `privacy`, `strategy`, `tone`, `performance`, `batch_count`, ...) and per-item `items` with candidates, evidence and the audit record |
| `draft prompt` | the prompt, evidence, privacy record and audit (`ai_request`) for one item |
| `commit conventional` | `header`, `body`, `message`, `type`, `scope`, `breaking`, `confidence`, `privacy`, `ai_request` |
| `state show` | `{"items": [...]}`; the file itself (`.verlato_state.json`, `schema_version: "v3"`) also holds `feedback_events` and `area_release_lineage` |
| `feedback export` | `schema_version: "verlato.feedback.v1"` and the events (or JSON lines) |
| `feedback recommend` | `schema_version: "verlato.feedback_recommendations.v1"` |
| `model-logs export` | `schema_version: "verlato.model_logs.v1"` |
| `doctor engine` | engine availability |
| `doctor ollama` | `schema: "ollama_doctor.v1"` |
| `doctor model` | `schema: "model_doctor.v1"` |

## The handoff document

`verlato handoff --format json` ([Release handoff notes](../guide/handoff.md)):

```json
{
  "schema": "verlato.handoff.v1",
  "title": "Release handoff",
  "base_ref": "origin/main",
  "head_ref": "HEAD",
  "pr": 1234,
  "marker": "<!-- verlato-handoff:9f3c2e1b6a7d4c0e8b5a1f2d3c4b5a69788796a5 -->",
  "fields": [
    {"field": "mergeable", "label": "Mergeable:", "value": "MERGEABLE",
     "source": "github", "required": true, "unknown": false},
    {"field": "review_decision", "label": "Review decision:", "value": "unknown",
     "source": null, "required": true, "unknown": true}
  ],
  "unknown_required": ["review_decision"],
  "changesets": [
    {"id": "ci_…", "title": "…", "summary": "…", "kind": "fixed", "semver": "patch",
     "pr_number": 12, "breaking": false}
  ],
  "packages": ["demo-cli"],
  "fragments": ["changelog.d/2026-12-01-empty-board-export.md"],
  "checks": {"passed": 24, "skipped": 13, "failed": 0, "pending": 0, "failing": []},
  "notes": [],
  "markdown": "<!-- verlato-handoff:… -->\n## Release handoff\n\n- …\n"
}
```

- `fields` are the configured fields, in order. `source` says where a value came from:
  `flag` (`--field`, `--validation`), `state-file`, `config` (`handoff.values`), `github` (the
  read-only lookup), `git`, `verlato` (the draft), `rab`, `manifests` or `derived` (computed
  from other fields); it is `null` when the field is `unknown`.
- `unknown_required` lists the required fields that are unknown; `--check` exits 1 when it is
  not empty.
- `checks` is `null` when no check runs were read; `failing` names the failed runs.
- `notes` says why state is unknown; the command line prints them on stderr.
- `markdown` is exactly what the Markdown format prints.

## Stderr lines

These lines are a stable interface: the VS Code extension parses them.

```text
[verlato:progress] json {"event":"progress","stage":"...","label":"...","current":1,"total":4,"unit":"item"}
[verlato:model] <message>
[verlato:model] json {"event":"prompt_built","attributes":{...},"message":"..."}
[verlato:suggestion] json {"event":"...", ...}
```

`[verlato:progress]` lines appear with `VERLATO_TRACE_PROGRESS=1`; `[verlato:model]` and
`[verlato:suggestion]` lines with `VERLATO_TRACE_MODEL_CALLS=1`. Event names and fields are
listed in [Model telemetry](../technical/model-telemetry.md).
