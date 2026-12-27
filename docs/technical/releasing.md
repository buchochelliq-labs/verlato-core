# Releasing Verlato

Verlato releases with **rab**, the buchochelliq-labs Release Asset Bundle
([buchochelliq-labs/release-asset-bundle](https://github.com/buchochelliq-labs/release-asset-bundle)).
`rab.yml` declares what is released; the *start release* workflow (`.github/workflows/start-release.yml`),
or `python3 .github/rab/scripts/release.py tag` from a machine, starts a release; the
`release` workflow (`.github/workflows/release.yml`) checks it, reruns CI on the tagged commit, builds every
artifact, publishes what is not yet published, and installs each package as a stranger would.

## What a release publishes

One version for everything: `[workspace.package] version` in `Cargo.toml`. The crates inherit it, and
`pyproject.toml` declares `dynamic = ["version"]` with `[tool.maturin] manifest-path`, so maturin (and rab)
read it from Cargo.

| Package (`rab.yml`) | Registry | Record tag | What |
|---|---|---|---|
| `verlato-native` | GitHub Releases | `v<version>` | per-platform native bundles and `SHA256SUMS` |
| `verlato-core` | PyPI | `verlato-core-v<pep440 version>` | abi3 wheels (CPython 3.12+) and the sdist |
| `buchochelliq-labs.verlato-vscode` | VS Code Marketplace and Open VSX | `buchochelliq-labs.verlato-vscode-v<x.y.z>` | the extension's `.vsix` |

The release itself is tagged `release-<version>` (rab's default), named after the `verlato-native` package.
`rab.yml` also declares the documentation site (`sites:`), which is deployed by the docs workflow, not by
a release (see [Documentation site](#documentation-site)).

### Native bundles (GitHub release assets)

One archive per target, built by `scripts/package_native_bundle.sh` (a rab `command` artifact per runner)
and checked by `scripts/test_native_bundle.sh`:

```text
verlato-v<version>-<target>.tar.gz            (.zip for Windows)
└── verlato-v<version>-<target>/
    ├── verlato                               (verlato.exe on Windows; mode 0755)
    ├── wasm/                                 the IntentumDiff parser bundle
    │   ├── parser_manifest.json
    │   └── *_parser.wasm
    ├── LICENSE
    ├── NOTICE
    └── README.md
SHA256SUMS                                    sha256sum format, over every asset
```

Targets: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`,
`x86_64-apple-darwin` (cross-compiled on Apple Silicon; its test checks the layout but cannot run it) and
`x86_64-pc-windows-msvc`. The executable finds `wasm/` beside itself, so a bundle works unpacked anywhere.
Each asset also gets a `<file>.sha256` from rab.

To use a bundle: unpack it, then put its directory on `PATH` or point the VS Code extension's
`verlato.cliPath` setting at its `verlato` executable. The extension also picks up an unpacked bundle placed in
its own `bin/` directory (executable and `wasm/` side by side), and downloads the bundle for its runtime version
when it finds none (see below), so the bundle names and `SHA256SUMS` are part of its contract.

### VS Code extension (Marketplace and Open VSX)

`buchochelliq-labs.verlato-vscode` (`registry: vscode`, `open-vsx: true`): one universal
`verlato-vscode-<version>.vsix`, built by a rab `command` artifact, `scripts/package_extension.sh`. It runs
`npm ci` and `npm test`, then `vsce package --pre-release`. The `publish-vscode` job uploads the file to the
Visual Studio Marketplace and to Open VSX, and waits until both list it. Its tag is
`buchochelliq-labs.verlato-vscode-v<version>`.

The extension carries no native code. On first use it downloads `verlato-v<runtime>-<target>` for the user's
platform from the `v<runtime>` GitHub release of the same run, verifies it against `SHA256SUMS`, and unpacks it
into its global storage. `<runtime>` is `verlatoRuntime` in `vscode-extension/package.json`, which must equal
Cargo's workspace version; an extension unit test checks this. `publish-vscode` waits for `publish-github`, so
the extension never goes live before the release it downloads from.

### Pre-releases

0.2.0-beta.3 is a pre-release on every channel:

| Channel | Version | Marked as a pre-release by |
|---|---|---|
| GitHub Releases (native bundles) | `0.2.0-beta.3`, tag `v0.2.0-beta.3` | the `-` in the version: rab creates the release with `--prerelease` |
| PyPI (`verlato-core`) | `0.2.0b3` (maturin's PEP 440 form of the Cargo version) | the version itself: pip installs it only with `--pre` or an exact pin |
| Marketplace and Open VSX | `0.2.2` | `vsce package --pre-release`, which sets `Microsoft.VisualStudio.Code.PreRelease` in the vsix manifest; both stores read it from the uploaded file |

The stores accept only plain `x.y.z` versions, which is why the extension's own version (`0.2.2`) differs from
its runtime's (`verlatoRuntime: 0.2.0-beta.3`). They never reuse a version either, so the next extension
release, pre-release or stable, needs a higher `x.y.z` (for example `0.2.2` or `0.3.0`).

**Making a stable release:**
- set a version without a suffix in `Cargo.toml` (`0.3.0`), `release.py sync`;
- set `verlatoRuntime` and the extension's `version` to match it;
- drop `--pre-release` from `scripts/package_extension.sh`.

The release tag is named from the native package (`release: name_from: verlato-native`): `release-0.2.0-beta.3`.

### Python package (PyPI)

rab's `maturin` artifact builds one abi3 wheel per target (the same five) with `PyO3/maturin-action`, plus
the sdist. Its `prepare` step runs `scripts/fetch_intentumdiff_parsers.sh python/verlato/wasm` before
maturin, so the wheels (and the sdist) carry the parser bundle at `verlato/wasm`. Each wheel's `test`
(`scripts/test_wheel.sh`) installs it into a fresh virtualenv and runs `verlato --help`, `verlato --version`,
`verlato doctor engine` (which must find the packaged bundle) and the Python API. The `x86_64-apple-darwin`
wheel is not tested (cross-compiled).

Size: the parser bundle is about 63 MB uncompressed. A locally built `x86_64` Linux wheel is 25.6 MB and the
sdist 11.9 MB, both well under PyPI's 100 MB per-file limit (a native bundle is about 22 MB).

An sdist builds the extension from source: it needs a Rust toolchain and network access to fetch the
pinned `intentumdiff-core` git dependency from github.com (a public repository).

### The parser bundle's pin

`scripts/fetch_intentumdiff_parsers.sh` is the single pinned source of the parser bundle: a URL and SHA-256
of the `intentumdiff-python` wheel the components are extracted from. It also checks that every component
`parser_manifest.json` names is present, and each component's SHA-256 when the manifest records one. The
parsers must match the engine: **when the `intentumdiff-core` revision in `Cargo.toml` changes, update the
pin in the same commit.**

## One-time setup

1. **Default branch.** rab releases only from the branch in `rab.yml` (`release: branch: main`); every tag
   must point at a commit on it. Merge the release work into `main` first.
2. **PyPI trusted publisher.** Create a `pypi` environment in the repository settings (Settings →
   Environments; optionally limit it to `main` and `release-*` tags, and add required reviewers). On PyPI, the
   `verlato-core` project does not exist yet, so add a *pending* trusted publisher from your account's publishing
   page (<https://pypi.org/manage/account/publishing/>): owner `buchochelliq-labs`, repository `verlato-core`,
   workflow `release.yml`, environment `pypi`. The first upload creates the project. No token is stored.
3. **GitHub Releases** need nothing: the `publish-github` job uses the workflow's token with
   `contents: write`.
4. **VS Code Marketplace and Open VSX.** The extension's publisher is `buchochelliq-labs` on both.
    - Marketplace: the publisher `buchochelliq-labs` must exist
      (<https://marketplace.visualstudio.com/manage>). Create an Azure DevOps personal access token with
      the **Marketplace → Manage** scope for all accessible organisations.
    - Open VSX: sign in at <https://open-vsx.org> with GitHub, sign the publisher agreement, create an access
      token, and create the namespace once if it doesn't exist:
      `npx ovsx create-namespace buchochelliq-labs -p <token>`.
    - In the repository settings, create the environment **`marketplace`** with the secrets `VSCE_PAT` (the
      Azure DevOps token) and `OVSX_PAT` (the Open VSX token).
5. **GitHub Actions** must be able to run jobs (the organisation's Actions billing), including the
   `ubuntu-24.04-arm`, `macos-latest` and `windows-latest` runners the builds use.
6. **Starting releases from GitHub** (the *start release* workflow) needs a GitHub App that can push tags,
   because a tag pushed with a workflow's own `GITHUB_TOKEN` starts no other workflow:
    - Create a GitHub App in the organisation (no webhook) with the repository permissions **Contents:
      read and write** and **Actions: read**, and install it on `verlato-core` only.
    - Create the environment **`release`** with the secrets `TAG_APP_CLIENT_ID` (the App's client ID) and
      `TAG_APP_PRIVATE_KEY` (a private key generated for it). Limit its deployments to `main`, and add
      yourself as a required reviewer if each start should be approved.
    - If a ruleset protects `release-*` or the record tags, add the App to its bypass list.

## Cutting a release

1. Bump `[workspace.package] version` in `Cargo.toml`, run `cargo update -w` (so `Cargo.lock` agrees; the
   builds use `--locked`), then copy the version into `rab.yml`:
   ```sh
   python3 .github/rab/scripts/release.py sync
   python3 .github/rab/scripts/release.py check
   ```
   Add the version's section to `CHANGELOG.md`. Merge the PR into `main`.
2. Start the release from GitHub: **Actions → start release → Run workflow**, on `main`.
    - Leave **Only report what would be tagged** ticked first. The run's log shows what `release.py tag
      --dry-run` would tag: each package skipped as already published, or tagged.
    - Run it again with the box cleared. It runs `release.py tag` on the latest `main` with the App's token:
      it pushes the record tags and `release-<version>`, which starts the `release` workflow, and follows that
      run until every package is published (up to four hours). Approve the `pypi` and `marketplace`
      deployments in the release run when it asks.
    - Each run is a fresh checkout of `main`, so merge the release PR first. Starting it on another
      branch fails.

   From a machine instead, with the GitHub CLI signed in (`gh auth login`):
   ```sh
   git switch main && git pull
   python3 .github/rab/scripts/release.py status
   python3 .github/rab/scripts/release.py tag --dry-run
   python3 .github/rab/scripts/release.py tag
   ```
   Both ways run the same `tag` command, so they can be mixed: a release started from GitHub can be finished
   or retried from a machine, and the other way round.

A published version is permanent: to fix a failed release, fix the cause and start the release again (the
workflow, or `release.py tag`; rab publishes only what is missing). See rab's
[recovery guide](https://github.com/buchochelliq-labs/release-asset-bundle/blob/main/docs/recovery.md).

## Documentation site

The docs site is `rab.yml`'s `docs` site: `root: site`, built with `zensical build --strict`, deployed to
GitHub Pages. The docs workflow (`.github/workflows/docs.yml`) builds it with `release.py site build` on
every pull request and push to `main`, and on `main` deploys it with rab's `deploy-site` action. That action
waits until the run lists the Pages artifact, retries a deploy that fails on GitHub's timing, and then
fetches the site's `verify` files (`index.html`, `guide/index.html`, `reference/cli/index.html`) back and
compares them with the build, for up to 15 minutes. Pages' source must be *GitHub Actions*
(*Settings → Pages*). Locally, `python3 .github/rab/scripts/release.py site plan --site docs` shows the
plan and `site build --site docs` builds into `site/`.

## Keeping rab current

`.github/rab/` and `.github/workflows/rab-build.yml` are an installed, pinned copy (rab v2.4.5, the latest
tagged release; `.github/rab/manifest.json` records the version and commit); do not edit them (CI runs
`release.py vendored`, which fails on any change). To update rab, clone its repository at the release tag
and run `python3 ../release-asset-bundle/scripts/release.py install` from the repository root, then open
a PR. `release.py status` (online) also says when the installed copy is behind rab's latest release.
`install` keeps rab's copy out of Dependabot (`.github/dependabot.yml`'s `exclude-paths`); Dependabot
covers this repository's own GitHub Actions, Python, Cargo (except the pinned IntentumDiff engine) and the
extension's npm dependencies.
`.github/workflows/release.yml` is Verlato's own file: it keeps the `publish-github`, `publish-pypi` and
`publish-vscode` jobs (the last with the environment `marketplace`, after `publish-github`); the
template's crates.io, npm, Homebrew and Chocolatey jobs were removed because Verlato publishes none of
those.
