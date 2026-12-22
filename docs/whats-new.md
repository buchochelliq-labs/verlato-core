# What's new in Verlato 0.2

Verlato 0.2 is a rewrite. The release notes read like release notes without a model, a model
(if you use one) sees what the code did instead of a raw diff, the VS Code extension is
built around one flow, and everything runs as one native program on Linux, macOS and Windows.
Every example on this page comes from a real run, mostly on the
[taskboard demo repository](technical/screenshots.md) the screenshots use, and says where it
came from.

## Release notes that read like release notes

Without a model, a draft used to repeat the evidence Verlato had gathered, word for word. In
0.2 each line is a release-note sentence written from the commit or PR title and the semantic
review: Conventional Commit prefixes are dropped, the verb is put in the past tense, and what
IntentumDiff found is named, with a possible API break marked on the change that causes it. A
vague title like `wip` is replaced by what the code shows.

=== "0.2: prose (default)"

    ![The taskboard draft with prose summaries](assets/screenshots/cli-summary-prose.png)

=== "Before: evidence summaries"

    ![The same draft with VERLATO_SUMMARY_STYLE=evidence](assets/screenshots/cli-summary-evidence.png)

The "before" is the same unreviewed draft with `summary_style: "evidence"`, which restores the
old wording; the evidence is still there in `draft json`, the extension's *What changed* and
anything you send to a model. See [Concepts](guide/concepts.md).

## One line per pull request, titled like the pull request

