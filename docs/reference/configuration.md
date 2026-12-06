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
| `semver_rules` | `declarative` for `hcl`, `proto`, `graphql` | per-language rulesets that give declarative changes (renamed resources, columns, fields) a release level ([details](#semver-rules)) |
| `commit_intent_inference` | `off` | `low-signal` infers Conventional Commit intent for vague commits ([details](../guide/models.md#commit-intent-inference)) |
| `feedback_include_text` | `false` | keep accepted and edited summary text in feedback events |
| `summary_style` | `prose` | how a summary is written without a model: `prose`, a release-note sentence ("Renamed `open_tasks` to `pending` (possible breaking change)."), or `evidence`, the diagnostic evidence summary Verlato 0.1 used ([details](../guide/concepts.md#summaries)) |

### Semver rules

In a declarative language (Terraform, protobuf, GraphQL, a data-model language) some changes
break every consumer: Terraform destroys and recreates a renamed resource, a renamed column
breaks every query that reads it. A **ruleset** gives those changes a release level that no
commit message, label or model can lower. Rulesets are keyed by the language id IntentumDiff
reports for a file, which for a third-party parser is its plugin id:

```json
{
  "semver_rules": {
    "mfl": "declarative",
    "hcl": { "extends": "declarative", "bumps": { "renamed": "minor" } },
    "proto": "off"
  }
}
```

A value is `"declarative"` (the preset), `"off"`, or an object. The `declarative` preset
applies to `hcl`, `proto` and `graphql` without configuration; Metaforge's `.mfl` (plugin id
`mfl`) and other third-party model languages opt in by id.

| Rule | Preset level | Fires when |
|---|---|---|
| `removed` | `major` | a definition (column, table, resource, field) was removed; only the outermost one is listed |
| `renamed` | `major` | a definition was renamed: the engine's `RENAME`, a modification whose definition name changed, or the only deletion and addition of the same kind in the same scope |
| `added_required` | `major` | a field was added to an existing definition, is required and has no default |
| `made_required` | `major` | an existing field became required without a default |
| `type_narrowed` | `major` | a field's type narrowed: `varchar(512)` → `varchar(255)`, `decimal(12,2)` → `decimal(10,2)`, `bigint` → `int`, `text` → `varchar(n)` |
| `type_changed` | `major` | a field's type changed to an unrelated type |
| `type_widened` | `minor` | the reverse of narrowing |
| `added_optional` | `minor` | an optional (nullable or defaulted) field was added to an existing definition |
| `added` | `minor` | a new top-level definition (a table, a resource) |

The object form:

| Key | Default | Meaning |
|---|---|---|
| `extends` | `"declarative"` | start from the preset, or `"none"` (every rule `none`) |
| `bumps` | the preset | rule → `major`, `minor`, `patch` or `none` |
| `definition_node_types` | `["block"]` | parser node types that are definitions |
| `attribute_node_types` | `["assignment", "attribute"]` | parser node types that are `key = value` attributes |
| `type_attributes` | `["type"]` | attribute keys holding a field's type |
| `default_attributes` | `["default"]` | attribute keys giving a field a default |
| `required_when` | `{"nullable": ["false"], "null": ["false"], "optional": ["false"], "required": ["true"]}` | attribute values that make a field required |
| `required_by_default` | `false` | whether a field with none of those attributes is required |
| `type_families` | none | extra widening chains, narrowest first (`[["int32", "int64"]]`), checked before the built-in ones (integers, floats, `char` < `varchar` < `text`, `date` < `timestamp`) |

Both revisions of a file in a ruleset language are parsed with the bundle's parser and their
definitions compared; same-name types compare their size arguments (`decimal`/`numeric` compare
precision, scale and integer digits). A finding's level is a floor for the item: `major` makes
it `breaking`. Findings are recorded in the semantic evidence as `model_changes` with the
qualified symbol, the change, `before`/`after` types and the rule, and the highest level as
`rule_bump`. Only type values and requiredness are kept, and only for ruleset languages.

Rulesets are part of the semantic cache key, so editing them re-reviews.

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
