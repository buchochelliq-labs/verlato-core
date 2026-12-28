# Concepts

## Ranges

Every Verlato command that looks at history works on a **range**: the commits reachable from
`--head` (default `HEAD`) but not from `--base`, like `git log base..head`. Choose the base
one of four ways:

| Option | Base |
|---|---|
| `--base <ref>` | any tag, branch or commit |
| `--from-latest-tag` | the latest tag reachable from `--head` |
| `--from-latest-published` | the most recent version recorded with `verlato state mark-published` (it must also be a git ref, so record tag names) |
| `--from-root` | the start of history, for a first release: every commit up to `--head`, the root commit included |

Give exactly one. Add `--or-root` to `--from-latest-tag` or `--from-latest-published` to fall
back to the start of history when there is no tag or published release yet, instead of failing.
The fallback is opt-in: in a shallow clone, or with tags not fetched, falling back silently would
draft the whole history.

A range from the start of history has the base `(root)`: items and draft documents record it as
their `base_ref`, and the editor service, the MCP server and `--base` accept it too. The root
commit is reviewed against the empty tree, so the files and definitions it holds are additions.
 The VS Code extension's Release Notes view has the same pickers, called *Since* and *Up to*.

Verlato follows `--head`'s first-parent history, so a merged pull request counts once. A base
that is not on that history needs care. This is common when a release branch is squash-merged
into `main` and the squash commit is tagged: none of the release branch's commits are
ancestors of the tag, and `tag..head` would list every change the tag already shipped. So:

- When the base is not on `--head`'s first-parent history, Verlato looks there for the newest
  commit whose tree is exactly the base's tree. That commit is the same release, and the range
  starts from it. It says so on stderr: `verlato: v0.0.5 is not on HEAD's first-parent
  history; using d2f8951, which has the same tree as v0.0.5, as the base.`
- When there is no such commit and the base is not an ancestor of `--head` at all, Verlato
  keeps the base and warns how many first-parent commits the range holds, since some of them
  may already have shipped. Pass the right commit with `--base` instead.

`--from-latest-tag` works the same way.

