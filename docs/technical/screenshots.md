# Screenshots and recordings

The screenshots and recordings in this documentation and the READMEs
(`docs/assets/screenshots/`, `docs/assets/recordings/`) are
generated, so they always show the current product:

```sh
cargo build --release -p verlato
scripts/fetch_intentumdiff_parsers.sh
(cd vscode-extension && npm ci)
scripts/screenshots/capture.sh
```

`capture.sh` needs Node 22+, Playwright with Chromium, and ffmpeg. It:

1. creates the **taskboard** demo repository with `scripts/screenshots/make_demo_repo.sh`: a
   tiny Python project with a tagged release, a merged pull request, a fix, a rename, a vague
   `wip` commit, a formatting-only commit and a docs commit, with a fixed author and fixed
   dates so commit and item IDs never change;
2. records a few review decisions with the real CLI (one item accepted with an edited summary,
   one hidden);
3. runs `scripts/screenshots/vscode_views.js`, which loads the **extension's own code** under
   Node with a stand-in for the `vscode` module (`fake-vscode.js`): the real `VerlatoClient`
   runs the real `verlato` executable against the demo repository, and the real view
   renderers (`buildReleaseControlHtml`, `buildReleaseReleasesHtml`,
   `buildReleaseActivityHtml`, `PreviewPanel`, `ReleaseSourcesProvider`) produce the HTML.
   Playwright captures it with VS Code's Dark Modern theme variables (`theme.js`, which also
   has Light Modern for the light capture) at twice the resolution;
4. runs `scripts/screenshots/cli.js`, which runs `verlato --help`, `verlato doctor engine` and
   `verlato draft preview` in the demo repository and captures their output in a terminal
   frame;
5. copies the semantic review capture to `vscode-extension/media/semantic-review.png` for the
   Marketplace page;
6. creates a second, unreviewed copy of the demo repository and runs
   `scripts/screenshots/record.js`. For the editor recording, the extension's real view
   provider runs with the same stand-in, Chromium shows its HTML, and each click goes to the
   provider, which runs the real `verlato`: the run ends with `CHANGELOG.md` written. Only the
   pointer is drawn on. It shows the view itself, not the VS Code window around it. The
   terminal recording reveals the output of real commands. Both are GIFs, so they play on
   GitHub and the extension stores, and are built from stills with fixed durations. The
   workflow recording is copied to `vscode-extension/media/workflow.gif`.

The demo repositories live under `/srv/demo` (override with `DEMO_DIR`): `taskboard` (reviewed), `recording/taskboard`, `compare/taskboard`, `changelog/taskboard` and `fragments/taskboard`, and the parser
bundle is linked at `/opt/verlato/wasm`, so no machine-specific path appears in an image. The
model provider is the deterministic `mock`, so the captures need no model and are
reproducible. Look at every image before committing it.

| File | Shows |
|---|---|
| `vscode-welcome.png` | the Release Notes view before the first draft |
| `vscode-control.png` | the Release Notes view with a draft |
| `vscode-control-light.png` | the same with `verlato.appearance` set to `editor`, in a light theme |
| `vscode-suggestions.png` | one change with a suggested wording |
| `vscode-semantic-review.png` | one change with *What changed* and *Commits* expanded |
| `vscode-fragments.png` | a change rewritten by a release-note fragment (**From a fragment**) and a fragment's own entry (**Fragment**) with its menu open, and the write bar's fragment note; `vscode_views.js --fragments-repo` writes the two fragments through the extension's client (`fragment.new`) in a fourth copy, `fragments/taskboard` |
| `vscode-releases.png` | the Releases view |
| `vscode-activity.png` | the Activity Log view with a suggestion run expanded |
| `vscode-preview.png` | the preview panel |
| `vscode-sources.png` | the Repository view |
| `recordings/vscode-workflow.gif` | the Release Notes view: draft, edit, approve, name the version, write |
| `recordings/cli-draft.gif` | `verlato draft preview`, then `draft apply` |
| `cli-help.png`, `cli-doctor-engine.png`, `cli-draft-preview.png` | terminal sessions |
| `cli-summary-prose.png`, `cli-summary-evidence.png` | the same unreviewed draft with prose summaries and with `VERLATO_SUMMARY_STYLE=evidence` (a second copy of the demo, `compare/taskboard`) |
| `cli-changelog-sections.png` | custom sections from `scripts/screenshots/changelog-sections.json`, `verlato fragment new` and the resulting draft (a third copy, `changelog/taskboard`) |
| `cli-draft-stats.png` | `draft json --stats` for that draft |
| `showcase/vscode-before-0.2.0-beta.1.png` | not generated: the Control view before the redesign, kept from commit `cfd86a7` for [What's new](../whats-new.md) |
