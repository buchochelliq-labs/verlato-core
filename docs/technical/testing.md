# Testing

Run everything before opening a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
ruff check .
mypy
pytest                                        # needs the package installed (maturin)
(cd vscode-extension && npm test)
python3 .github/rab/scripts/release.py check
python3 scripts/gen_cli_reference.py --check
zensical build --strict                       # the documentation
```

CI (`.github/workflows/ci.yml`) runs the same checks on every pull request, and the release
workflow reruns them on the tagged commit.

## What the suites cover

| Suite | Where | What |
|---|---|---|
| Rust unit tests | `crates/verlato/src/**` (`#[cfg(test)]`) | classification, grouping, rendering, state migrations, the service and MCP protocols |
| Model calls | in the [`model-kit`](https://github.com/buchochelliq-labs/model-kit) repository, not here | providers, privacy modes and audits (with fake servers), `pyjson`, and the crate used by a product that is not Verlato |
| Extension points | `crates/verlato/tests/extensions.rs` | an out-of-crate extension registering one of every point |
| Handoff notes | `crates/verlato/tests/handoff.rs` | the executable against a throwaway repository and a fake GitHub API on localhost (a clean PR, unresolved threads, a failing check, no token); the fake records every request, so the tests show the command only reads |
| Python package | `tests/test_python_package.py` | the bindings: `run`, `call`, `ServiceError`, the packaged parser bundle, version agreement with Cargo |
| Parity | `tests/test_rust_parity.py` + `tests/golden/parity/` | the native runtime against recorded answers of the retired Python implementation |
| Extension | `vscode-extension/test/*.test.js` | webview markup, CLI resolution, model environment, semantic evidence rendering, cancellation |

## The golden parity suite

Verlato was first written in Python. Before the Python implementation was retired, its
answers to every scenario in `tests/test_rust_parity.py` (command output, files written,
requests sent to fake model servers, MCP sessions) were recorded in `tests/golden/parity/`.
The suite now replays each scenario against the native runtime and requires the same answers,
byte for byte, apart from documented differences (engine version strings, and the repository
README that the MCP guidance resources serve). See `tests/golden/README.md` for the format.

New behaviour cannot be recorded there any more: test it with expected values in Rust unit
tests or `tests/test_python_package.py`.

## Determinism

Tests make no network calls: model providers are tested against local fake servers and the
`mock` provider; git fixtures use fixed authors and dates, so commit IDs are stable. The
IntentumDiff parser bundle is needed for engine tests (`scripts/fetch_intentumdiff_parsers.sh`).

## CI

`.github/workflows/ci.yml` has four jobs: `rust` (fmt, clippy, tests), `python` (the package,
ruff, mypy, pytest with the golden parity suite, the CLI reference check, rab's checks), `wheel`
(the wheel built the way the release builds it, installed and used on Linux, macOS and Windows)
and `extension` (the VS Code extension's tests).

A pull request runs only the jobs its change needs, as planned by
[iq-ci](https://github.com/buchochelliq-labs/iq-ci) from `iq-ci.yml`:

| A change to | Runs |
|---|---|
| a crate (`crates/**`), or a file compiled into one (`README.md`, `AGENT.md`, `verlato.sample.json`, `docs/technical/architecture.md` and the agent guidance the MCP server serves; `.github/iq-ci-rules.toml`) | `rust`, `python`, `wheel` |
| the Python package, tests or scripts, `rab.yml`, rab's installed copy | `python` (and `wheel` for the packaging files) |
| `vscode-extension/**` | `extension` |
| other documentation (`docs/**`, Markdown), issue templates, Dependabot | none (the docs workflow still builds the site) |
| a workflow, `iq-ci.yml`, the rules file, the workspace `Cargo.toml`, `.cargo/**` | everything |
| a file `iq-ci.yml` does not account for | everything |

Pushes to `main`, release runs (`workflow_call` from `release.yml`), manual runs and schedules
always run everything, as does a pull request with the `ci-full` label.

**`ci-ok` is the one required check.** It runs after every job, skipped or not, and passes only
when every job the plan needed succeeded (a skipped job the plan did not need is fine; a missing
or failed one is not). Branch protection should require `ci-ok` and nothing else, so a
pull request that skips `wheel` can still merge.

verlato-core is public and iq-ci is private, so the `trim` job checks iq-ci out with a token from
the organization's iq-ci GitHub App (repository or organization secrets `TRIM_CI_APP_CLIENT_ID`
and `TRIM_CI_APP_PRIVATE_KEY`). Without them (pull requests from forks, Dependabot unless the
secrets are also Dependabot secrets, an outage), the trim falls back to a full run: slower,
never wrong.

To see what a branch would run, with the iq-ci CLI
(`cargo install --git https://github.com/buchochelliq-labs/iq-ci`, organization members):

```sh
iq-ci check-config
iq-ci plan --base origin/main
echo vscode-extension/src/extension.ts | iq-ci plan --changed-files -
```

When adding a CI job: give it an entry in `iq-ci.yml` named after its job id, gate it with
`needs: trim` and `if: fromJSON(needs.trim.outputs.jobs)['<job>']`, and add it to `ci-ok`'s
`needs`. When a crate starts reading a file outside itself, add the file to
`.github/iq-ci-rules.toml`.