A project whose history is not in git (Mercurial, plain folders or a tool's own snapshots) can
supply it with `--revisions`; `--base`, `--head` and the tags are then its revision ids and tag
names. See [Release notes without git](history.md).

## From commits to release notes

```text
commits ──► changesets ──► change items ──► draft ──► CHANGELOG.md / release notes
         group          classify       review        apply
```

1. **Collect.** Verlato reads the range's commits with git, along with their changed files.
   With the default IntentumDiff engine it also reviews each commit semantically (see
   [Semantic evidence](../technical/semantic-evidence.md)). Reviews are cached per commit in
   `.verlato_semantic_cache.json`, so later runs only review new commits.
2. **Group.** Commits become **changesets** (also called groups). A merged pull request is
   one changeset, whatever areas it touches. Its areas are facets of its evidence
   (`files_by_area`), not separate release-note lines (`split_prs_by_area: true` restores the
   split of earlier versions). A PR is only split when its commits carry different authored
   Conventional Commit scopes. Commits outside pull requests are grouped when they share a Conventional
   Commit type and scope, or when adjacent commits touch overlapping files; the reason is
   recorded as the item's `grouping_reason`. Which commits belong to which PR comes from
   merge commits (`standard-git`, the default) or, optionally, the GitHub API (see
   [PR mapping](#pull-request-mapping)).
3. **Classify.** Each changeset becomes a **change item** with:
    - a **kind**, which decides its section: Breaking Changes, Added, Changed, Deprecated,
      Removed, Fixed, Security, Documentation, Performance, Refactoring, Tests, Build,
      Internal, Other;
    - an **area** (`api`, `frontend`, `backend`, `docs`, `tests`, `infra` or `general`), from
      PR labels or the changed paths;
    - an **audience** and a **SemVer impact** (`major`, `minor`, `patch`, `none`);
    - a **title** and **summary**;
    - a **confidence** between 0 and 1;
    - its **evidence**: labels, files, commit signals, and the semantic review.

    Signals are weighed in this order: release-note fragments, authored Conventional Commits,
    PR labels, what the PR says it is, the semantic review, then changed-file statuses and
    paths. What the PR says it is comes from its branch prefix (`fix/`, `bugfix/` or
    `hotfix/` → Fixed; `feat/` → Added; `docs/` → Documentation; `chore/` → Internal; also
    `perf/`, `refactor/`, `test/`, `build/`, `ci/`, `security/`), or else a fix stated in its
    title (`Fix …`, "… works again", "… no longer crashes") or in the first paragraph of its
    description. The semantic review says what kind of code changed. Whether that change is a
    fix is intent, so it does not override these. A change that is only release mechanics (a
    `package.json` version bump with its lockfile and changelog, activation events VS Code
    derives on its own, menu entries reordered) is Internal unless a Conventional Commit or
    label says otherwise (`release-mechanics`). A model, if one is
    configured, can improve the summary and help with low-confidence classifications, but
    never decides on its own. Sections, their titles and order, fragments and what happens to
    commits without a Conventional Commit message are configurable: see
    [Changelog sections and fragments](changelog.md).
    Changes to schemas, data models and infrastructure follow
    [semver rules](#schemas-and-data-models) instead: they set the item's SemVer level
    directly.
4. **Draft.** The items for a range form a **draft**: sections of items, plus the rendered
   Markdown for a changelog and for GitHub release notes.
5. **Review and apply.** You accept, edit or hide items, then write the draft into a target
   file.

## Schemas and data models

For schemas, data models and infrastructure, the compatibility rules are mechanical. A renamed
column breaks every query that reads it, and Terraform destroys and recreates a renamed
resource. Verlato applies a **semver ruleset** to these files, so the release level and the
note follow from what changed:

| Change | Level |
|---|---|
| a definition removed or renamed | major |
| a required field (not nullable, no default) added, or a field made required | major |
| a type narrowed (`varchar(512)` → `varchar(255)`) or changed to an unrelated type | major |
| a type widened, an optional field added, a new top-level definition | minor |

By default the rules apply to Terraform and other HCL, protobuf and GraphQL. With three `wip`
commits that rename `users.display_name`, narrow `users.email` and add a nullable
`users.nickname` in an HCL schema, the draft reads:

```markdown
### Breaking Changes
- Renamed `users.display_name` to `users.full_name`; changed the type of `users.email` from `varchar(512)` to `varchar(255)`; added `users.nickname`. Major bump: `users.display_name` renamed to `users.full_name`; `users.email` type narrowed.
```

Without the rules the same history would be a patch, "Updated `schema.hcl`.". A third-party
model language (such as `.mfl`) is opted in by its parser's plugin id, and every level can be
changed: `"semver_rules": {"mfl": "declarative", "hcl": {"bumps": {"type_widened": "patch"}}}`.
See [`semver_rules`](../reference/configuration.md#semver_rules) for the options and
[Semantic evidence](../technical/semantic-evidence.md#semver-rules-for-schemas-and-data-models)
for how definitions are compared.

## Summaries

Without a model, each item's summary is a **release-note sentence** written from the changeset's
title and its semantic evidence (`summary_style: "prose"`, the default):

- The title's Conventional Commit prefix and scope are dropped, and its leading verb is put in
  the past tense: `feat(api): add export endpoint` becomes "Added export endpoint.", and
  `fix(api): handle empty export` "Fixed handling of empty export.".
- Facts from the semantic review are added when they say something the title does not:
  renamed, removed and re-signatured public symbols (marked "possible breaking change"),
  optional parameters added to existing functions, and the symbols a feature adds.
  `Update app helpers` reads "Updated app helpers. Removed `gone` (possible breaking change);
  added optional parameters to `greet`; added `fresh`."
- A title that says nothing (`wip`, `misc`, `fix stuff`), or that starts with a
  work-in-progress marker (`wip settings`, `WIP: settings`, `[wip] …`, `tmp …`), is replaced
  by the facts:
  "Renamed `fresh` to `renamed_fresh` (possible breaking change).", or, without a semantic
  review, the changed files ("Updated `src/app.py`.").
- Breaking changes say so, formatting-only and refactoring-only changes are marked as such,
  and nothing is claimed that the title or the evidence does not say.
- A pull request's title already says what it does, so its sentence is the title, followed by
  the first sentence of the PR description when it is known (from the
  [GitHub API](#pull-request-mapping)) and the whole line still fits. The symbols it added are left to the evidence; a
  possible breaking change is still named. `Big change across areas (#12)` reads "Big change
  across areas. Changed the signature of `render` (possible breaking change)."

The rendered notes use the sentence as the entry, followed by the PR: `- Big change across
areas. Changed the signature of `render` (possible breaking change) (PR #12).`
The diagnostic evidence summary ("IntentumDiff semantic review: behavioral changes; 1 file(s)
reviewed; …") stays in the item's evidence (`evidence_summary` in the draft JSON), where the
VS Code extension and models read it. `--include-provenance` adds it to each line, with the
item's commits, and prints the range once above the sections:

```markdown
Range: `v1.0.0..HEAD`

### Fixed
- Stay quiet in folders that aren't git repositories (PR #8). [commit 3f2a9c1; evidence: IntentumDiff semantic review: …]
```

A model, when configured, writes the summary instead. `summary_style: "evidence"` (or
`VERLATO_SUMMARY_STYLE=evidence`) restores the earlier behaviour, where the summary *was* the
evidence summary and each entry read `- <title>: <evidence summary>`.

The two styles side by side, on the same draft, are in
[What's new in Verlato 0.2](../whats-new.md#release-notes-that-read-like-release-notes).

## Review status

Every item has one of these statuses:

| Status | Meaning |
|---|---|
| `needs-review` | Verlato is not confident enough (confidence below 0.8), or the evidence needs a human look |
| `ready` | confident enough to publish as is (confidence 0.8 or more) |
| `accepted` | a reviewer approved it |
| `edited` | a reviewer replaced the summary (set automatically when you save a summary) |
| `hidden` | left out of the rendered notes, but kept in the draft data |

The semantic review routes items to `needs-review` whatever their messages say:

- **possible API breaks**: exported or public functions, methods or classes removed, renamed
  or re-signatured outside tests, or a VS Code extension's contributed commands, settings or
  views removed or renamed (`semantic:api-break-candidate`). Locals, private and non-exported
  symbols, Markdown headings and data keys never are; see
  [the public surface](../technical/semantic-evidence.md#the-public-surface);
- **guardrail violations**: protected settings changed, per the repository's
  `intentumdiff.yaml` (`semantic:guardrail`);
- **contradictions**: a `feat:`, `fix:` or `perf:` commit whose changes are formatting only
  (`semantic:conflict`).

## State

Verlato keeps its memory in `.verlato_state.json` at the repository root (change with
`state_path` or `VERLATO_STATE_PATH`):

- **items** that were generated or reviewed, with their review status, reviewer, edited
  summary and the provenance of applied model suggestions;
- **publication**: whether each item was published and in which release (`published_in`),
  which also gives each item its area's release **lineage**;
- **feedback events** from reviews and suggestions (hashes and metrics by default; see
  [Writing style and vocabulary](style.md#feedback)).

Items are matched by a **checksum** of their PR, commits, title and area, so re-running a
scan
never duplicates them, and review decisions survive later runs. For a PR found from its commit
subject, the checksum uses that subject and the area of its files, so a title or labels found
later (from the GitHub API or the merge commit) keep the item's id. Commands that change state:
`generate`, `draft review`, `draft suggest` (when applying), `feedback record`,
`state mark-published` and `state clear-working`. Everything else only reads.

Other files Verlato may create next to it: `.verlato_semantic_cache.json` (semantic reviews)
and `.verlato_suggestion_cache.json` (model suggestions). All three are local working files;
most projects add `.verlato_*` to `.gitignore`.

## Targets

A **target** is a file the draft is applied to. Two are built in, and both can be configured
in [`verlato.json`](../reference/configuration.md#targets):

| Target | Default path | Format |
|---|---|---|
| `changelog` | `CHANGELOG.md` | Keep a Changelog-style entries (`### v1.1.0 (date)`, `### Added`, ...) |
| `github-release` | `.github/release.md` | GitHub release notes (`## v1.1.0 - date`, `### Added`, ...) |

`draft apply` creates the file or adds the new release to it.

## Pull-request mapping

`VERLATO_PR_ADAPTER` chooses how commits are matched to pull requests:

- `standard-git` (default): from merge commits such as "Merge pull request #12 from ...".
  Squash-merged PRs are recognised by a trailing `(#12)` in the subject. A merge commit's
  subject is no title, so a merge-commit PR is named, in order, by:
    1. the GitHub REST API (read-only), which also brings in the PR's body, labels and branch.
       This needs a token (`GITHUB_TOKEN`, `GH_TOKEN`, or the GitHub CLI's `gh auth token`) and
       a repository on GitHub (an `origin` on github.com, or `VERLATO_GITHUB_REPO`). Turn it off
       with `github_lookup: "off"` in `verlato.json` or `VERLATO_GITHUB_LOOKUP=off`. If a
       lookup fails (offline, no access, rate limit), Verlato says so once and uses local git;
    2. the merge commit's body, where GitHub writes the PR title for merges made in the web UI;
    3. the first commit the PR's branch adds that touches the merged changes (commits that
       carry other PRs, such as a release squash brought in from the base branch, are skipped);
    4. the branch name, humanised: `fix/virtual-workspaces` becomes "Virtual workspaces".

  The branch (`head_ref`) is taken from the merge subject either way.
- `github`: the GitHub REST API (read-only), which also brings in PR titles, bodies and
  labels. It needs `VERLATO_GITHUB_REPO=owner/repo` and `GITHUB_TOKEN` (or `GH_TOKEN`);
  without them Verlato falls back to `standard-git`.
- `none`: no PR mapping; every changeset comes from commit grouping.

## Engines

The **diff engine** decides where change evidence comes from:

- `intentumdiff` (default): the semantic review described above.
- `git`: legacy text-patch evidence (changed-file statuses, paths and representative hunks).
  No parser bundle needed, but no semantic signals either.

Choose with `diff_engine` in `verlato.json`, `VERLATO_DIFF_ENGINE`, the global `--diff-engine`
option, or the `verlato.diffEngine` VS Code setting.
