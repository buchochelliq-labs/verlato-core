# verlato.json

Verlato reads `verlato.json` from the repository root (or the file named by
`VERLATO_CONFIG_PATH`). Every key is optional; without the file, the defaults below apply.
[Environment variables](environment.md) override the file, and command-line options override
both. A complete example is [`verlato.sample.json`](https://github.com/buchochelliq-labs/verlato-core/blob/main/verlato.sample.json)
(also served to MCP clients as `verlato://sample-config`).

```json
{
  "diff_engine": "intentumdiff",
  "model_privacy": "metadata-only",
  "provider": {"name": "ollama", "model": "gemma4:latest"},
  "suggestion_tone": "release-note",
  "suggestion_style": {"project_vocabulary": ["Release Control"], "banned_phrases": ["various improvements"]},
  "targets": {
    "changelog": {"path": "CHANGELOG.md", "format": "changelog"},
    "github-release": {"path": ".github/release.md", "format": "github-release"}
  }
}
```

## Evidence and state

| Key | Default | Meaning |
|---|---|---|
| `state_path` | `.verlato_state.json` | where items, review decisions, publication and feedback are kept |
| `diff_engine` | `intentumdiff` | `intentumdiff` (semantic review) or `git` (legacy text patches) |
| `semantic_cache_path` | `.verlato_semantic_cache.json` | per-commit semantic review cache |
| `semantic_parallelism` | up to 4 | threads for reviewing uncached commits |
| `semantic_cross_file` | `false` | detect symbols moved or renamed between files (commit-wide; roughly doubles review time) |
| `semantic_max_nodes` | engine default (100,000) | raise the engine's size limit, in tree nodes, so very large files (over about 10,000 lines) are reviewed instead of reported as `too_large` |
| `commit_intent_inference` | `off` | `low-signal` infers Conventional Commit intent for vague commits ([details](../guide/models.md#commit-intent-inference)) |
| `feedback_include_text` | `false` | keep accepted and edited summary text in feedback events |
| `public_api` | detected | whether code symbols are an API, so that removing or changing them is a possible breaking change. `false` for an application with no public API; by default `true`, except for a VS Code extension, whose API is its manifest's contributed commands, settings and views ([details](../technical/semantic-evidence.md#the-public-surface)) |
| `split_prs_by_area` | `false` | `true` splits a pull request into one item per user-facing area it touches (`frontend`, `backend`, ...), as Verlato did before 0.2.0-beta.3; by default a PR is one item |
| `github_lookup` | `auto` | `auto` looks up merge-commit PRs' titles, bodies and labels on the GitHub REST API (read-only) when a token is available; `off` never does, and [`verlato handoff --pr`](../guide/handoff.md) then reads no pull-request state either ([details](../guide/concepts.md#pull-request-mapping)) |
| `summary_style` | `prose` | how a summary is written without a model: `prose`, a release-note sentence ("Renamed `open_tasks` to `pending` (possible breaking change)."), or `evidence`, the diagnostic evidence summary Verlato 0.1 used ([details](../guide/concepts.md#summaries)) |

## Models

| Key | Default | Meaning |
|---|---|---|
| `model_privacy` | `metadata-only` | `metadata-only`, `local-summary-then-ai` or `trusted-provider-patch` ([Privacy modes](../guide/privacy.md)) |
| `provider` | `{"name": "ollama"}` | the model provider; see below |

### provider

| Key | Applies to | Meaning |
|---|---|---|
| `name` | all | `stub`, `mock`, `ollama` (default), `litellm`, `plugin`, `github-copilot`, `codex-cli`, `claude-code` |
| `model` | all | the model (Ollama default `gemma4:latest`; LiteLLM default `ollama/gemma4:latest`) |
| `suggest_model` | Ollama, LiteLLM, plugin | a different model for suggestions only |
| `endpoint` | Ollama, LiteLLM, GitHub Models | the chat endpoint |
| `timeout_seconds` | all | per request (Ollama 15, LiteLLM and plugins 30, CLI agents 120) |
| `api_key_env` | LiteLLM | name of the environment variable holding the API key |
| `keep_alive` | Ollama | how long Ollama keeps the model loaded (`10m`; `null` for Ollama's default) |
| `num_ctx` | Ollama | context window |
| `num_predict` | Ollama, LiteLLM | global output cap (LiteLLM: `max_tokens`, default 1024; `0` sends none) |
| `summary_num_predict`, `classify_num_predict`, `suggest_num_predict` | Ollama | per-task output caps (180, 24, adaptive) |
| `suggest_think` | Ollama | allow thinking on suggestion requests (`false`) |
| `max_items_per_scan` | all | above this many changesets, model calls are skipped for the scan (25; `-1` disables) |
| `plugin_manifest` | plugin | `id`, `display_name`, `command`, `config_schema`, `capabilities` |
| `plugin_command` (or `command`) | plugin | the command, as a list or a shell-style string (overrides the manifest's) |
| `plugin_config` | plugin | passed to the plugin as `config` |
| `plugin_env` | plugin | names of environment variables passed through to the plugin |
| `fallbacks` | all | providers to try in order when this one fails; each object inherits these settings and overrides what it names ([details](../guide/models.md#fallback-chains)) |

## Suggestions

| Key | Default | Meaning |
|---|---|---|
| `suggestion_strategy` | `auto` | `auto`, `single`, `paired`, `full-diff-json`, `tool-retrieval` ([strategies](../guide/models.md#suggestion-strategies)) |
| `suggestion_count` | 1 | suggestions per item (1-5) |
| `suggestion_parallelism` | 1 | items suggested at once (1-8) |
| `suggestion_batch_size` | 5 | items per structured request (1-5) |
| `suggestion_prompt_profile` | `conservative` | `conservative`, `lean` or `minimal` |
| `suggestion_adaptive_recommendations` | `false` | include tuning advice in suggestion previews and `doctor ollama` |
| `suggestion_tone` | `release-note` | `release-note`, `concise`, `technical` or `customer-facing` |
| `suggestion_style` | | `guidance`, `project_vocabulary`, `banned_phrases`, `specificity_floor` ([Writing style](../guide/style.md#project-style)) |
| `suggestion_cache_backend` | `json` | the only backend |
| `suggestion_cache_path` | `.verlato_suggestion_cache.json` | the suggestion cache |
| `suggestion_cache_ttl_days` | 30 | days before cached suggestions expire |

## changelog

Section taxonomy, hidden sections and release-note fragments. Unconfigured, every change kind
is its own Keep a Changelog section; see [Changelog sections and fragments](../guide/changelog.md).

| Key | Default | Meaning |
|---|---|---|
| `changelog.sections` | built-in | a list of section ids, or objects `{"id", "title"?, "aliases"?}`; listed sections come first, in this order; `aliases` are other change kinds (or synonyms such as `feat`) listed in the section |
| `changelog.hide` | `[]` | section ids left out of the rendered notes; a section holding breaking changes can't be hidden |
| `changelog.bump_reasons` | `true` | give each draft item a `bump_reason` (why it bumps the version as much as it does), and add `Major bump: …` to a major item's rendered line when its sentence doesn't name the findings that make it major |
| `changelog.fragments.directory` | `changelog.d` | where release-note fragments live, relative to the repository root |
| `changelog.fragments.on_apply` | `delete` | what `draft apply` to a `changelog` target does with the fragments it used: `delete`, `archive` (to `<directory>/archive/<version>/`) or `keep` |

```json
{
  "changelog": {
    "sections": [
      {"id": "features", "title": "✨ Features", "aliases": ["added"]},
      {"id": "fixed", "title": "🐛 Bug Fixes"}
    ],
    "hide": ["tests"],
    "fragments": {"directory": ".changes", "on_apply": "archive"}
  }
}
```

## handoff

The fields of the note [`verlato handoff`](../guide/handoff.md) prints. Unconfigured, the note
has every built-in field with the labels listed in the guide.

| Key | Default | Meaning |
|---|---|---|
| `handoff.title` | `Release handoff` | the note's heading |
| `handoff.fields` | every built-in field | the fields, in order: field ids, or objects `{"field", "label"?, "required"?}`. Built-in ids: `summary`, `changesets`, `packages`, `breaking`, `fragments`, `publish_tag`, `publish_target`, `head_sha`, `mergeable`, `merge_state`, `review_decision`, `unresolved_review_threads`, `validation_summary`, `remaining_blocker`. Any other id is a field of your own, whose value comes from `--field`, `--state-file` or `handoff.values`. `required` fields fail `handoff --check` when unknown (by default the last nine of the built-in ids) |
| `handoff.labels` | | field id → label, to relabel fields without restating `fields` |
| `handoff.values` | | field id → a fixed value (a string, number or boolean), such as `{"publish_target": "crates.io"}` |

```json
{
  "handoff": {
    "labels": {"publish_tag": "Selected publish tag"},
    "values": {"publish_target": "crates.io"}
  }
}
```

An unknown key, an empty or repeated field, or a label for a field that is not listed is a
configuration error when `verlato handoff` runs.

## semver_rules

Per-language semver rulesets for schemas, data models and infrastructure. A ruleset says which
declarative changes imply which release level: a renamed column or Terraform resource is major,
an added optional field minor. It is keyed by the language id IntentumDiff reports for a file;
for a third-party parser, that is its plugin id (`mfl`). Code languages keep the code rules,
where a removed or renamed public symbol is a *possible* breaking change for a reviewer to
confirm. See [Schemas and data models](../guide/concepts.md#schemas-and-data-models).

Unconfigured, the `declarative` preset applies to `hcl` (Terraform, Atlas and other HCL),
`proto` and `graphql`. `sql` is left out because SQL files are as often migrations and queries
as schema definitions; it can be opted in. `"semver_rules": "off"` turns every ruleset off.

```json
{
  "semver_rules": {
    "mfl": "declarative",
    "hcl": {"extends": "declarative", "bumps": {"type_widened": "patch"}},
    "proto": "off"
  }
}
```

A language's value is `"declarative"`, `"off"` or an object:

| Key | Default | Meaning |
|---|---|---|
| `extends` | `declarative` | the levels to start from: `declarative`, or `none` (every rule at `none`) |
| `bumps` | the preset's | rule → `major`, `minor`, `patch` or `none`, overriding the preset (table below) |
| `definition_node_types` | `["block"]` | parser node types that are definitions (tables, columns, resources, fields) |
| `attribute_node_types` | `["assignment", "attribute"]` | parser node types that are `key = value` attributes of a definition |
| `value_node_types` | `{}` | parser node type → attribute key, for child nodes whose label is the value (protobuf's `type`, GraphQL's `field_type`) |
| `type_attributes` | `["type"]` | attribute keys holding a field's type |
| `default_attributes` | `["default"]` | attribute keys giving a field a default, so writers need not supply it |
| `required_when` | `{"nullable": ["false"], "null": ["false"], "optional": ["false"], "required": ["true"]}` | attribute key → the values that make a field required |
| `required_by_default` | `false` | whether a field without a `required_when` attribute is required |
| `type_families` | `[]` | extra widening chains, narrowest first (`[["int32", "int64"]]`), checked before the built-in ones |

The `proto` and `graphql` presets use those parsers' node types: messages, enums, services,
fields and RPCs for protobuf; types, fields and enum values for GraphQL, with each field's type
read from its type node.

| Rule | A definition... | `declarative` |
|---|---|---|
| `removed` | was removed | major |
| `renamed` | was renamed | major |
| `added_required` | was added to an existing definition, is required and has no default | major |
| `made_required` | became required without a default | major |
| `type_narrowed` | changed to a narrower type: `varchar(512)` → `varchar(255)`, `decimal(12,2)` → `decimal(10,2)`, `bigint` → `int`, `text` → `varchar(n)` | major |
| `type_changed` | changed to an unrelated type | major |
| `type_widened` | changed to a wider type | minor |
| `added_optional` | was added to an existing definition and is optional (nullable or defaulted) | minor |
| `added` | was added at the top level (a table, a resource) | minor |

Built-in widening chains: `tinyint` < `smallint` < `mediumint` < `int` < `bigint`, `int8` …
`int64`, `uint8` … `uint64`, `float32` < `float64`, `real`/`float` < `double`, `char` <
`varchar` < `text`, `date` < `timestamp`. Common aliases are folded (`integer`, `int4`,
`character varying`, `double precision`). Two types with the same name compare their size
arguments; `decimal`/`numeric` compare precision, scale and integer digits.

An unknown key, preset, rule or level is a configuration error. `VERLATO_SEMVER_RULES=off`
turns every ruleset off for one run.

## conventional_commits

What happens to a change with neither a Conventional Commit message nor a PR label that names
its kind: `infer` (default) classifies it from the diff, `bucket` lists it under Other,
`require` flags it and makes `draft apply` refuse until it is reviewed, hidden or described by
a fragment. See [Histories without Conventional Commits](../guide/changelog.md#histories-without-conventional-commits).

## targets

Release-note files that `draft apply` can write. Each target has a `path` (relative to the
repository root) and a `format`:

| Format | Output |
|---|---|
| `changelog` | Keep a Changelog-style entries |
| `github-release` | GitHub release notes |

The built-in targets are `changelog` (`CHANGELOG.md`) and `github-release`
(`.github/release.md`). A `targets` object **replaces** that list, so name every target you
use; each needs both `path` and `format`:

```json
{
  "targets": {
    "changelog": {"path": "docs/CHANGELOG.md", "format": "changelog"},
    "github-release": {"path": ".github/release.md", "format": "github-release"},
    "website": {"path": "site/releases.md", "format": "github-release"}
  }
}
```

`verlato draft apply --target` and the MCP `verlato_apply_draft` tool accept `changelog` and
`github-release` (use `--file` / `file` for any other path); the editor service's
`draft.apply` accepts any configured target name.
