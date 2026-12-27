# The VS Code extension

The Verlato extension puts the whole release-note workflow in a VS Code side bar: draft the
notes since your last tag, read each change with what Verlato found in the code, approve or
fix the wording (or ask a model), and write the notes to `CHANGELOG.md` or a release file. It drives the same `verlato`
program as the command line, so everything it does can also be scripted.

![The Release Notes view](../assets/screenshots/vscode-control.png){ width="420" align="right" }

## Install

1. **Install the extension** from the
   [Visual Studio Marketplace](https://marketplace.visualstudio.com/items?itemName=buchochelliq-labs.verlato-vscode) or [Open VSX](https://open-vsx.org/extension/buchochelliq-labs/verlato-vscode)
   (search for *Verlato*, publisher `buchochelliq-labs`), or from a `.vsix` file with
   *Extensions: Install from VSIX...* ([Building from source](../technical/building.md#the-vs-code-extension)).
   It needs VS Code 1.90 or later. Version 0.2.3 is a **Pre-Release**: on the extension's page,
   choose *Install Pre-Release Version* (or *Switch to Pre-Release Version*); a plain *Install*
   offers no version until a stable one is published.
2. **Open a git repository** and click the Verlato icon in the activity bar. With no folder
   open, the Verlato view offers **Open Folder** and **Clone Repository**.
3. Click **Draft release notes**. *Help: Welcome* also lists a five-step *Get started with
   Verlato* walkthrough (**Verlato: Get Started**).

That's all: the extension needs the native `verlato` runtime, and if it can't find one it
downloads the [release bundle](../getting-started.md#from-a-release-bundle) for your platform
from the GitHub release for its runtime version (`verlatoRuntime` in the extension's
`package.json`, `0.2.0-beta.4` for extension 0.2.3), checks it against the release's `SHA256SUMS`, and
keeps it in the extension's storage. **Verlato: Download Runtime** downloads it again (for
example after a failed or interrupted download). To manage the runtime yourself, install it
with `pip install --pre verlato-core`, or set `verlato.runtime.autoDownload` to `false`.

The extension looks for `verlato` in this order:

1. the `verlato.cliPath` setting, when it is not the default `verlato`;
2. a local install: a release bundle unpacked into the extension's own `bin/` directory,
   `target/release/verlato` next to the extension (a source checkout), or a `.venv` in the
   workspace, the extension directory or its parent;
3. `verlato` on `PATH`, if its version has the runtime version's major.minor (a mismatched one is
   skipped, with a note in the *Verlato* output channel);
4. a runtime it downloaded earlier for this runtime version;
5. the release bundle, downloaded now (with `verlato.runtime.autoDownload`; otherwise it asks).

Downloads use VS Code's proxy settings (`http.proxy`). Bundles exist for Linux (x64, arm64),
macOS (Apple Silicon, Intel) and Windows (x64); on other platforms install it with pip.

## The views

The Verlato container has four views. **Release Notes** is open; the other three start
collapsed.

### Release Notes

The main view. Before anything is drafted it explains what Verlato does, shows an example, and
has the range and one button.

![The Release Notes view before the first draft](../assets/screenshots/vscode-welcome.png){ width="420" }

- **Since** and **Up to** are the range: where the previous release ended (your latest tag by
  default; in a repository with no tags, the start of history when it has ten commits or fewer, so
  the first commit is included, and ten commits back otherwise; **Start of history** is in the list
  until the first tag) and the last
  commit to include (`HEAD`). Each lists tags, pull requests, branches and commits.
- **Version name** is the heading of the release. After drafting from a version tag, Verlato
  suggests the next version from the largest SemVer impact in the draft.
- **Draft release notes** reads the commits and builds the draft. No model is needed.

Once there is a draft, the range folds into one line (**Change** reopens it) and the view
shows:

- **Review progress:** one segment per change, coloured by status; click a segment to jump to
  that change. Below it, how many are ready to publish, need review, or are left out.
- **Filters:** *All*, *Needs review*, *Ready*, *Left out*. The **...** menu beside them asks
  the model to reword every change or to suggest a commit message for every commit, adds a
  release-note fragment, and opens the preview panel.
- **Changes**, grouped by section. Each shows its status, the line as it will be written, the
  commit or pull request it came from, and any warning (a possible breaking change, a
  protected configuration file, a commit message that contradicts the code, files that could
  not be reviewed). Its buttons:

    | Button | What it does |
    |---|---|
    | **Approve** | the line is right as written (`accepted`) |
    | **Edit** | rewrite the line in place; Ctrl+Enter saves, Esc cancels |
    | **Reword** | ask the model for wording; the suggestion appears on the change with **Use this**, **Try again** and **Dismiss** |
    | the eye icon | leave the change out of the notes (**Put back** undoes it) |
    | **...** | mark as needs review or ready, go back to the generated wording, write a release-note fragment for the change, open or delete its fragment, show what a model would be sent |

    **What changed** opens the IntentumDiff details, and **Commits** lists the commits (click a
    hash to open the commit; its **...** menu suggests a Conventional Commit message from the
    diff, or starts or ends the range at that commit).

    ![A suggested wording on a change](../assets/screenshots/vscode-suggestions.png){ width="420" }

    *A suggestion from the built-in demo model, which only lists files; a real model writes a
    sentence.*

- **Write bar** (pinned to the bottom): **CHANGELOG.md** and **Release file** write the notes.
  It says when changes still need review, and how many release-note fragments a changelog write
  will use (see [Release-note fragments](#release-note-fragments)).
- **Wording and model:** the model, the tone of suggestions and the privacy mode. *Troubleshooting
  and advanced* has the Ollama checks ([`doctor ollama`](troubleshooting.md#doctor-ollama)),
  the suggestion cache, prompt logging, the MCP server and **Discard review decisions**.

The view's title bar has **Draft Release Notes**, **Preview Release Notes** and **Refresh**;
its **...** menu has the rest. The status bar item shows how many changes need review and
opens the view.

![A change with what changed and its commits](../assets/screenshots/vscode-semantic-review.png){ width="420" }

*What changed* lists the change groups IntentumDiff found (meaningful, refactoring, moved,
style, noise), the symbols added, removed, renamed or re-signatured, guardrail violations and
files it could not review. Items with a possible API break stay in **Needs review** until
someone looks.

The views use Verlato's own colours (deep navy with green and blue) in every VS Code theme.
To follow your colour theme instead, including light and high-contrast themes, set
`verlato.appearance` to `editor`:

![The Release Notes view following a light theme](../assets/screenshots/vscode-control-light.png){ width="420" }

### Release-note fragments

A [fragment](changelog.md#fragments) is a release note written by hand and committed with the
change, in `changelog.d/` (`changelog.fragments.directory`). The extension writes, shows and
consumes them the way the CLI does.

- **Add one:** **Add a Release-Note Fragment...** is in the Command Palette, the view's title
  **...** menu and the **...** menu beside the filters; a change's own **...** menu has **Write a
  release-note fragment for this change**. It asks:
    1. what the fragment is for: a new entry of its own, or a change in the draft (only from the
       palette or menus; a change's menu already knows);
    2. for a change, whether your text **replaces its line** or is **added to its line**;
    3. the section (*Added*, *Fixed*, *Breaking Changes*, ..., with your `changelog.sections`
       titles), or **Keep its section** for a change;
    4. the text, starting from the change's current line when you replace it.

    The runtime writes the file (`fragment.new`, the same as `verlato fragment new`), the view
    drafts again, and the notification's **Open File** opens it. Commit it with your change.
- **In the draft:** a fragment's own entry is labelled **Fragment** and shows the file it came
  from; a change whose line a fragment rewrote is labelled **From a fragment**. Hover over the
  label for the file. The change's **...** menu opens the fragment file (edit it there; **Reload
  Draft** shows the edit) or deletes it, after asking; a deleted fragment goes to the trash, and
  the change goes back to its generated line. Approve, Edit and the other buttons work as on any
  change.
- **On write:** the write bar says how many fragments the draft uses. **CHANGELOG.md** writes
  them into the release and then deletes, archives or keeps them as `changelog.fragments.on_apply`
  says, exactly as `verlato draft apply` does, and the view says which. The **Release file**
  leaves fragments alone.

![A fragment and a change shaped by one in the Release Notes view](../assets/screenshots/vscode-fragments.png){ width="420" }

### Releases

The notes as they will be written, with **Copy**, the changes behind them, and the releases
recorded in state. Clicking a commit starts the Release Notes range after it; **End here**
ends the range at it.

![The Releases view](../assets/screenshots/vscode-releases.png){ width="420" }

### Repository

A tree of what a range can start or end at: pull requests found in commits, tags, branches,
recent commits, and the releases recorded in state. Click a commit to open it. The inline
action (or the context menu) on a tag, branch or commit drafts notes **since** or **up to**
it.

![The Repository view](../assets/screenshots/vscode-sources.png){ width="360" }

### Activity Log

Every command the extension ran, newest first, with its arguments, status and live output.
Model calls stream their progress here: planning, prompting, the response, parsing and the
decision for each suggestion. Prompt and response payloads are hidden unless
`verlato.telemetry.includePromptPayloads` is on (see
[Model telemetry](../technical/model-telemetry.md)). Running requests can be cancelled.

![The Activity Log view](../assets/screenshots/vscode-activity.png){ width="420" }

## The preview panel

**Verlato: Preview Release Notes** opens the draft in an editor tab: every item with its
summary (and the original generated summary when it was edited), kind, area, status and
confidence, where the summary and the classification came from, the changed-file evidence,
PR and commit links, signals, files and reviewer. It stays in step with the Release Notes
view while it is open, and no longer opens by itself.

![The preview panel](../assets/screenshots/vscode-preview.png)

## The review workflow

![Draft, review and write, from start to finish](../assets/recordings/vscode-workflow.gif){ width="420" }

1. Click **Draft release notes**. The range starts at your latest tag.
2. Read the changes under **Needs review** first: open *What changed*, check the commits, and
   **Approve** the line, **Edit** it, or leave the change out.
3. For weak wording, click **Reword** (or reword every change from the **...** menu), then
   **Use this** on the suggestion you like. Applied suggestions keep their provenance:
   provider, model, prompt hash, tone and time.
4. Write the notes to **CHANGELOG.md** and/or the **Release file**. The files are ordinary
   Markdown in your repository, so review the diff and commit as usual.

Every action is the same as a CLI command: Approve is `verlato draft review --status
accepted`, using a suggestion is `verlato draft suggest --id`, and so on.

## Commands

All are in the Command Palette under **Verlato:**. Commands that act on one change ask which
change when run from the palette.

| Command | What it does |
|---|---|
| Draft Release Notes | draft for the range in the Release Notes view |
| Draft Release Notes for a Range... | pick where to start and the version name, then draft |
| Preview Release Notes | open the preview panel (drafting first if needed) |
| Write Notes to CHANGELOG / Write Notes to Release File | write the draft to the `changelog` / `github-release` target |
| Add a Release-Note Fragment... | write a fragment in `changelog.d/` for a new entry or a change in the draft (`fragment.new`) |
| Refresh | reload tags, branches and commits, and the draft |
| Reload Draft | read the draft again for the current range |
| Open Release Notes / Show Activity Log | show that view |
| Approve a Change... / Mark a Change as Ready... / Mark a Change as Needs Review... | set a change's review status |
| Leave a Change Out of the Notes... / Put a Hidden Change Back... | leave a change out of (or put it back into) the written notes |
| Edit the Wording of a Change... / Reset the Wording of a Change... | replace a change's line / go back to the generated one |
| Suggest Wording for a Change... | ask the model for wording for one change |
| Show the Model Prompt for a Change... | show the exact prompt for one change (`draft prompt`); calls no model |
| Choose AI Model... | choose where suggested wording comes from (and the Ollama model name) |
| Discard Review Decisions... | clear unpublished review state  |
| Open Settings / Get Started | the extension's settings / the walkthrough |
| Show Diagnostics | which `verlato` executable is used, where it was looked for, the service status, engine and model |
| Check IntentumDiff Engine | `verlato doctor engine` |
| Start MCP Server | run `verlato serve` in a terminal (see [The MCP server](mcp.md)) |
| Download Runtime | download the native runtime again |

## Settings

All settings are under **Verlato** in the Settings editor, grouped as *Verlato*, *Model*,
*Wording*, *Privacy* and *Suggestion Performance*. The extension passes them to
`verlato` as [environment variables](../reference/environment.md), so they override
`verlato.json`.

| Setting | Default | Purpose |
|---|---|---|
| `verlato.cliPath` | `verlato` | path to the `verlato` executable; `verlato` means: find or download it |
| `verlato.runtime.autoDownload` | `true` | download the native runtime from GitHub Releases when none is found |
| `verlato.serviceMode` | `auto` | `auto` uses the long-running `verlato service` for core flows; `cli` runs one command per action |
| `verlato.diffEngine` | `intentumdiff` | `intentumdiff` or `git` evidence |
| `verlato.semanticParallelism` | `0` | worker threads for uncached commit reviews (0 = automatic: up to 4) |
| `verlato.semanticCrossFile` | `false` | detect symbols moved or renamed between files; roughly doubles review time |
| `verlato.modelProvider` | `ollama` | provider, or `configured` to use `verlato.json` and the environment |
| `verlato.ollamaModel` | `gemma4:latest` | Ollama model |
| `verlato.ollamaSuggestionModel` | (empty) | a smaller Ollama model for suggestions only |
| `verlato.ollamaEndpoint` | `http://127.0.0.1:11434/api/chat` | Ollama chat endpoint |
| `verlato.ollamaTimeoutSeconds` | `120` | timeout per Ollama request |
| `verlato.ollamaStreamResponses` | `true` | stream Ollama output into the Activity Log view |
| `verlato.maxModelItems` | `25` | above this many changesets, model calls are skipped (-1 disables the guard) |
| `verlato.suggestionCount` | `1` | suggestions per item |
| `verlato.suggestionParallelism` | `2` | suggestion requests at once |
| `verlato.suggestionBatchSize` | `5` | items per structured model request |
| `verlato.suggestionStrategy` | `auto` | see [Suggestion strategies](models.md#suggestion-strategies) |
| `verlato.modelPrivacy` | `metadata-only` | see [Privacy modes](privacy.md) |
| `verlato.allowRemotePatches` | `false` | allow `trusted-provider-patch` for remote providers |
| `verlato.commitIntentInference` | `false` | infer Conventional Commit intent for low-signal commits before grouping |
| `verlato.suggestionAutoWarmCache` | `false` | warm the suggestion cache in the background after loading a draft (Ollama) |
| `verlato.suggestionPromptProfile` | `conservative` | prompt budget: `conservative`, `lean` or `minimal` |
| `verlato.suggestionAdaptiveRecommendations` | `false` | show tuning advice for suggestion runs |
| `verlato.suggestionTone` | `release-note` | `release-note`, `concise`, `technical` or `customer-facing` |
| `verlato.styleGuidance`, `verlato.projectVocabulary`, `verlato.bannedPhrases`, `verlato.specificityFloor` | | see [Writing style and vocabulary](style.md) |
| `verlato.feedbackIncludeText` | `false` | store full accepted/edited summary text in feedback |
| `verlato.telemetry.includePromptPayloads` | `false` | show full prompts and responses in Activity |
| `verlato.telemetry.includeReasoningPayloads` | `false` | show provider-exposed reasoning text |
| `verlato.telemetry.redactPayloads` | `true` | redact likely secrets from payloads |
| `verlato.telemetry.debugModelLogPath` | (empty) | append model telemetry to this JSONL file |
| `verlato.appearance` | `verlato` | `verlato` uses Verlato's own colours; `editor` follows the VS Code colour theme |
| `verlato.notifications.successLevel` | `visible` | `quiet` never shows success notifications; with `visible` they appear only when the Release Notes view is not on screen |

## When something goes wrong

Errors appear at the top of the Release Notes view with what happened, what to do, and
buttons that do it; the raw error text is one click away under *Error text*.

- **"This folder is not a git repository":** **Initialize repository** or open another folder.
- **"Ollama is not answering":** start Ollama, or **Choose a different model**. The draft is
  unaffected; only suggested wording needs a model.
- **"The IntentumDiff engine could not start":** **Download runtime** again, or **Check
  engine**. From a notification, **Use Git Engine** switches `verlato.diffEngine` to `git` for
  the workspace.
- **"Verlato's runtime is not installed":** **Download runtime**, or set `verlato.cliPath`.
- More in [Troubleshooting](troubleshooting.md).