A merged pull request used to be titled `Merge pull request #12 from demo/feature/csv-export`,
and a PR that touched several areas became one line per area. Now each PR is one item titled
like the PR: from GitHub's read-only API when a token is available, otherwise from the merge
commit, the branch's own commits or the branch name. In the demo, PR #12 reads
"Export the board as CSV (PR #12)." See
[Pull-request mapping](guide/concepts.md#pull-request-mapping).

Ranges also start in the right place when a release was squash-merged and the squash commit
tagged: Verlato finds the commit with the tag's tree on the first-parent history and starts
there, so already-released PRs don't come back. See [Ranges](guide/concepts.md#ranges).

## A model sees what changed, not a raw diff

When you ask a model for better wording, Verlato sends it IntentumDiff's review of the code:
which functions were added, renamed or re-signatured, what was only moved or reformatted, and
whether a public API may have broken. Under the default
[privacy mode](guide/privacy.md), `metadata-only`, no patch text leaves the machine at all.
Here is the `fix` changeset from the demo (three commits: the fix, a rename and a `wip`).

=== "What the model is given (0.2)"

    ```text
    Diff summary: IntentumDiff semantic review: additive changes only; 1 file(s) reviewed;
    groups: meaningful:4, refactoring:1, noise:1; added: overdue; renamed: open_tasks -> pending;
    possible API break (public symbol removed, renamed or re-signatured; callers may need
    updating): open_tasks -> pending; ...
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

    From `verlato draft prompt --from-latest-tag --id <id>`, which shows the exact prompt
    without calling a model. The privacy record in the same output says
    `"raw_patch_chars_sent": 0` of 1,534 available.

=== "A raw diff"

    ```diff
    @@ -13,6 +15,9 @@ class Board:
             self.tasks: list[Task] = []

         def add(self, title, tags=None):
    +        title = title.strip()
    +        if not title:
    +            raise ValueError("A task needs a title")
             task = Task(title=title, tags=tags or [])
    @@ -24,5 +29,8 @@ class Board:
    -    def open_tasks(self):
    +    def pending(self):
             return [t for t in self.tasks if not t.done]
    +
    +    def overdue(self, today):
    +        return [t for t in self.pending() if t.due and t.due < today]
    ```

    An excerpt of `git diff 5ca28fd 249231a`. Nothing in it says that removing `open_tasks`
    may break callers, or that the `wip` commit added a feature.

See [Semantic evidence](technical/semantic-evidence.md) for everything a review contains.

## A VS Code view built around draft, review, write

The extension was redesigned around one flow. A first-run screen explains what Verlato does
and drafts with one button; a draft shows review progress and filters; each change has the
line that will be written, its warnings, **Edit** in place and **Reword** with a model; and a
pinned bar writes the notes to `CHANGELOG.md` or a release file. It downloads its own runtime
when it can't find one, follows light themes with `verlato.appearance: editor`, and has a
five-step walkthrough. See [The VS Code extension](guide/vscode.md).

| 0.2.0-beta.1 | 0.2 |
|---|---|
| ![The Control view before the redesign](assets/showcase/vscode-before-0.2.0-beta.1.png){ width="380" } | ![The Release Notes view in 0.2](assets/screenshots/vscode-control.png){ width="380" } |

The "before" is the screenshot from `main` before the redesign (`docs/assets/screenshots/vscode-control.png`
at commit `cfd86a7`), made from the same demo repository.

![Draft, review and write in the Release Notes view](assets/recordings/vscode-workflow.gif){ width="420" }

## Your changelog, your sections

Rename, merge, reorder and hide sections in `verlato.json`; keep the headings your
`CHANGELOG.md` already uses; write notes by hand as fragments in `changelog.d/`; and decide what
happens to commits that don't follow Conventional Commits. Breaking changes can't be hidden.

| Default | Custom sections and a fragment |
|---|---|
| ![The default sections](assets/screenshots/cli-draft-preview.png) | ![Custom sections, a fragment and the resulting draft](assets/screenshots/cli-changelog-sections.png) |

`draft json --stats` summarises the draft: counts per section, SemVer impact and the suggested
bump, and where each line came from.

![Draft stats for the same draft](assets/screenshots/cli-draft-stats.png){ width="520" }

See [Changelog sections and fragments](guide/changelog.md).

## Native, and faster

Verlato used to be a Python package that called the IntentumDiff engine through its Python
binding. Since 0.2 it is one native Rust program with the engine linked in, and the Python
package is a thin wrapper around it. Python, Node and network access are not needed to run it.

Timings for `verlato draft json` over 28 commits of this repository
(`v0.2.0-beta.1..v0.2.0-beta.2`), three runs each on a 4-vCPU Linux container, with the
semantic cache and the GitHub lookup off:

| Engine | Python implementation | Native (0.2) |
|---|---|---|
| IntentumDiff (semantic review) | 71–75 s | 22–23 s |
| `git` (text patches) | 0.31–0.34 s | 0.16–0.18 s |

The Python implementation is commit `33ca31a`, the last one that had it, with its own engine
(`intentumdiff-python` 0.0.2b2); the native build uses IntentumDiff 0.0.3b2, so the semantic
row compares two engine versions as well as two runtimes. The Python implementation drafted 16
items; native drafts 7, one per pull request, and the same 16 with `split_prs_by_area: true`.

## Everywhere you work

| Where | What you get |
|---|---|
| PyPI | `pip install --pre verlato-core`: abi3 wheels for CPython 3.12+ on Linux (x86_64, arm64), macOS (Apple Silicon, Intel) and Windows (x64), about 22–24 MB each with the parser bundle |
| GitHub Releases | a self-contained bundle per platform (the `verlato` executable plus its parsers) with `SHA256SUMS` |
| Visual Studio Marketplace and Open VSX | the extension as a Pre-Release; it downloads the bundle for your platform and checks it |
| MCP clients | `verlato serve` gives Claude Code, Codex, GitHub Copilot and other agents tools to draft, review and apply notes ([The MCP server](guide/mcp.md)) |

Every release is built and published by [rab](technical/releasing.md), and a pull request that
touches the runtime builds and imports the wheels on all three operating systems before it
merges.

## Built on shared parts

- **IntentumDiff** reviews every commit; Verlato pins a release of it and drops its own
  workarounds as the engine improves ([The move to Rust](technical/rust-migration.md#upstream-intentumdiff-issues)).
- **`model-kit`** holds everything that calls a model (providers, privacy modes, request
  audits, the model log) without Verlato's prompts, so other programs can use it
  ([Extension points](technical/extending.md#using-the-model-layer-on-its-own-model-kit)).
- **Extension points** let another binary add forges, providers, policies and commands
  without patching core; that is how [Verlato Enterprise](open-core.md) is built.

The full list of changes is in the [changelog](changelog.md).
