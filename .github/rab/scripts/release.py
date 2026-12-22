"""rab (Release Asset Bundle, formerly release-kit), the buchochelliq-labs release
driver: rab.yml, checked, built, tagged and gated.

rab.yml lists every package a repository publishes, on which registry,
from which manifest, at which version, in publication order, and the
artifacts each one is built into. A release is cut from one commit of the
default branch and named by one package's version (the last, unless
`release: name_from` says otherwise). Generalised from rs-rich-cli's
release_cohort.py; the rules are the same:

  - A published version is permanent: nothing already on its registry is
    tagged, selected or uploaded again.
  - Every tag is annotated and records its release and commit, and points at a
    commit on the default branch.
  - A release is one commit: a package already tagged on another commit that
    ships other files under the same version is refused (a "split" release).
  - A failed release is finished by running `tag` again: a run that provably
    published nothing has its tags moved or pushed again; a run that published
    part of the release is pushed again and publishes only what is still due.
    Each channel has a retry policy (RETRY): a registry's version is published
    once; a Homebrew formula or Chocolatey package made from a published GitHub
    release is published again until it is done, read live from the tap or
    the community repository.

Commands (person):
    check       rab.yml matches every manifest, names no package twice,
                lists each package after the listed packages it depends on,
                and declares artifacts each registry can publish; and no
                crates.io package has what `cargo publish` would refuse;
                warns when Dependabot would scan the installed copy.
                --offline, --publish-dry-run.
    sync        rewrite rab.yml's versions from the manifests.
    pin --run ID
                point each named ci-artifact at its artifact from successful
                CI run ID, checked as the release run will check it, and
                rewrite its `artifact:` and `sha256:` in rab.yml.
                --package, --dry-run.
    status      whether the installed copy is behind rab's latest release (and
                which of its files differ; --offline skips it), then each
                package: version, tag, and whether it is published.
    tag         tag the release and wait for it: an annotated record tag per
                package due (which starts nothing), then the release tag,
                which starts the one release run. --commit, --release, --dry-run.

Commands (the gate action, in CI):
    gate TAG    the tag is annotated, on the default branch, records its
                commit, does not split its release, and something is due.
                Writes sha, release, selection and per-registry flags to
                GITHUB_OUTPUT.
    preflight --registry R --selection JSON
                refuse, before uploading, any selected package of R already on R
                (and, for crates.io, any crate `check` finds not ready).
    verify --registry R --selection JSON
                wait until every selected package of R is on R.
    pypi-upload --dir DIR
                upload DIR's wheels and sdists to PyPI by Trusted Publishing,
                with PEP 740 attestations (--attestations false: without).
    plan --selection JSON
                the build matrix: one job per artifact (and target) of the
                selected packages. Writes `jobs` and `count` to GITHUB_OUTPUT.
    prepare --job JSON
                run the job's artifact's `prepare` command, before building.
    build --job JSON
                build one planned job into dist/, with a .sha256 per file for
                GitHub Releases.
    github-release --name NAME --stage DIR --notes-out FILE
                shape a github package's release as rab.yml says:
                write its `checksums` file into DIR, its `notes` into FILE,
                and print what the publish action should do (JSON).

    render --name NAME --channel homebrew|chocolatey --sums FILE --out DIR
                render a github package's Homebrew formula or Chocolatey
                package from its templates and its release's checksums.
    chocolatey-refused --name NAME --log FILE
                after a failed `choco push`: succeed when the community
                repository refused it only because it already has the version
                (and has not rejected it), else fail.
    homebrew-tap --tap DIR --formula FILE --repo OWNER/TAP --version V --release-url URL
                put the formula on a branch of the tap and open a pull request.
    record --tag TAG --sha SHA --selection JSON --verify-only B --needs JSON
                the run's release record (release-record.json): the release,
                its commit, the run, and each package's outcome, files and
                registry URL. The workflow's last job writes it, always.

Commands (sites: static sites deployed to hosts, from rab.yml's `sites:`):
    site plan [--site S] [--target T]
                what each target gets, as JSON: the host's rendered files
                (Cloudflare's _headers) and config (the wrangler config).
    site build --site S
                run the site's `build`; print its directory.
    site render --site S --target T --dir DIR
                write the host's files into DIR, and a wrangler config to a
                temporary directory (Cloudflare).
    site deploy --site S --target T [--dir DIR] [--url URL] [--no-verify]
                build (unless --dir), render, deploy and verify. Cloudflare
                runs `wrangler deploy` with CLOUDFLARE_API_TOKEN and
                CLOUDFLARE_ACCOUNT_ID from the environment; GitHub Pages
                deploys from the deploy-site action.
    site verify --site S --target T [--dir DIR] [--url URL]
                fetch each `verify` file back and compare its SHA-256.

Commands (installing):
    install     from a rab checkout, copy the kit into the repository you
                are in: .github/rab/ (this script and the actions) and
                .github/workflows/rab-build.yml, with a manifest of checksums;
                and a starter release.yml if it has none; and keeps
                Dependabot off the copy (exclude-paths in .github/dependabot.yml,
                or a minimal one). A repository with the release-kit 1.x
                layout is migrated to the new names.
    vendored    the installed copy is unmodified (run it in CI): it changes
                only by installing again.

Commands (estate: packages of several repositories, from release.json):
    estate check | repositories
                validate the manifest; list its repositories (for an App token).
    estate pin NAME --run ID
                pin NAME to a passed release-branch CI run: its exact
                artifacts, checked against GitHub's digest and the run's own
                evidence. --dry-run.
    estate plan what a release would do, read-only.
    estate release --orchestrator-run URL
                per pinned package, in order: tag it (annotated, ending
                Release-Orchestrator: URL), dispatch its publish.yml with
                every pin as an input, wait, and check its registry.
                --package, --dry-run.
    estate step print the release-mode step a package's publish.yml embeds;
                --workflow FILE writes it into that workflow.
                Every estate command but step takes --manifest (default
                release.json at the repository root).

Commands (signed indexes: rab.yml's `indexes:`, see docs/indexes.md):
    index check the key chain (keys/keys-N.json and their rotation signatures)
                and the committed index verify; expiry is reported.
    index sign  build the index, set the next serial, `generated` and
                `expires`, sign it with the key in RAB_MINISIGN_KEY (and
                RAB_MINISIGN_PASSWORD), and verify it with the newest
                generation's main key.
    index verify [--live]
                verify the committed index, or the one served at its `url:`.
    index status
                serial, signer, time to expiry and whether it is due.
    index due [--force]
                whether it needs signing now; writes `due` to GITHUB_OUTPUT.
    index rotate --main-pub PUB [--backup-pub PUB] [--revoke-main]
                write the next keys-N.json and print how to sign it offline.
    index alert open, update or close one issue when the live index is within
                `warn_before` of expiring or does not verify.
    index cancel-stale
                cancel this workflow's older runs still waiting for approval.
    index deploy
                deploy the sites the index names in `deploy:`.
                Every index command but cancel-stale takes --name (needed when
                rab.yml declares more than one index).

Registries: github (GitHub Releases), crates.io, pypi, npm, vscode (Visual
Studio Marketplace, and Open VSX with `open-vsx: true`). Artifact kinds:
rust-binary, python, maturin, vsix, ci-artifact and command. Requires Python 3.11+, git and PyYAML (for rab.yml); `tag`
follows runs with the GitHub CLI (`gh`) when it is installed.

Names from release-kit 1.x still work until rab 3.0.0, each with a warning:
the config release-kit.yml (when there is no rab.yml), an installed copy at
.github/release-kit/, and RELEASE_KIT_OFFLINE.
"""

import sys

if sys.version_info < (3, 11):
    sys.exit(f"release.py needs Python 3.11 or newer (for tomllib); this is {sys.version.split()[0]}")

import argparse
import base64
from dataclasses import dataclass, field
import fnmatch
import hashlib
import io
import json
import os
import posixpath
from pathlib import Path, PurePosixPath
import re
import shlex
import shutil
import subprocess
import tarfile
import tempfile
import time
import tomllib
import zipfile
from urllib.error import HTTPError, URLError
from urllib.parse import quote
from urllib.request import HTTPRedirectHandler, Request, build_opener, urlopen

VERSION = "2.4.5"
CONFIG = "rab.yml"
# release-kit 1.x's name for it: still read, with a warning, until rab 3.0.0.
OLD_CONFIG = "release-kit.yml"
REGISTRIES = ("github", "crates.io", "pypi", "npm", "vscode")
NUMBER = r"(?:0|[1-9][0-9]*)"
PRERELEASE = rf"(?:{NUMBER}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
SEMVER = rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-{PRERELEASE}(?:\.{PRERELEASE})*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
# PyPI versions follow PEP 440 (1.2.0rc1, 1.2.0.post1), not SemVer.
PEP440 = r"[0-9]+(?:\.[0-9]+)*(?:(?:a|b|rc)[0-9]+)?(?:\.post[0-9]+)?(?:\.dev[0-9]+)?"
USER_AGENT = f"buchochelliq-labs-rab/{VERSION} (https://github.com/buchochelliq-labs/release-asset-bundle)"


def root():
    return Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip())


def git(*args, capture=True, check=True):
    result = subprocess.run(["git", *args], cwd=root(), text=True, encoding="utf-8",
                            capture_output=capture, check=check)
    return result.stdout.strip() if capture else ""


def files_on_disk(base=None):
    base = base or root()
    return lambda path: (base / path).read_text(encoding="utf-8")


def files_at(commit):
    return lambda path: git("show", f"{commit}:{path}")


# ---------------------------------------------------------------------------
# rab.yml (release-kit.yml in release-kit 1.x)

_warned = set()


def warn_once(message):
    """Print a warning once per run, as a GitHub annotation in Actions."""
    if message not in _warned:
        _warned.add(message)
        prefix = "::warning::" if os.environ.get("GITHUB_ACTIONS") == "true" else "warning: "
        print(prefix + message, file=sys.stderr, flush=True)


def old_config_warning():
    return (f"{OLD_CONFIG} is release-kit 1.x's name for {CONFIG}; rename it (git mv {OLD_CONFIG} {CONFIG}, "
            f"or install rab again, which migrates it). The old name is read until rab 3.0.0.")


def read_config(read):
    """(name, text) of the release configuration through `read`: rab.yml,
    else release-kit.yml with a warning. Both present is refused: which one
    is meant is a guess. Neither: whatever reading rab.yml raised."""
    found, missing = {}, None
    for name in (CONFIG, OLD_CONFIG):
        try:
            found[name] = read(name)
        except (OSError, KeyError, subprocess.CalledProcessError) as error:
            missing = missing or error
    if len(found) == 2:
        raise ValueError(f"both {CONFIG} and {OLD_CONFIG} exist: keep {CONFIG} (rab 2.x's name) and delete "
                         f"{OLD_CONFIG}")
    if OLD_CONFIG in found:
        warn_once(old_config_warning())
        return OLD_CONFIG, found[OLD_CONFIG]
    if CONFIG in found:
        return CONFIG, found[CONFIG]
    raise missing


def config_path(base=None):
    """The configuration file on disk: rab.yml, else release-kit.yml (with a
    warning, and refused when both exist); rab.yml when there is neither."""
    base = Path(base) if base else root()
    new, old = base / CONFIG, base / OLD_CONFIG
    if new.is_file() and old.is_file():
        raise ValueError(f"both {CONFIG} and {OLD_CONFIG} exist: keep {CONFIG} (rab 2.x's name) and delete "
                         f"{OLD_CONFIG}")
    if old.is_file() and not new.is_file():
        warn_once(old_config_warning())
        return old
    return new


@dataclass(frozen=True)
class Package:
    name: str
    registry: str
    manifest: str
    version: str
    tag_format: str = "{name}-v{version}"
    paths: tuple = ()
    artifacts: tuple = field(default=(), compare=False, hash=False)
    # `github` packages only: how the GitHub release is made (GITHUB_OPTIONS).
    github: tuple = field(default=(), compare=False, hash=False)
    # `vscode` packages only: `open-vsx: true` publishes to Open VSX too, and
    # the version counts as published only once both registries have it.
    open_vsx: object = field(default=False, compare=False, hash=False)

    @property
    def slug(self):
        """The name as a file and artifact name: @org/pkg -> org-pkg."""
        return re.sub(r"[^A-Za-z0-9._-]+", "-", self.name).strip("-")

    @property
    def tag(self):
        return self.tag_format.format(name=self.name, version=self.version)

    @property
    def shipped(self):
        """The files whose change means a different package: `paths`, else
        the manifest's directory."""
        if self.paths:
            return self.paths
        parent = str(PurePosixPath(self.manifest).parent)
        return ("**",) if parent == "." else (f"{parent}/**",)

    def __str__(self):
        return f"{self.name} {self.version} ({self.registry})"


@dataclass(frozen=True)
class Release:
    packages: tuple
    name_from: str
    tag_format: str
    branch: str

    @property
    def name(self):
        return next(p.version for p in self.packages if p.name == self.name_from)

    @property
    def tag(self):
        return self.tag_format.format(release=self.name)


def parse_config(text):
    try:
        import yaml
    except ImportError:
        raise RuntimeError(f"release.py reads {CONFIG} with PyYAML: pip install pyyaml") from None
    data = yaml.safe_load(text) or {}
    if not isinstance(data, dict):
        raise ValueError(f"{CONFIG} must be a mapping with `packages:` (and/or `sites:`)")
    return data


def load(read):
    data = parse_config(read_config(read)[1])
    entries = data.get("packages") or []
    if not entries:
        if data.get("sites"):
            raise ValueError(f"{CONFIG} lists no packages, only sites: there is nothing to release "
                             "(deploy the sites with `release.py site deploy`)")
        raise ValueError(f"{CONFIG} lists no packages")
    packages = []
    for entry in entries:
        missing = {"name", "registry", "manifest", "version"} - entry.keys()
        if missing:
            raise ValueError(f"{CONFIG}: a package lacks {', '.join(sorted(missing))}")
        if not isinstance(entry["version"], str):
            # YAML reads 0.10 as the number 0.1: versions must be quoted.
            raise ValueError(f"{entry['name']}: quote the version (version: \"{entry['version']}\"); "
                             "YAML reads an unquoted one as a number")
        artifacts = entry.get("artifacts") or []
        if not isinstance(artifacts, list) or not all(isinstance(a, dict) for a in artifacts):
            raise ValueError(f"{entry['name']}: artifacts must be a list of mappings")
        options = {key: entry[key] for key in GITHUB_OPTIONS if key in entry}
        packages.append(Package(entry["name"], entry["registry"], entry["manifest"], entry["version"],
                                entry.get("tag", "{name}-v{version}"), tuple(entry.get("paths") or ()),
                                tuple(artifacts), tuple(sorted(options.items())),
                                entry.get("open-vsx", False)))
    settings = data.get("release") or {}
    name_from = settings.get("name_from", packages[-1].name)
    if name_from not in {p.name for p in packages}:
        raise ValueError(f"{CONFIG}: release.name_from = {name_from!r} is not a listed package")
    return Release(tuple(packages), name_from, settings.get("tag", "release-{release}"),
                   settings.get("branch", "main"))


# The keys a `github` package takes to shape its release: `notes`, a command
# whose output is the release's notes (else GitHub generates them);
# `checksums`, the name of one file listing every asset's SHA-256; `attest`,
# whether to attest the assets' build provenance. And the channels made from
# the release once it is out: `homebrew` (a formula, and a pull request on a
# tap) and `chocolatey` (a package pushed to the community repository).
GITHUB_OPTIONS = ("notes", "checksums", "attest", "homebrew", "chocolatey")
CHANNEL_KEYS = {
    "homebrew": ({"tap", "formula"}, {"name"}),
    "chocolatey": ({"package"}, {"test"}),
}


def github_option_errors(package):
    """What is wrong with a package's GitHub release options, as messages."""
    options = dict(package.github)
    if options and package.registry != "github":
        return [f"{package.name}: {', '.join(sorted(options))} only apply to a github package"]
    errors = []
    if "notes" in options and not (isinstance(options["notes"], str) and options["notes"].strip()):
        errors.append(f"{package.name}: notes is a command that prints the release notes")
    if "checksums" in options:
        name = options["checksums"]
        if not (isinstance(name, str) and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", name)):
            errors.append(f"{package.name}: checksums is a file name, e.g. SHA256SUMS")
    if "attest" in options and not isinstance(options["attest"], bool):
        errors.append(f"{package.name}: attest is true or false")
    for channel, (required, optional) in CHANNEL_KEYS.items():
        if channel not in options:
            continue
        settings = options[channel]
        if not isinstance(settings, dict):
            errors.append(f"{package.name}: {channel} is a mapping ({', '.join(sorted(required))})")
            continue
        if missing := required - settings.keys():
            errors.append(f"{package.name}: {channel} needs {', '.join(sorted(missing))}")
        if unknown := settings.keys() - required - optional:
            errors.append(f"{package.name}: {channel} does not take {', '.join(sorted(unknown))}")
        if not all(isinstance(v, str) and v.strip() for v in settings.values()):
            errors.append(f"{package.name}: {channel}'s settings are text")
        tap = settings.get("tap") if channel == "homebrew" else None
        if isinstance(tap, str) and not re.fullmatch(r"[\w.-]+/[\w.-]+", tap):
            errors.append(f"{package.name}: homebrew tap is owner/repository, e.g. org/homebrew-tap")
    return errors


def open_vsx_errors(package):
    """What is wrong with a package's `open-vsx` option, as messages."""
    if package.open_vsx is False:
        return []
    if package.registry != "vscode":
        return [f"{package.name}: open-vsx only applies to a vscode package"]
    if not isinstance(package.open_vsx, bool):
        return [f"{package.name}: open-vsx is true or false"]
    return []


def version_key(version):
    """Numeric parts first, so 0.0.10 sorts after 0.0.9."""
    return tuple(int(part) for part in re.findall(r"\d+", version.split("+")[0])[:3])


# Manifests: how each registry's manifest names its package and version.

def _cargo_workspace(read, path, data):
    """The `[workspace]` table a crate inherits from, as cargo finds it: the
    root `package.workspace` names, else the nearest Cargo.toml at or above the
    crate's that has one. {} if there is none."""
    if "workspace" in data:
        return data["workspace"]
    crate = PurePosixPath(path).parent
    named = data.get("package", {}).get("workspace")
    if named:
        candidates = [PurePosixPath(posixpath.normpath(str(crate / named / "Cargo.toml")))]
    else:
        candidates = [parent / "Cargo.toml" for parent in crate.parents]
    for candidate in candidates:
        name = str(candidate).removeprefix("./")
        try:
            manifest = tomllib.loads(read(name))
        except (FileNotFoundError, subprocess.CalledProcessError):
            continue
        if "workspace" in manifest:
            return manifest["workspace"]
    return {}


def _cargo(read, path):
    data = tomllib.loads(read(path))
    package = data.get("package", {})
    version = package.get("version")
    workspace = None
    if isinstance(version, dict) and version.get("workspace"):
        workspace = _cargo_workspace(read, path, data)
        version = workspace["package"]["version"]
    deps = set()
    tables = [data.get("dependencies", {}), data.get("build-dependencies", {})]
    tables += [t.get("dependencies", {}) for t in data.get("target", {}).values()]
    for table in tables:
        for key, spec in table.items():
            deps.add(spec.get("package", key) if isinstance(spec, dict) else key)
    # Cargo keeps a dev-dependency that has a version in the published
    # manifest (it strips only path-only ones), so crates.io must have it first.
    dev = [data.get("dev-dependencies", {})]
    dev += [t.get("dev-dependencies", {}) for t in data.get("target", {}).values()]
    for table in dev:
        for key, spec in table.items():
            if isinstance(spec, dict) and spec.get("workspace"):
                if workspace is None:
                    workspace = _cargo_workspace(read, path, data)
                base = workspace.get("dependencies", {}).get(key, {})
                versioned = isinstance(base, str) or (isinstance(base, dict) and "version" in base)
                name = base.get("package", key) if isinstance(base, dict) else key
            else:
                versioned = isinstance(spec, str) or (isinstance(spec, dict) and "version" in spec)
                name = spec.get("package", key) if isinstance(spec, dict) else key
            if versioned:
                deps.add(name)
    return package.get("name"), version, deps


def maturin_manifest(read, path):
    """The Cargo.toml maturin builds a pyproject.toml from: `[tool.maturin]
    manifest-path` (relative to the pyproject's directory), else the
    Cargo.toml beside it. Returns (path from the repository root, whether
    pyproject.toml names it)."""
    data = tomllib.loads(read(path))
    parent = PurePosixPath(path).parent
    named = data.get("tool", {}).get("maturin", {}).get("manifest-path")
    if named:
        return str(PurePosixPath(posixpath.normpath(str(parent / named)))), True
    return str(parent / "Cargo.toml"), False


def pep440(version):
    """A Cargo version as maturin writes it into a wheel: 1.0.0-rc.1 -> 1.0.0rc1."""
    core, _, pre = version.partition("-")
    if not pre:
        return version
    match = re.fullmatch(r"(alpha|beta|rc|a|b|c)\.?(\d+)", pre)
    if not match:
        return version
    label = {"alpha": "a", "beta": "b", "c": "rc"}.get(match[1], match[1])
    return f"{core}{label}{match[2]}"


def _pyproject(read, path):
    data = tomllib.loads(read(path))
    project = data.get("project") or data.get("tool", {}).get("poetry", {})
    deps = {re.split(r"[\s<>=!~;\[(]", d, maxsplit=1)[0] for d in project.get("dependencies", [])
            if isinstance(d, str)}
    version = project.get("version")
    if version is None and "version" in project.get("dynamic", []) and "maturin" in data.get("tool", {}):
        # maturin takes a dynamic version from the crate it builds.
        cargo_version = _cargo(read, maturin_manifest(read, path)[0])[1]
        version = pep440(cargo_version) if cargo_version else None
    return project.get("name"), version, deps


def _package_json(read, path, vscode=False):
    data = json.loads(read(path))
    name = f"{data.get('publisher')}.{data.get('name')}" if vscode else data.get("name")
    deps = set(data.get("dependencies", {})) | set(data.get("peerDependencies", {}))
    return name, data.get("version"), deps


def manifest_info(read, package):
    """(name, version, dependency names) from the package's manifest."""
    file = PurePosixPath(package.manifest).name
    if file == "Cargo.toml":
        return _cargo(read, package.manifest)
    if file == "pyproject.toml":
        return _pyproject(read, package.manifest)
    if file == "package.json":
        return _package_json(read, package.manifest, vscode=package.registry == "vscode")
    raise ValueError(f"{package.name}: unsupported manifest {package.manifest} "
                     "(use Cargo.toml, pyproject.toml or package.json)")


def check(read):
    """Every way rab.yml can disagree with the repository, as messages."""
    data = config_data(read)
    extra = index_errors(data, read) if data else []
    try:
        data = parse_config(read_config(read)[1])
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError):
        data = {}
    site_problems = site_errors(data.get("sites")) if isinstance(data, dict) else []
    if isinstance(data, dict) and not data.get("packages") and (data.get("sites") is not None
                                                                 or data.get("indexes") is not None):
        return extra + site_problems  # a repository that only signs indexes or deploys sites
    try:
        release = load(read)
    except (ValueError, tomllib.TOMLDecodeError, KeyError) as error:
        return [str(error)]
    errors, seen, tags, deps = [], set(), {}, {}
    for package in release.packages:
        if package.registry not in REGISTRIES:
            errors.append(f"{package.name}: unknown registry {package.registry!r} (use {', '.join(REGISTRIES)})")
            continue
        if (package.registry, package.name) in seen:
            errors.append(f"{package}: listed twice")
        seen.add((package.registry, package.name))
        grammar = PEP440 if package.registry == "pypi" else SEMVER
        if not re.fullmatch(grammar, package.version):
            errors.append(f"{package.name}: {package.version!r} is not a version")
        if package.tag in tags:
            errors.append(f"{package.name} and {tags[package.tag]} have the same tag {package.tag}")
        tags[package.tag] = package.name
        if package.tag == release.tag:
            errors.append(f"{package.name}'s tag {package.tag} is the release tag; record tags must differ")
        try:
            name, version, deps[package.name] = manifest_info(read, package)
        except (subprocess.CalledProcessError, FileNotFoundError, KeyError, ValueError,
                tomllib.TOMLDecodeError, json.JSONDecodeError) as error:
            errors.append(f"{package.name}: cannot read {package.manifest} ({error})")
            continue
        if version != package.version:
            errors.append(f"{package.name}: {CONFIG} says {package.version}, {package.manifest} says {version} "
                          "(run release.py sync)")
        if package.registry != "github" and name != package.name:
            errors.append(f"{package.name}: {package.manifest} names the package {name!r}")
    for package in release.packages:
        errors.extend(artifact_errors(package))
        errors.extend(github_option_errors(package))
        errors.extend(open_vsx_errors(package))
    # Each package after the listed packages of its own registry it depends on.
    position = {(p.registry, p.name): i for i, p in enumerate(release.packages)}
    for package in release.packages:
        for dependency in sorted(deps.get(package.name, ())):
            index = position.get((package.registry, dependency))
            if index is not None and index > position[(package.registry, package.name)]:
                errors.append(f"{package.name} is listed before {dependency}, which it depends on")
    return errors + extra + site_problems


def sync(read=None, path=None):
    """Rewrite each version in rab.yml (or rab.yml) from its
    manifest, keeping the file's comments and layout. Returns the changes made."""
    path = path or config_path()
    read = read or files_on_disk(path.parent)
    text = path.read_text(encoding="utf-8")

    def reading(name):
        if name in (CONFIG, OLD_CONFIG):
            if name != path.name:
                raise FileNotFoundError(name)
            return text
        return read(name)

    release = load(reading)
    # One `version:` line per package, in order (artifacts carry none).
    lines = text.splitlines(keepends=True)
    found = [i for i, line in enumerate(lines) if re.match(r"^\s*(?:-\s+)?version:", line)]
    if len(found) != len(release.packages):
        raise ValueError(f"{CONFIG}: expected one `version:` line per package, found {len(found)}")
    changes = []
    for index, package in zip(found, release.packages):
        version = manifest_info(read, package)[1]
        if version != package.version:
            lines[index] = re.sub(r"(version:\s*)([\"']?)[^\"'\s#]+([\"']?)",
                                  lambda m: f'{m[1]}"{version}"', lines[index], count=1)
            changes.append(f"{package.name}: {package.version} -> {version}")
    path.write_text("".join(lines), encoding="utf-8")
    return changes


# ---------------------------------------------------------------------------
# Registries


def http_status(url, data=None, headers=None):
    request = Request(url, data=data, headers={"User-Agent": USER_AGENT, **(headers or {})})
    for attempt in range(4):
        try:
            with urlopen(request, timeout=30) as response:
                return response.status, response.read()
        except HTTPError as error:
            if error.code == 404:
                return 404, b""
            if error.code < 500 and error.code != 429:
                raise
        except URLError:
            pass
        time.sleep(2 ** attempt)
    raise RuntimeError(f"{url}: the registry did not answer; try again")


def repository():
    """owner/name, from GITHUB_REPOSITORY in CI, else the origin remote."""
    if slug := os.environ.get("GITHUB_REPOSITORY"):
        return slug
    url = git("remote", "get-url", "origin")
    match = re.search(r"github\.com[:/]([^/]+/[^/]+?)(?:\.git)?$", url)
    if not match:
        raise RuntimeError(f"cannot tell the GitHub repository from {url}")
    return match[1]


def published_on(package):
    """Whether `package`'s exact version is on its registry."""
    name, version = package.name, package.version
    if package.registry == "crates.io":
        return http_status(f"https://crates.io/api/v1/crates/{quote(name)}/{quote(version)}")[0] == 200
    if package.registry == "pypi":
        return http_status(f"https://pypi.org/pypi/{quote(name)}/{quote(version)}/json")[0] == 200
    if package.registry == "npm":
        return http_status(f"https://registry.npmjs.org/{quote(name, safe='@')}/{quote(version)}")[0] == 200
    if package.registry == "vscode":
        # With `open-vsx: true`, Open VSX is part of the publication.
        return on_marketplace(package) and (package.open_vsx is not True or on_open_vsx(package))
    if package.registry == "github":
        token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
        headers = {"Accept": "application/vnd.github+json", **({"Authorization": f"Bearer {token}"} if token else {})}
        status, body = http_status(f"https://api.github.com/repos/{repository()}/releases/tags/{quote(package.tag)}",
                                   headers=headers)
        # The release is created as a draft and published once every file is up
        # and checked: a draft (which this endpoint does not serve) is unfinished.
        release = json.loads(body) if status == 200 else {}
        return bool(release.get("assets")) and not release.get("draft")
    raise ValueError(f"unknown registry {package.registry!r}")


def on_marketplace(package):
    """Whether the Visual Studio Marketplace lists the extension's version."""
    query = {"filters": [{"criteria": [{"filterType": 7, "value": package.name}]}], "flags": 0x1}
    status, body = http_status(
        "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery",
        data=json.dumps(query).encode(),
        headers={"Content-Type": "application/json", "Accept": "application/json;api-version=7.2-preview.1"})
    results = json.loads(body or b"{}").get("results", [{}])[0].get("extensions", [])
    return any(v.get("version") == package.version for e in results for v in e.get("versions", []))


def on_open_vsx(package):
    """Whether Open VSX serves the extension's version (<publisher>.<name>)."""
    publisher, _, name = package.name.partition(".")
    url = f"https://open-vsx.org/api/{quote(publisher)}/{quote(name)}/{quote(package.version)}"
    return http_status(url)[0] == 200


# ---------------------------------------------------------------------------
# Artifacts: what each package is built into, declared in rab.yml

# Rust targets and the GitHub runner that builds each. Intel macOS is
# cross-compiled on Apple Silicon (GitHub retired the Intel runners).
RUNNERS = {
    "x86_64-unknown-linux-gnu": "ubuntu-latest",
    "aarch64-unknown-linux-gnu": "ubuntu-24.04-arm",
    # Static Linux binaries; each is built natively (the build action installs
    # musl-tools for a rust-binary, maturin-action builds wheels in its containers).
    "x86_64-unknown-linux-musl": "ubuntu-latest",
    "aarch64-unknown-linux-musl": "ubuntu-24.04-arm",
    "aarch64-apple-darwin": "macos-latest",
    "x86_64-apple-darwin": "macos-latest",
    "x86_64-pc-windows-msvc": "windows-latest",
    "aarch64-pc-windows-msvc": "windows-11-arm",
}
DEFAULT_TARGETS = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "aarch64-apple-darwin",
                   "x86_64-apple-darwin", "x86_64-pc-windows-msvc"]
# kind: (registries it can feed, required fields, optional fields)
KINDS = {
    "rust-binary": ({"github"}, {"bin"}, {"crate", "targets", "include", "test", "prepare"}),
    "python": ({"pypi", "github"}, set(), {"dir", "test", "prepare"}),
    "maturin": ({"pypi", "github"}, set(), {"targets", "sdist", "test", "prepare"}),
    "vsix": ({"vscode", "github"}, set(), {"dir", "test", "prepare"}),
    "command": ({"github", "pypi", "vscode"}, {"run", "outputs"}, {"os", "test", "prepare"}),
    # Promote the exact files a CI run already built and tested, instead of
    # building them again: the artifact id and its SHA-256 are pinned. `name`
    # (the Actions artifact's name, a glob) lets `pin` find it in a run.
    "ci-artifact": ({"github", "pypi", "vscode"}, {"artifact", "sha256", "files"}, {"test", "name"}),
}
# Registries that publish from source need no artifacts; the others do.
FROM_SOURCE = {"crates.io", "npm"}


def targets_of(artifact):
    """[(target, runner)], from strings or {target, runner} mappings."""
    out = []
    for entry in artifact.get("targets") or DEFAULT_TARGETS:
        if isinstance(entry, dict):
            target = entry.get("target")
            out.append((target, entry.get("runner") or RUNNERS.get(target)))
        else:
            out.append((entry, RUNNERS.get(entry)))
    return out


def test_of(artifact, target=""):
    """The artifact's `test` command for a build job, or None: a string runs
    after every job of the artifact; {run, targets} only after the listed
    targets' jobs (a cross-compiled wheel cannot be installed on its runner)."""
    test = artifact.get("test")
    if isinstance(test, str):
        return test
    if isinstance(test, dict) and (not test.get("targets") or target in test["targets"]):
        return test.get("run")
    return None


def artifact_errors(package):
    """What is wrong with a package's artifacts, as messages."""
    errors = []
    if package.registry in FROM_SOURCE:
        if package.artifacts:
            errors.append(f"{package.name}: {package.registry} publishes from source; remove its artifacts")
        return errors
    if not package.artifacts:
        errors.append(f"{package.name}: {package.registry} needs at least one artifact "
                      f"({', '.join(k for k, v in KINDS.items() if package.registry in v[0])})")
    for index, artifact in enumerate(package.artifacts):
        kind = artifact.get("kind")
        where = f"{package.name}: artifact {index + 1}"
        if kind not in KINDS:
            errors.append(f"{where}: unknown kind {kind!r} (use {', '.join(KINDS)})")
            continue
        registries, required, optional = KINDS[kind]
        if package.registry not in registries:
            errors.append(f"{where}: {kind} cannot be published to {package.registry}")
        if missing := required - artifact.keys():
            errors.append(f"{where}: {kind} needs {', '.join(sorted(missing))}")
        if unknown := artifact.keys() - required - optional - {"kind"}:
            errors.append(f"{where}: {kind} does not take {', '.join(sorted(unknown))}")
        test = artifact.get("test")
        if test is not None and not (isinstance(test, str) or (
                isinstance(test, dict) and isinstance(test.get("run"), str)
                and set(test) <= {"run", "targets"})):
            errors.append(f"{where}: test is a command, or {{run: ..., targets: [...]}}")
        elif isinstance(test, dict) and test.get("targets") and kind not in ("rust-binary", "maturin"):
            errors.append(f"{where}: {kind} is not built per target; give test as a command")
        if "prepare" in artifact and not (isinstance(artifact["prepare"], str) and artifact["prepare"].strip()):
            errors.append(f"{where}: prepare is a command")
        if kind == "ci-artifact":
            if not (isinstance(artifact.get("artifact"), int) and not isinstance(artifact.get("artifact"), bool)
                    and artifact["artifact"] > 0):
                errors.append(f"{where}: artifact is the CI artifact's numeric id")
            if not (isinstance(artifact.get("sha256"), str) and re.fullmatch(r"[0-9a-f]{64}", artifact["sha256"])):
                errors.append(f"{where}: sha256 is the artifact archive's SHA-256, 64 lowercase hex digits")
            if not (isinstance(artifact.get("files"), str) and artifact["files"].strip()):
                errors.append(f"{where}: files is a glob of the archive members to publish")
            if "name" in artifact and not (isinstance(artifact["name"], str) and artifact["name"].strip()):
                errors.append(f"{where}: name is a glob of the CI artifact's name, for `pin`")
        if kind in ("rust-binary", "maturin"):
            for target, runner in targets_of(artifact):
                if not runner:
                    errors.append(f"{where}: no runner known for target {target!r}; "
                                  "give it as {target: ..., runner: ...}")
    return errors


def job_id(*parts):
    return re.sub(r"[^A-Za-z0-9._-]+", "-", "-".join(str(p) for p in parts if p)).strip("-")


def plan(selection, read=None, output=None):
    """The build matrix for the selected packages: one job per artifact, or per
    artifact and target. Writes `jobs` (JSON) and `count` to GITHUB_OUTPUT."""
    release = load(read or files_on_disk())
    # A package selected only to finish the channels made from it builds nothing.
    wanted = {(s["registry"], s["name"]) for s in json.loads(selection) if due_on(s, s["registry"])}
    jobs = []
    for package in release.packages:
        if (package.registry, package.name) not in wanted:
            continue
        base = {"package": package.name, "slug": package.slug, "version": package.version,
                "registry": package.registry, "manifest": package.manifest, "tag": package.tag}
        for index, artifact in enumerate(package.artifacts):
            kind = artifact["kind"]
            base["prepare"] = artifact.get("prepare") or ""
            if kind == "rust-binary":
                crate = artifact.get("crate") or manifest_info(read or files_on_disk(), package)[0]
                for target, runner in targets_of(artifact):
                    jobs.append({**base, "id": job_id(package.slug, kind, target), "kind": kind, "os": runner,
                                 "target": target, "bin": artifact["bin"], "crate": crate,
                                 "include": list(artifact.get("include") or []),
                                 "test": test_of(artifact, target)})
            elif kind == "maturin":
                # maturin builds from the crate beside pyproject.toml, or the one its
                # [tool.maturin] manifest-path names: then maturin runs in the
                # pyproject's directory and finds it itself (`cargo` is empty).
                cargo, named = maturin_manifest(read or files_on_disk(), package.manifest)
                directory = str(PurePosixPath(package.manifest).parent)
                where = {"cargo": "", "dir": directory} if named else {"cargo": cargo, "dir": "."}
                for target, runner in targets_of(artifact):
                    jobs.append({**base, "id": job_id(package.slug, kind, target), "kind": kind, "os": runner,
                                 "target": target, **where, "test": test_of(artifact, target)})
                if artifact.get("sdist", True):
                    jobs.append({**base, "id": job_id(package.slug, "sdist"), "kind": "maturin-sdist",
                                 "os": "ubuntu-latest", "target": "", **where, "test": None})
            elif kind in ("python", "vsix"):
                directory = artifact.get("dir") or str(PurePosixPath(package.manifest).parent)
                jobs.append({**base, "id": job_id(package.slug, kind, index), "kind": kind,
                             "os": "ubuntu-latest", "target": "", "dir": directory, "test": test_of(artifact)})
            elif kind == "command":
                jobs.append({**base, "id": job_id(package.slug, kind, index), "kind": kind,
                             "os": artifact.get("os", "ubuntu-latest"), "target": "",
                             "run": artifact["run"], "outputs": artifact["outputs"], "test": test_of(artifact)})
            elif kind == "ci-artifact":
                jobs.append({**base, "id": job_id(package.slug, kind, index), "kind": kind,
                             "os": "ubuntu-latest", "target": "", "artifact": artifact["artifact"],
                             "sha256": artifact["sha256"], "files": artifact["files"],
                             "name": artifact.get("name") or "", "test": test_of(artifact)})
    ids = [j["id"] for j in jobs]
    if len(ids) != len(set(ids)):
        raise ValueError("two artifacts plan the same build job; give them different targets")
    outputs = {"jobs": json.dumps(jobs), "count": str(len(jobs))}
    target = output or os.environ.get("GITHUB_OUTPUT")
    if target:
        with open(target, "a", encoding="utf-8") as handle:
            for key, value in outputs.items():
                handle.write(f"{key}={value}\n")
    for job in jobs:
        print(f"build  {job['id']} on {job['os']}", flush=True)
    return jobs


def sha256_file(path):
    """Write `<file>.sha256` as `sha256sum` does: '<hex>  <name>'."""
    digest = hashlib.sha256(Path(path).read_bytes()).hexdigest()
    Path(f"{path}.sha256").write_text(f"{digest}  {Path(path).name}\n", encoding="utf-8")


def archive_binary(binary, name, include, out, windows):
    """`out/<name>.zip` (Windows) or `.tar.gz`, holding `<name>/<binary>` and
    the included files. Returns the archive's path."""
    files = [Path(binary)] + [Path(f) for f in include]
    out.mkdir(parents=True, exist_ok=True)
    if windows:
        target = out / f"{name}.zip"
        with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
            for file in files:
                archive.write(file, f"{name}/{file.name}")
    else:
        target = out / f"{name}.tar.gz"
        with tarfile.open(target, "w:gz") as archive:
            for file in files:
                info = archive.gettarinfo(str(file), f"{name}/{file.name}")
                if file == Path(binary):
                    info.mode = 0o755
                with open(file, "rb") as handle:
                    archive.addfile(info, handle)
    return target


def prepare(job):
    """Run an artifact's `prepare` command before it is built (the build action
    calls this before maturin-action, which builds wheels by itself)."""
    job = json.loads(job) if isinstance(job, str) else job
    if command := job.get("prepare"):
        run(command, shell=True, env={"VERSION": job["version"], "PACKAGE": job["package"],
                                      "TARGET": job.get("target", "")})


def github_release(name, stage, notes_out, read=None, runner=None, options_only=False):
    """Shape a `github` package's release from rab.yml: write its
    `checksums` file into `stage` (over every file there but the `.sha256`
    ones), and run its `notes` command into `notes_out`. Returns
    {"notes": bool, "attest": bool, "checksums": name or ""}; with
    `options_only`, only returns it (a verify-only run)."""
    release = load(read or files_on_disk())
    package = next((p for p in release.packages if p.registry == "github" and p.name == name), None)
    if package is None:
        raise ValueError(f"{CONFIG} has no github package {name!r}")
    options = dict(package.github)
    stage = Path(stage)
    sums = options.get("checksums") or ""
    shape = {"notes": bool(options.get("notes")), "attest": options.get("attest") is True, "checksums": sums,
             "homebrew": dict(options.get("homebrew") or {}), "chocolatey": dict(options.get("chocolatey") or {})}
    if options_only:
        return shape
    if sums:
        files = sorted(p for p in stage.iterdir()
                       if p.is_file() and not p.name.endswith(".sha256") and p.name != sums)
        if not files:
            raise RuntimeError(f"{name}: no files in {stage} to list in {sums}")
        lines = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in files]
        (stage / sums).write_text("".join(lines), encoding="utf-8")
    if command := options.get("notes"):
        result = (runner or subprocess.run)(
            bash_command(command), check=True, text=True, capture_output=True,
            env={**os.environ, "VERSION": package.version, "PACKAGE": package.name, "TAG": package.tag})
        if not result.stdout.strip():
            raise RuntimeError(f"{name}: the notes command printed nothing")
        Path(notes_out).write_text(result.stdout, encoding="utf-8")
    return shape


# ---------------------------------------------------------------------------
# Homebrew and Chocolatey: made from a published GitHub release

# `${name}` placeholders only, so a template's own `$var`, `#{var}` or
# PowerShell `${env:X}` is left alone.
PLACEHOLDER = re.compile(r"\$\{([a-z0-9_]+)\}")
SUM_LINE = re.compile(r"^([0-9a-f]{64}) [ *](\S+)$")


def parse_sums(text):
    """{file name: sha256} from `sha256sum` output (or .sha256 files, joined)."""
    sums = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        match = SUM_LINE.match(line.strip())
        if not match:
            raise ValueError(f"not a sha256sum line: {line!r}")
        sums[PurePosixPath(match[2]).name] = match[1]
    return sums


def channel_values(package, sums, repo):
    """The placeholders a template can use: `version`, `tag`, `repository`,
    `base_url` (the release's download URL), and for each archive of a
    rust-binary (`<bin>-v<version>-<target>.tar.gz|.zip`) `url_<target>` and
    `sha256_<target>`, with the target's `-` as `_`."""
    base = f"https://github.com/{repo}/releases/download/{package.tag}"
    values = {"version": package.version, "tag": package.tag, "repository": repo, "base_url": base}
    archive = re.compile(rf"(.+?)-v{re.escape(package.version)}-([a-z0-9_]+(?:-[a-z0-9_]+){{2,3}})\.(?:tar\.gz|zip)")
    for name, sha in sorted(sums.items()):
        if match := archive.fullmatch(name):
            key = match[2].replace("-", "_")
            if f"sha256_{key}" in values:
                raise ValueError(f"two archives for {match[2]}: name the one each template means")
            values[f"sha256_{key}"] = sha
            values[f"url_{key}"] = f"{base}/{name}"
    return values


def render_template(text, values, where):
    """Fill every `${name}`; one without a value is an error, never left in."""
    def fill(match):
        if match[1] not in values:
            raise ValueError(f"{where}: no value for ${{{match[1]}}} (there are: {', '.join(sorted(values))})")
        return values[match[1]]
    return PLACEHOLDER.sub(fill, text)


def render_channel(name, channel, sums_text, out, read=None, repo=None):
    """Render a github package's `homebrew` formula or `chocolatey` package
    from its release's checksums into `out`. Returns the files written."""
    release = load(read or files_on_disk())
    package = next((p for p in release.packages if p.registry == "github" and p.name == name), None)
    settings = dict(package.github).get(channel) if package else None
    if not settings:
        raise ValueError(f"{CONFIG}: github package {name!r} has no {channel}")
    values = channel_values(package, parse_sums(sums_text), repo or repository())
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    if channel == "homebrew":
        template = Path(settings["formula"])
        target = out / f"{formula_name(settings)}.rb"
        target.write_text(render_template(template.read_text(encoding="utf-8"), values, str(template)),
                          encoding="utf-8")
        return [target]
    source = Path(settings["package"])
    if not source.is_dir():
        raise ValueError(f"{name}: chocolatey package {source} is not a directory")
    written = []
    for file in sorted(f for f in source.rglob("*") if f.is_file()):
        relative = file.relative_to(source)
        target = out / str(relative).removesuffix(".tmpl")
        target.parent.mkdir(parents=True, exist_ok=True)
        if file.name.endswith(".tmpl"):
            target.write_text(render_template(file.read_text(encoding="utf-8"), values, str(file)),
                              encoding="utf-8")
        else:
            shutil.copy2(file, target)
        written.append(target)
    if len([f for f in written if f.suffix == ".nuspec"]) != 1:
        raise ValueError(f"{name}: chocolatey package {source} needs exactly one .nuspec (or .nuspec.tmpl)")
    return written


def open_tap_pr(repo, branch, base, title, body):
    """Open (or find) the tap's pull request with the GitHub CLI."""
    found = subprocess.run(["gh", "pr", "list", "--repo", repo, "--head", branch, "--state", "open",
                            "--json", "url", "--jq", '.[0].url // ""'],
                           check=True, text=True, capture_output=True).stdout.strip()
    if found:
        return found
    return subprocess.run(["gh", "pr", "create", "--repo", repo, "--base", base, "--head", branch,
                           "--title", title, "--body", body],
                          check=True, text=True, capture_output=True).stdout.strip()


def update_tap(tap, formula, repo, version, release_url, open_pr=open_tap_pr):
    """Put `formula` in the tap checkout `tap` as Formula/<file>, on the
    branch `<formula name>-<version>`, and open a pull request for it.
    Re-running replaces that branch and reuses the open pull request; a tap
    that already has the formula is left alone. Returns the PR URL or None."""
    tap, formula = Path(tap), Path(formula)
    name = formula.stem
    git_tap = lambda *args, **kw: git("-C", str(tap), *args, **kw)  # noqa: E731
    base = git_tap("rev-parse", "--abbrev-ref", "HEAD")
    (tap / "Formula").mkdir(exist_ok=True)
    shutil.copy2(formula, tap / "Formula" / formula.name)
    if not git_tap("status", "--porcelain", "--", f"Formula/{formula.name}"):
        print(f"the tap's {base} already has {name} {version}", flush=True)
        return None
    branch = f"{name}-{version}"
    git_tap("checkout", "--quiet", "-B", branch)
    git_tap("add", f"Formula/{formula.name}")
    git_tap("-c", "user.name=github-actions[bot]",
            "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
            "commit", "--quiet", "-m", f"{name} {version}")
    # The branch is the release's own, named for the version: a re-run replaces it.
    git_tap("push", "--quiet", "--force", "origin", f"HEAD:refs/heads/{branch}")
    url = open_pr(repo, branch, base, f"{name} {version}",
                  f"The Homebrew formula for [{name} {version}]({release_url}), rendered by its release run "
                  "(rab, the Release Asset Bundle).")
    print(f"tap pull request for {name} {version}: {url}", flush=True)
    return url


# ---------------------------------------------------------------------------
# Retry policy: which publications can be run again
#
# Defined by rab, not configured: it is what each channel allows.
#   once            a version is permanent: never uploaded again (rule 1).
#   finish          an unfinished one (a draft GitHub release) is completed;
#                   a published one is never touched again.
#   idempotent      publishing again is harmless: done again until done.
#   until-accepted  can be pushed again until the channel has accepted it
#                   (accepted includes "in moderation": pushing again would
#                   only replace the version under review), or rejected it
#                   (a rejected version can never be pushed again).
# The registries say themselves whether a version is published (`published_on`);
# the channels made from a GitHub release have their own state, read live
# (`channel_state`), so `tag` and the gate can select a published package
# again for the channels it still lacks.
RETRY = {"github": "finish", "crates.io": "once", "pypi": "once", "npm": "once", "vscode": "once",
         "homebrew": "idempotent", "chocolatey": "until-accepted"}
# Channel states that count as done. Homebrew: `merged` (the tap's default
# branch has the version), `proposed` (an open pull request from the
# release's branch: merging it is the tap's maintainers' step), `prerelease`
# (prereleases are left out of the tap). Chocolatey: `listed` (approved), and
# `submitted` (in its checks or moderation, which can take days). Anything
# else (`due`) is due, except a terminal state.
DONE = {"merged", "proposed", "prerelease", "listed", "submitted"}
# Channel states that end the version on that channel: neither done nor due,
# and never retried. Chocolatey's `rejected`: the community repository keeps a
# rejected version and refuses every push of it ("Package versions that are
# approved, rejected, or exempted cannot be modified"), so only a new version
# can reach Chocolatey. {state: what to tell the maintainer}.
TERMINAL = {"rejected": "rejected: publish a new version"}


def state_text(state):
    """A channel state as `status` and `tag` print it."""
    return TERMINAL.get(state, state)


def channels_of(package):
    """Every channel `package` publishes to: its registry, then the channels
    made from its GitHub release, in CHANNEL_KEYS order."""
    options = dict(package.github)
    return [package.registry] + [c for c in CHANNEL_KEYS if package.registry == "github" and options.get(c)]


def formula_name(settings):
    """A `homebrew` setting's formula name: `name`, else the template's file
    name without .tmpl and .rb."""
    return settings.get("name") or PurePosixPath(settings["formula"]).name.removesuffix(".tmpl").removesuffix(".rb")


def github_headers():
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    return {"Accept": "application/vnd.github+json", **({"Authorization": f"Bearer {token}"} if token else {})}


def homebrew_state(package, settings, fetch=http_status):
    """`merged`, `proposed`, `prerelease` or `due`: whether the tap's default
    branch has Formula/<name>.rb at this version, else whether a pull request
    from the release's branch `<name>-<version>` is open on the tap."""
    if "-" in package.version:
        return "prerelease"
    tap, name = settings["tap"], formula_name(settings)
    status, body = fetch(f"https://api.github.com/repos/{tap}/contents/Formula/{quote(name)}.rb",
                         headers=github_headers())
    if status == 200:
        content = base64.b64decode(json.loads(body).get("content") or "").decode("utf-8", "replace")
        if version_in(content, package.version):
            return "merged"
    head = f"{tap.split('/')[0]}:{name}-{package.version}"
    status, body = fetch(f"https://api.github.com/repos/{tap}/pulls?state=open&head={quote(head)}",
                         headers=github_headers())
    return "proposed" if status == 200 and json.loads(body) else "due"


def chocolatey_id(directory, commit=None):
    """The `<id>` in a chocolatey package directory's one .nuspec (or
    .nuspec.tmpl), at `commit` or else in the working tree."""
    directory = directory.rstrip("/")
    if commit:
        names = git("ls-tree", "-r", "--name-only", commit, "--", f"{directory}/").splitlines()
        texts = {n: git("show", f"{commit}:{n}") for n in names if n.endswith((".nuspec", ".nuspec.tmpl"))}
    else:
        texts = {str(p): p.read_text(encoding="utf-8") for p in (root() / directory).rglob("*")
                 if p.is_file() and p.name.endswith((".nuspec", ".nuspec.tmpl"))}
    ids = [m[1].strip() for m in (re.search(r"<id>([^<]+)</id>", t) for t in texts.values()) if m]
    if len(ids) != 1 or "${" in ids[0]:
        raise ValueError(f"chocolatey package {directory} needs exactly one .nuspec with a literal <id>")
    return ids[0]


def chocolatey_state(package, settings, fetch=http_status, commit=None):
    """`listed`, `submitted`, `rejected` or `due`, from the community
    repository's API: the version's PackageStatus (Approved or Exempted is
    listed; Submitted, in checks or moderation, is submitted), or due when it
    has never been pushed."""
    ident = chocolatey_id(settings["package"], commit)
    status, body = fetch(f"https://community.chocolatey.org/api/v2/Packages(Id='{quote(ident)}',"
                         f"Version='{quote(package.version)}')")
    if status != 200:
        return "due"
    text = body.decode("utf-8", "replace") if isinstance(body, bytes) else body
    found = re.search(r"<d:PackageStatus>([^<]*)</d:PackageStatus>", text)
    state = found[1].strip().lower() if found else ""
    if state == "rejected":
        return "rejected"
    if state in ("approved", "exempted"):
        return "listed"
    if not state:
        approved = re.search(r"<d:IsApproved[^>]*>([^<]*)</d:IsApproved>", text)
        return "listed" if approved is None or approved[1].strip() == "true" else "submitted"
    return "submitted"


def channel_state(package, channel, commit=None, fetch=http_status):
    """The live state of a channel made from `package`'s GitHub release."""
    settings = dict(dict(package.github).get(channel) or {})
    if channel == "homebrew":
        return homebrew_state(package, settings, fetch)
    if channel == "chocolatey":
        return chocolatey_state(package, settings, fetch, commit)
    raise ValueError(f"{channel} is not a channel made from a release")


# What the community repository answers a push of a version it already has
# and will not replace (approved, exempted or rejected; a version still in its
# checks or moderation is replaced by a new push): NuGetGallery's "A package
# with ID '<id>' and version '<version>' already exists and cannot be
# modified.", which choco 2.x rewrites as "This package version already exists
# on the repository and cannot be modified." (choco's NugetPush.cs). Only this
# phrase: choco's generic "It's possible the package version already exists"
# (any 406 or 409, an invalid nuspec too) is not matched.
CHOCOLATEY_EXISTS = re.compile(r"already exists (?:on the repository )?and cannot be modified", re.I)


def chocolatey_refused(name, log, state_of=None, read=None):
    """After `choco push` failed for package `name` (log: its output): the
    channel's state when the push was refused only because the community
    repository already has the version, which counts as pushed (a re-run
    after a push whose answer was lost, or a version listed since the
    gate looked). Raises otherwise, and when the version was rejected: a
    rejected version cannot be pushed again, so it needs a new version."""
    if not CHOCOLATEY_EXISTS.search(log):
        raise RuntimeError(f"{name}: choco push failed (its output is above)")
    package = next((p for p in load(read or files_on_disk()).packages if p.name == name), None)
    if package is None:
        raise RuntimeError(f"{name} is not a package of {CONFIG}")
    try:
        state = (state_of or channel_state)(package, "chocolatey")
    except (RuntimeError, OSError, ValueError) as error:
        print(f"{package}: cannot read its Chocolatey state ({error})", flush=True)
        state = "unknown"
    if state in TERMINAL:
        raise RuntimeError(f"{package}: Chocolatey {TERMINAL[state]} (a rejected version cannot be pushed "
                           "again: fix the package and release a new version)")
    print(f"{package}: the community repository already has this version ({state}); counted as pushed",
          flush=True)
    return state


def pending_channels(package, state_of, ended=None):
    """{channel: state} of the channels made from a published `package` that
    are not done and may be run again (`idempotent` or `until-accepted`).
    `state_of(package, channel)` reads a channel's state. A channel in a
    TERMINAL state is not pending: it goes into `ended` ({channel: state}),
    when given."""
    pending = {}
    for channel in channels_of(package)[1:]:
        if RETRY[channel] in ("idempotent", "until-accepted"):
            state = state_of(package, channel)
            if state in TERMINAL:
                if ended is not None:
                    ended[channel] = state
            elif state not in DONE:
                pending[channel] = state
    return pending


def bash_command(command):
    """`command` as an argument list that runs it in bash. Commands run in bash
    everywhere (GitHub's Windows runners have Git's bash). Not `shell=True`
    with `executable=bash`: on Windows that still builds `<shell> /c "..."`,
    which bash cannot read."""
    bash = shutil.which("bash")
    if not bash:
        raise RuntimeError("bash is not on PATH")
    return [bash, "-c", command]


def run(command, cwd=None, env=None, shell=False):
    print(f"$ {command if shell else ' '.join(command)}", flush=True)
    subprocess.run(bash_command(command) if shell else command, cwd=cwd,
                   env={**os.environ, **(env or {})}, check=True)


class _NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def github_api(path, accept="application/vnd.github+json"):
    """(status, headers, body) of a GET on the GitHub API with the job's token,
    without following redirects: an artifact's /zip answers with a signed URL
    that must be fetched without the token."""
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN") or gh_token()
    if not token:
        raise RuntimeError("ci-artifact needs GH_TOKEN (a token with actions: read) to read CI artifacts; "
                           "at a terminal, `gh auth login` gives one")
    request = Request(f"https://api.github.com{path}", headers={
        "User-Agent": USER_AGENT, "Accept": accept, "Authorization": f"Bearer {token}",
        "X-GitHub-Api-Version": "2022-11-28"})
    try:
        with build_opener(_NoRedirect).open(request, timeout=60) as response:
            return response.status, dict(response.headers), response.read()
    except HTTPError as error:
        return error.code, dict(error.headers or {}), error.read()


def gh_token():
    """The GitHub CLI's token, for a person running `pin` at a terminal, or ''."""
    if not shutil.which("gh"):
        return ""
    result = subprocess.run(["gh", "auth", "token"], capture_output=True, text=True)
    return result.stdout.strip() if result.returncode == 0 else ""


def download(url):
    """The bytes at a signed URL, fetched with no credentials."""
    with urlopen(Request(url, headers={"User-Agent": USER_AGENT}), timeout=300) as response:
        return response.read()


def changes_since(built, tagged):
    """How `tagged` relates to `built` in this repository, from the GitHub API
    (the CI run's commit need not be in the release checkout): the compare
    status (`identical`, `ahead`, `behind` or `diverged`) and the files that
    differ between them."""
    status, _, body = github_api(f"/repos/{repository()}/compare/{built}...{tagged}")
    if status != 200:
        raise RuntimeError(f"cannot compare {built} with {tagged} in {repository()} (HTTP {status})")
    data = json.loads(body)
    return data.get("status"), [entry["filename"] for entry in data.get("files") or []]


def version_in(name, version):
    """Whether a file name carries exactly `version` (optionally as `v1.0`, as
    rust-binary archives do): not `11.0` or `1.0.1` for `1.0`, nor its
    pre-release `1.0rc1` or a local `1.0+x`."""
    return re.search(rf"(?<![0-9A-Za-z.])v?{re.escape(version)}(?![0-9A-Za-z+]|\.[0-9])", name) is not None


def promote(job, out, tagged=None):
    """Copy the files of one pinned CI artifact into `out`, unchanged, after
    proving they are the reviewed bytes of this release: the archive has the
    pinned SHA-256 and has not expired, and the tagged commit is the commit
    that built it, or a descendant that changes nothing but `rab.yml`
    (rule 4: a release is one commit's files). The pin cannot be in the commit
    the artifact was built from, so the commit that records it is allowed."""
    ident, pinned = job["artifact"], job["sha256"]
    where = f"{job['package']}: CI artifact {ident}"
    status, _, body = github_api(f"/repos/{repository()}/actions/artifacts/{ident}")
    if status != 200:
        raise RuntimeError(f"{where}: not found in {repository()} (HTTP {status})")
    meta = json.loads(body)
    if meta.get("expired"):
        raise RuntimeError(f"{where} has expired; pin a newer run's artifact")
    if meta.get("digest") and meta["digest"] != f"sha256:{pinned}":
        raise RuntimeError(f"{where}: GitHub records {meta['digest']}, rab.yml pins sha256:{pinned}")
    if job.get("name") and not fnmatch.fnmatchcase(meta.get("name") or "", job["name"]):
        raise RuntimeError(f"{where} is named {meta.get('name')!r}, not {job['name']!r}: pin the right artifact")
    built = (meta.get("workflow_run") or {}).get("head_sha")
    if not built:
        raise RuntimeError(f"{where}: GitHub does not say which commit built it")
    tagged = tagged or git("rev-parse", "HEAD")
    relation, changed = changes_since(built, tagged)
    if relation not in ("identical", "ahead"):
        raise RuntimeError(f"{where} was built from {built[:12]}, which the tagged commit does not descend from "
                           f"({relation}): a release is one commit. Pin an artifact built on this branch.")
    if other := [name for name in changed if name not in (CONFIG, OLD_CONFIG)]:
        raise RuntimeError(f"{where} was built from {built[:12]}; since then {', '.join(other[:5])}"
                           f"{' and more' if len(other) > 5 else ''} changed: a release is one commit. "
                           f"Only {CONFIG} (the pin itself) may change after the build.")
    data = artifact_archive(ident, where)
    if hashlib.sha256(data).hexdigest() != pinned:
        raise RuntimeError(f"{where}: the archive's SHA-256 is {hashlib.sha256(data).hexdigest()}, "
                           f"rab.yml pins {pinned}")
    copied = []
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for info, base in release_members(archive, job, where):
            target = out / base
            target.write_bytes(archive.read(info))
            copied.append(target)
    print(f"promoted {where} ({built[:12]}): " + ", ".join(p.name for p in copied), flush=True)
    return copied


def artifact_archive(ident, where):
    """The bytes of CI artifact `ident`'s zip archive."""
    status, headers, body = github_api(f"/repos/{repository()}/actions/artifacts/{ident}/zip")
    location = {k.lower(): v for k, v in headers.items()}.get("location")
    if status in (301, 302, 303, 307, 308) and location:
        return download(location)
    if status == 200:
        return body
    raise RuntimeError(f"{where}: download refused (HTTP {status})")


def release_members(archive, job, where):
    """[(member, file name)] of the archive's members `job["files"]` selects,
    each a safe path whose name carries exactly the package's version; at
    least one, and no two with the same name."""
    version = pep440(job["version"]) if job["registry"] == "pypi" else job["version"]
    chosen, names = [], set()
    for info in archive.infolist():
        name = info.filename
        if info.is_dir() or not fnmatch.fnmatchcase(name, job["files"]):
            continue
        parts = PurePosixPath(name).parts
        if name.startswith("/") or "\\" in name or ".." in parts:
            raise RuntimeError(f"{where}: unsafe path {name!r} in the archive")
        if parts[-1] in names:
            raise RuntimeError(f"{where}: two members are named {parts[-1]}")
        if not version_in(parts[-1], version):
            raise RuntimeError(f"{where}: {parts[-1]} is not version {version} of {job['package']}")
        names.add(parts[-1])
        chosen.append((info, parts[-1]))
    if not chosen:
        raise RuntimeError(f"{where}: no member matches {job['files']!r}")
    return chosen


def ci_artifact_nodes(text):
    """{(package index, artifact index): {"artifact": node, "sha256": node}} for
    every ci-artifact in rab.yml's text: the YAML nodes of the values `pin`
    rewrites, whose marks say where each is written."""
    import yaml
    def value(mapping, key):
        return next((v for k, v in mapping.value if getattr(k, "value", None) == key), None)
    root_node, found = yaml.compose(text), {}
    packages = value(root_node, "packages") if isinstance(root_node, yaml.MappingNode) else None
    for p_index, package in enumerate(getattr(packages, "value", None) or []):
        artifacts = value(package, "artifacts") if isinstance(package, yaml.MappingNode) else None
        for a_index, artifact in enumerate(getattr(artifacts, "value", None) or []):
            if isinstance(artifact, yaml.MappingNode) and getattr(value(artifact, "kind"), "value", None) == "ci-artifact":
                found[(p_index, a_index)] = {"artifact": value(artifact, "artifact"), "sha256": value(artifact, "sha256")}
    return found


def run_artifacts(run_id):
    """Every artifact of CI run `run_id` in this repository."""
    found, page = [], 1
    while True:
        status, _, body = github_api(f"/repos/{repository()}/actions/runs/{run_id}/artifacts?per_page=100&page={page}")
        if status != 200:
            raise RuntimeError(f"cannot list the artifacts of run {run_id} in {repository()} (HTTP {status})")
        batch = json.loads(body).get("artifacts") or []
        found += batch
        if len(batch) < 100:
            return found
        page += 1


def pin(run_id, only=None, dry_run=False, path=None):
    """Point each ci-artifact that has a `name` at the matching artifact of
    CI run `run_id`, after checking it as the release run will: the run
    succeeded, exactly one unexpired artifact matches, its archive's SHA-256 is
    the digest GitHub records, and `files` selects members carrying exactly
    the package's version. Rewrites only those `artifact:` and `sha256:`
    values in rab.yml, keeping comments and layout (not with `dry_run`).
    Returns what changed, then any warning about tagging HEAD."""
    path = path or config_path()
    text = path.read_text(encoding="utf-8")

    def reading(name):
        if name != path.name:
            raise FileNotFoundError(name)
        return text

    release = load(reading)
    if only and only not in {p.name for p in release.packages}:
        raise ValueError(f"{CONFIG} lists no package {only!r}")
    entries = [(p_index, a_index, package, artifact)
               for p_index, package in enumerate(release.packages) if not only or package.name == only
               for a_index, artifact in enumerate(package.artifacts) if artifact.get("kind") == "ci-artifact"]
    unnamed = [f"{package.name}: artifact {a_index + 1}" for _, a_index, package, artifact in entries
               if not artifact.get("name")]
    entries = [entry for entry in entries if entry[3].get("name")]
    if not entries:
        raise ValueError("no ci-artifact " + (f"of {only} " if only else "") + "has a `name`: give each the CI "
                         "artifact's name (a glob) so `pin` can find it in a run")
    status, _, body = github_api(f"/repos/{repository()}/actions/runs/{run_id}")
    if status != 200:
        raise RuntimeError(f"run {run_id} not found in {repository()} (HTTP {status})")
    run_meta = json.loads(body)
    if (run_meta.get("status"), run_meta.get("conclusion")) != ("completed", "success"):
        raise RuntimeError(f"run {run_id} is {run_meta.get('status')}/{run_meta.get('conclusion')}: "
                           "pin only the artifacts of a successful run")
    built = run_meta.get("head_sha") or ""
    available = run_artifacts(run_id)
    nodes = ci_artifact_nodes(text)
    edits, lines = [], []
    for p_index, a_index, package, artifact in entries:
        where = f"{package.name}: artifact {a_index + 1} ({artifact['name']})"
        matches = [a for a in available if fnmatch.fnmatchcase(a.get("name") or "", artifact["name"])]
        live = [a for a in matches if not a.get("expired")]
        if len(live) != 1:
            names = ", ".join(sorted(a.get("name") or "?" for a in (live or matches))) or "nothing"
            raise RuntimeError(f"{where}: run {run_id} has {len(live)} unexpired artifacts matching it "
                               f"({names}); exactly one must match"
                               + ("" if live or matches else
                                  f". The run's artifacts: {', '.join(sorted(a.get('name') or '?' for a in available)) or 'none'}"))
        chosen = live[0]
        data = artifact_archive(chosen["id"], where)
        digest = hashlib.sha256(data).hexdigest()
        if chosen.get("digest") and chosen["digest"] != f"sha256:{digest}":
            raise RuntimeError(f"{where}: GitHub records {chosen['digest']}, the archive is sha256:{digest}")
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            members = [base for _, base in release_members(
                archive, {"files": artifact["files"], "version": package.version,
                          "registry": package.registry, "package": package.name}, where)]
        node = nodes.get((p_index, a_index)) or {}
        if not node.get("artifact") or not node.get("sha256"):
            raise ValueError(f"{where}: write `artifact:` and `sha256:` in {CONFIG} (any placeholder) for pin "
                             "to replace")
        quote_mark = node["sha256"].style if node["sha256"].style in ("'", '"') else '"'
        edits += [(node["artifact"], str(chosen["id"])), (node["sha256"], f"{quote_mark}{digest}{quote_mark}")]
        same = (artifact.get("artifact"), artifact.get("sha256")) == (chosen["id"], digest)
        lines.append(f"{where}: " + ("already pinned to " if same else f"{artifact.get('artifact')} -> ")
                     + f"{chosen['id']} {chosen.get('name')} sha256 {digest[:12]} ({', '.join(members)})")
    for edit_node, replacement in sorted(edits, key=lambda e: e[0].start_mark.index, reverse=True):
        text = text[:edit_node.start_mark.index] + replacement + text[edit_node.end_mark.index:]
    repinned = load(reading)
    for p_index, a_index, package, artifact in entries:
        again = repinned.packages[p_index].artifacts[a_index]
        if not isinstance(again.get("artifact"), int) or not re.fullmatch(r"[0-9a-f]{64}", str(again.get("sha256"))):
            raise RuntimeError(f"{package.name}: artifact {a_index + 1}: the rewritten {CONFIG} does not read back; "
                               "nothing was written")
    lines.insert(0, f"run {run_id} ({run_meta.get('event')} on {run_meta.get('head_branch')}, "
                    f"built from {built[:12]}):")
    for name in unnamed:
        lines.append(f"warning: {name} has no `name`, so pin left it as it was")
    try:
        head = git("rev-parse", "HEAD")
        relation, changed = changes_since(built, head)
        other = [name for name in changed if name not in (CONFIG, OLD_CONFIG)]
        if relation not in ("identical", "ahead") or other:
            lines.append(f"warning: tagging HEAD ({head[:12]}) would be refused: it "
                         + (f"does not descend from {built[:12]} ({relation})" if relation not in ("identical", "ahead")
                            else f"changes {', '.join(other[:5])}{' and more' if len(other) > 5 else ''} since "
                                 f"{built[:12]}")
                         + f". Tag a commit that adds only this pin to {built[:12]}.")
    except (RuntimeError, subprocess.CalledProcessError, OSError) as error:
        lines.append(f"warning: could not compare HEAD with {built[:12]}: {error}")
    if not dry_run:
        path.write_text(text, encoding="utf-8")
    return lines


def build(job, out=Path("dist")):
    """Build one planned job into `out`; for GitHub Releases, add a .sha256
    beside every file. maturin jobs are built by maturin-action before this
    step, which then only adds the checksums."""
    job = json.loads(job) if isinstance(job, str) else job
    out = Path(out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    before = set(out.iterdir())
    kind = job["kind"]
    if kind == "rust-binary":
        windows = "windows" in job["target"]
        run(["cargo", "build", "--release", "--locked", "-p", job["crate"], "--bin", job["bin"],
             "--target", job["target"]])
        binary = Path("target") / job["target"] / "release" / (job["bin"] + (".exe" if windows else ""))
        archive_binary(binary, f"{job['bin']}-v{job['version']}-{job['target']}", job.get("include", []),
                       out, windows)
    elif kind == "python":
        run([sys.executable, "-m", "pip", "install", "--quiet", "build"])
        run([sys.executable, "-m", "build", "--outdir", str(out), job["dir"]])
    elif kind == "vsix":
        install = ["npm", "ci"] if Path(job["dir"], "package-lock.json").exists() else ["npm", "install"]
        run(install, cwd=job["dir"])
        name = job["package"].split(".", 1)[-1]
        run(["npx", "--yes", "@vscode/vsce", "package", "--out", str(out / f"{name}-{job['version']}.vsix")],
            cwd=job["dir"])
    elif kind == "command":
        run(job["run"], shell=True, env={"VERSION": job["version"], "PACKAGE": job["package"], "OUT": str(out)})
        for path in Path().glob(job["outputs"]):
            if path.is_file() and path.resolve().parent != out:
                shutil.copy2(path, out / path.name)
    elif kind == "ci-artifact":
        promote(job, out)
    elif kind in ("maturin", "maturin-sdist"):
        # maturin-action wrote into <dir>/dist; collect what it left elsewhere.
        built = Path(job.get("dir") or ".") / "dist"
        if built.resolve() != out and built.is_dir():
            for path in built.iterdir():
                if path.is_file():
                    shutil.copy2(path, out / path.name)
    else:
        raise ValueError(f"unknown build kind {kind!r}")
    made = sorted(p for p in out.iterdir() if p not in before and not p.name.endswith(".sha256"))
    if kind in ("maturin", "maturin-sdist"):
        made = sorted(p for p in out.iterdir() if not p.name.endswith(".sha256"))
    if not made:
        raise RuntimeError(f"{job['id']} produced no files in {out}")
    if test := job.get("test"):
        # The artifact's own test, on what was just built, before anything
        # can publish it: a failure fails the build, and the publish jobs need it.
        run(test, shell=True, env={"DIST": str(out), "FILES": " ".join(str(p) for p in made),
                                   "VERSION": job["version"], "PACKAGE": job["package"],
                                   "TARGET": job.get("target", "")})
        print(f"tested {job['id']}", flush=True)
    if job["registry"] == "github":
        for path in made:
            sha256_file(path)
    print(f"built  {job['id']}: " + ", ".join(p.name for p in made), flush=True)
    return made


# ---------------------------------------------------------------------------
# Tags and runs


def remote_tags(remote):
    """{tag: commit} on the remote, peeled to commits."""
    tags = {}
    for line in git("ls-remote", "--tags", remote).splitlines():
        sha, ref = line.split("\t")
        name = ref.removeprefix("refs/tags/")
        if name.endswith("^{}"):
            tags[name[:-3]] = sha
        else:
            tags.setdefault(name, sha)
    return tags


def lightweight(remote, names):
    """The tags among `names` that are lightweight on the remote (no ^{} line)."""
    peeled = {line.split("\t")[1].removeprefix("refs/tags/")[:-3]
              for line in git("ls-remote", "--tags", remote).splitlines() if line.endswith("^{}")}
    return {n for n in names if n not in peeled}


def have_commits(existing, remote):
    """Fetch tagged commits the local clone lacks, so their files can be read."""
    missing = [c for c in set(existing.values())
               if subprocess.run(["git", "cat-file", "-e", f"{c}^{{commit}}"], cwd=root(),
                                 capture_output=True).returncode]
    if missing:
        git("fetch", "--quiet", remote, *missing)


def run_of(tag_name):
    """The latest release run for a tag: status, conclusion, url, head_sha and
    whether a publish job started. None without `gh` or without a run."""
    if not shutil.which("gh"):
        return None
    result = subprocess.run(
        ["gh", "run", "list", "--branch", tag_name, "--limit", "1",
         "--json", "status,conclusion,url,headSha,databaseId",
         "--jq", '.[0] | "\\(.status) \\(.conclusion) \\(.url) \\(.headSha) \\(.databaseId)"'],
        cwd=root(), text=True, capture_output=True)
    fields = result.stdout.split()
    if result.returncode or len(fields) != 5:
        return None
    status, conclusion, url, head_sha, run_id = fields
    jobs = subprocess.run(
        ["gh", "api", f"repos/{{owner}}/{{repo}}/actions/runs/{run_id}/jobs",
         "--jq", '[.jobs[] | select((.name | startswith("publish")) and .status != "queued"'
                 ' and .conclusion != "skipped")] | length'],
        cwd=root(), text=True, capture_output=True)
    # Unknown counts as started: a publish job may have uploaded.
    started = jobs.returncode != 0 or jobs.stdout.strip() != "0"
    return {"status": status, "conclusion": conclusion, "url": url, "head_sha": head_sha,
            "publish_started": started}


def dead(run, tagged):
    """Whether a run proves nothing was published from `tagged`: it ran there,
    ended without success, and no publish job started."""
    return bool(run and run["head_sha"] == tagged and run["status"] == "completed"
                and run["conclusion"] != "success" and not run["publish_started"])


def tag_subject(name, remote="origin"):
    """The first line of an annotated tag's message, fetched from `remote`
    (it may have moved); "" for a lightweight tag."""
    ref = f"refs/tags/{name}"
    git("fetch", "--quiet", "--no-tags", remote, f"+{ref}:{ref}")
    if git("cat-file", "-t", ref) != "tag":
        return ""
    return git("for-each-ref", ref, "--format=%(contents:subject)")


def not_its_own(release, existing, sha, remote, packages=None):
    """Package tags already on the remote at another commit that were not
    made for that package: `tag` writes `<name> <version> (<registry>)` as a
    record's first line. Another package's tag with the same name (a crate and
    a PyPI package called alike), or one made by other tooling, is not this
    package's record."""
    found = []
    for package in packages if packages is not None else release.packages:
        tagged = existing.get(package.tag)
        if tagged and tagged != sha and tag_subject(package.tag, remote) != str(package):
            found.append(package)
    return found


def foreign_error(packages, existing):
    lines = [f"  {p.tag} at {existing[p.tag][:12]}: not {p}'s record" for p in packages]
    return ("these tags already exist for something else:\n" + "\n".join(lines) + "\n"
            "Give the package a tag format of its own in rab.yml (for example "
            "`tag: \"python-v{version}\"` for a PyPI package named like a crate), or bump its version.")


def release_at(commit, package=None):
    """The release configured at `commit`; a commit without rab.yml or
    rab.yml (a tag from before the repository adopted the kit) is refused."""
    try:
        return load(files_at(commit))
    except subprocess.CalledProcessError:
        what = f"{package.tag} is on {commit[:12]}, which" if package else f"{commit[:12]}"
        raise RuntimeError(f"{what} has no {CONFIG} (nor {OLD_CONFIG}): the tag predates the kit. Bump the package's "
                           "version, or delete the stale tag if nothing was published from it.") from None


def changed_files(package, old, new):
    names = git("diff", "--name-only", old, new).splitlines()
    return [n for n in names if any(fnmatch.fnmatch(n, pattern) for pattern in package.shipped)]


def split_from(release, existing, sha, binds):
    """Packages tagged on another commit whose shipped files differ at `sha`:
    releasing `sha` would put other code under their numbers. Returns
    {commit: [description]}."""
    found = {}
    for package in release.packages:
        tagged = existing.get(package.tag)
        if not tagged or tagged == sha or not binds(package, tagged):
            continue
        if changed := changed_files(package, tagged, sha):
            shown = ", ".join(changed[:3]) + (", ..." if len(changed) > 3 else "")
            found.setdefault(tagged, []).append(f"{package} ({shown})")
    return found


def split_error(sha, split):
    lines = [f"  tagged at {commit[:12]}: " + "; ".join(names) for commit, names in split.items()]
    hint = " or ".join(f"--commit {commit[:12]}" for commit in split)
    return (f"{sha[:12]} changes packages already tagged under the same version on other commits:\n"
            + "\n".join(lines) + f"\nRelease from that commit ({hint}), or bump those packages first.")


def tag_message(subject, release, sha, carried=None):
    carry = f"Carried-from: {carried}\n" if carried else ""
    return f"{subject}\n\nRelease: {release.name}\nCommit: {sha}\n{carry}"


def trailers(tag_name):
    text = git("for-each-ref", f"refs/tags/{tag_name}", "--format=%(contents)")
    return dict(re.findall(r"(?m)^(Release|Commit|Carried-from): (\S+)$", text))


# ---------------------------------------------------------------------------
# The gate (CI)


def gate(tag_name, remote="origin", status=published_on, output=None, verify_only=False,
         channel_status=channel_state):
    """Everything a release run must hold before building, from the checked-out
    tag. Returns the outputs written to GITHUB_OUTPUT. A published package
    whose release's derived channels (Homebrew, Chocolatey) are not done is
    selected for those channels only: `channel_status(package, channel,
    commit)` reads their state."""
    ref = f"refs/tags/{tag_name}"
    if git("cat-file", "-t", ref) != "tag":
        raise RuntimeError(f"{tag_name} must be an annotated tag (release.py tag makes them)")
    sha = git("rev-parse", "--verify", f"{ref}^{{commit}}")
    read = files_at(sha)
    if errors := check(read):
        raise RuntimeError(f"{CONFIG} at {sha[:12]} disagrees with the repository:\n  " + "\n  ".join(errors))
    release = load(read)
    if tag_name != release.tag:
        raise RuntimeError(f"{tag_name} is not this commit's release tag ({release.tag}); "
                           "a release run starts only from its release tag")
    git("fetch", "--quiet", remote, release.branch)
    if subprocess.run(["git", "merge-base", "--is-ancestor", sha, f"{remote}/{release.branch}"],
                      cwd=root()).returncode:
        raise RuntimeError(f"{tag_name} points at {sha[:12]}, which is not on {release.branch}: "
                           "release tags go on the default branch after the release PR merges")
    recorded = trailers(tag_name)
    if recorded.get("Commit") != sha or recorded.get("Release") != release.name:
        raise RuntimeError(f"{tag_name} must record `Release: {release.name}` and `Commit: {sha}` "
                           "in its message (release.py tag writes them)")
    existing = remote_tags(remote)
    have_commits(existing, remote)
    # A release carried from an older commit (`tag --commit`, after the run
    # there stopped): its published packages keep their records there, and
    # their channels are finished here. The split check below proves every
    # package tagged there ships the same files here.
    carried = recorded.get("Carried-from")
    if carried and subprocess.run(["git", "merge-base", "--is-ancestor", carried, sha], cwd=root()).returncode:
        raise RuntimeError(f"{tag_name} is carried from {carried[:12]}, which is not an ancestor of {sha[:12]}")
    unpublished = [p for p in release.packages if not status(p)]
    if foreign := not_its_own(release, existing, sha, remote, unpublished):
        raise RuntimeError(foreign_error(foreign, existing))
    if verify_only:
        return verify_selection(tag_name, release, sha, existing, status, output)
    if split := split_from(release, existing, sha, lambda package, tagged: True):
        raise RuntimeError(split_error(sha, split))
    due, channels = [], {}
    for package in release.packages:
        if not status(package):
            print(f"{package}: not yet published; selected", flush=True)
            due.append(package)
            channels[package] = channels_of(package)
            continue
        pending, ended = {}, {}
        if existing.get(package.tag) in (sha, carried or sha):
            pending = pending_channels(package, lambda p, c: channel_status(p, c, sha), ended)
        for channel, state in ended.items():
            print(f"{package}: {channel} is {TERMINAL[state]}; not selected for it", flush=True)
        if pending:
            print(f"{package}: already published; selected for "
                  + ", ".join(f"{c} ({state})" for c, state in pending.items()), flush=True)
            due.append(package)
            channels[package] = list(pending)
        else:
            print(f"{package}: already published; not selected", flush=True)
    if not due:
        raise RuntimeError(f"{tag_name}: every package of release {release.name} is already published")
    untagged = [f"{p.tag} ({'missing' if p.tag not in existing else 'at ' + existing[p.tag][:12]})"
                for p in due if existing.get(p.tag) != sha
                and not (carried and existing.get(p.tag) == carried and status(p))]
    if untagged:
        raise RuntimeError(f"each selected package's tag must be on {sha[:12]}: {', '.join(untagged)}. "
                           "release.py tag pushes them.")
    if plain := lightweight(remote, [p.tag for p in due]):
        raise RuntimeError(f"record tags must be annotated: {', '.join(sorted(plain))}")
    outputs = gate_outputs(sha, release, due, False, output, channels)
    print(f"{tag_name} -> {sha} (release {release.name}): publishing "
          + ", ".join(f"{p}: {', '.join(channels[p])}" if channels[p] != channels_of(p) else str(p)
                      for p in due), flush=True)
    return outputs


def gate_outputs(sha, release, chosen, verify_only, output=None, channels=None):
    """The gate's outputs. `channels` maps each chosen package to the channels
    due for it (default: all of them); the selection carries them, and each
    registry's or channel's flag is true when a chosen package has it due."""
    channels = channels or {p: channels_of(p) for p in chosen}
    outputs = {
        "sha": sha,
        "release": release.name,
        "selection": json.dumps([{"name": p.name, "registry": p.registry, "version": p.version,
                                  "manifest": p.manifest, "tag": p.tag, "slug": p.slug,
                                  "channels": channels[p],
                                  **({"open-vsx": True} if p.open_vsx is True else {})} for p in chosen]),
        "verify-only": str(verify_only).lower(),
    }
    for registry in REGISTRIES:
        outputs[registry.replace(".", "-")] = str(any(p.registry == registry and registry in channels[p]
                                                      for p in chosen)).lower()
    # Channels made from a GitHub release: whether a chosen package has one due.
    for channel in CHANNEL_KEYS:
        outputs[channel] = str(any(channel in channels[p] for p in chosen)).lower()
    target = output or os.environ.get("GITHUB_OUTPUT")
    if target:
        with open(target, "a", encoding="utf-8") as handle:
            for key, value in outputs.items():
                handle.write(f"{key}={value}\n")
    return outputs


def verify_selection(tag_name, release, sha, existing, status, output):
    """A verify-only run: the packages this release tagged on `sha`, every
    one already published. Builds and uploads nothing; the publish jobs only
    verify. It cannot finish a partial upload: run `release.py tag` for that."""
    mine = [p for p in release.packages if existing.get(p.tag) == sha]
    if not mine:
        raise RuntimeError(f"{tag_name}: no package of release {release.name} is tagged on {sha[:12]}")
    if missing := [str(p) for p in mine if not status(p)]:
        raise RuntimeError(f"a verify-only run checks a finished upload, but these are not published: "
                           f"{', '.join(missing)}. Run `release.py tag` again to publish them.")
    print(f"{tag_name} -> {sha} (release {release.name}): verifying " + ", ".join(str(p) for p in mine),
          flush=True)
    return gate_outputs(sha, release, mine, True, output)


def selected(registry, selection):
    """The packages of `registry` in a gate's selection (JSON), in order. The
    selection carries each package's rendered tag, which serves as its format.
    A package selected only for the channels made from its release (its own
    upload is done) is left out."""
    return [Package(s["name"], s["registry"], s["manifest"], s["version"], s.get("tag", "{name}-v{version}"),
                    open_vsx=s.get("open-vsx", False))
            for s in json.loads(selection) if s["registry"] == registry and due_on(s, registry)]


def due_on(entry, channel):
    """Whether a selection entry has `channel` due: one of its `channels`, or,
    in a selection from before channels were selected, any channel."""
    return channel in entry.get("channels", [channel])


def crate_exists(name):
    """Whether crates.io has the crate at all (any version)."""
    return http_status(f"https://crates.io/api/v1/crates/{quote(name)}")[0] == 200


def preflight(registry, selection, status=published_on, exists=crate_exists, output=None, ovsx_token=False,
              ready=None):
    """Refuse, just before uploading, any selected version already published:
    another run may have published it since the gate. For crates.io, also
    say which selected crates are new (their first version needs a token,
    since Trusted Publishing needs the crate to exist): writes `new_crates`
    (JSON), `new_crate` and `existing_crate` to GITHUB_OUTPUT, after `ready`
    (crates_io_readiness, for the selected names) finds nothing that would
    stop `cargo publish`. For vscode, writes `uploads`: which of the two
    registries each extension still lacks."""
    chosen = selected(registry, selection)
    if out := [str(p) for p in chosen if status(p)]:
        raise RuntimeError(f"already on {registry}: {', '.join(out)}; a published version is permanent")
    if registry == "crates.io" and ready and chosen:
        errors, warnings = ready({p.name for p in chosen})
        for warning in warnings:
            print(f"warning: {warning}", flush=True)
        if errors:
            raise RuntimeError("not ready for crates.io:\n  " + "\n  ".join(errors))
    print(f"to publish on {registry}: " + (", ".join(str(p) for p in chosen) or "nothing"), flush=True)
    if registry == "vscode":
        uploads = vscode_uploads(chosen, ovsx_token)
        target = output or os.environ.get("GITHUB_OUTPUT")
        if target:
            with open(target, "a", encoding="utf-8") as handle:
                handle.write(f"uploads={json.dumps(uploads)}\n")
    if registry == "crates.io":
        new = [p.name for p in chosen if not exists(p.name)]
        outputs = {"new_crates": json.dumps(new), "new_crate": str(bool(new)).lower(),
                   "existing_crate": str(len(new) < len(chosen)).lower()}
        target = output or os.environ.get("GITHUB_OUTPUT")
        if target:
            with open(target, "a", encoding="utf-8") as handle:
                for key, value in outputs.items():
                    handle.write(f"{key}={value}\n")
        if new:
            print("first versions (published with the new-crate token): " + ", ".join(new), flush=True)
    return chosen


def vscode_uploads(chosen, ovsx_token, marketplace=on_marketplace, open_vsx=on_open_vsx):
    """[{name, version, marketplace, open-vsx}]: whether each extension is
    still to be uploaded to each registry. A registry that already has the
    version is skipped, so a re-run uploads only what is missing. An Open VSX
    upload needs its token."""
    uploads = []
    for package in chosen:
        upload = {"name": package.name, "version": package.version, "marketplace": not marketplace(package),
                  "open-vsx": package.open_vsx is True and not open_vsx(package)}
        for registry, label in (("marketplace", "the Marketplace"), ("open-vsx", "Open VSX")):
            if not upload[registry] and (registry == "marketplace" or package.open_vsx is True):
                print(f"{package}: already on {label}; not uploaded there again", flush=True)
        uploads.append(upload)
    missing = [u["name"] for u in uploads if u["open-vsx"]]
    if missing and not ovsx_token:
        raise RuntimeError(f"{', '.join(missing)}: {CONFIG} says open-vsx: true, but no Open VSX token was "
                           "given (the ovsx-token input, from the OVSX_PAT secret)")
    return uploads


def publish_groups(chosen, new):
    """[(credential, [crates])]: consecutive runs of `chosen`, in order, that
    share a credential ("trusted" for crates already on crates.io, "new" for
    first versions). Order is kept, so each crate follows what it depends on."""
    groups = []
    for package in chosen:
        credential = "new" if package.name in new else "trusted"
        if groups and groups[-1][0] == credential:
            groups[-1][1].append(package.name)
        else:
            groups.append((credential, [package.name]))
    return groups


# crates.io limits how many new crates one account publishes: a burst, then
# one every few minutes. Its 429 says when to try again.
RATE_LIMITED = re.compile(r"429|too many new crates|try again after", re.I)
RETRY_AFTER = re.compile(r"try again after ([A-Z][a-z]{2}, \d{1,2} [A-Z][a-z]{2} \d{4} \d{2}:\d{2}:\d{2} GMT)")
NEW_CRATE_WAIT = 600


def run_capturing(command, env=None):
    """`run`, also keeping what the command printed: a failure's
    CalledProcessError carries it as `output`."""
    print(f"$ {' '.join(command)}", flush=True)
    result = subprocess.run(command, env={**os.environ, **(env or {})}, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    print(result.stdout, end="", flush=True)
    if result.returncode:
        raise subprocess.CalledProcessError(result.returncode, command, output=result.stdout)


def rate_limit_wait(output, now=None):
    """Seconds to wait before publishing another new crate, from crates.io's
    429 message, or None if `output` is not a rate limit."""
    if not RATE_LIMITED.search(output or ""):
        return None
    if match := RETRY_AFTER.search(output):
        from email.utils import parsedate_to_datetime
        at = parsedate_to_datetime(match[1]).timestamp()
        return max(5, min(3600, at - (now or time.time()) + 5))
    return NEW_CRATE_WAIT


def publish_new_crate(crate, token, runner, sleep=time.sleep, tries=30):
    """`cargo publish` one new crate, waiting out crates.io's new-crate rate
    limit as often as it takes (a first release of many crates hits it)."""
    for attempt in range(1, tries + 1):
        try:
            runner(["cargo", "publish", "--locked", "-p", crate], env={"CARGO_REGISTRY_TOKEN": token})
            return
        except subprocess.CalledProcessError as error:
            wait = rate_limit_wait(error.output)
            if wait is None or attempt == tries:
                raise
            print(f"crates.io rate-limits new crates: {crate} waits {int(wait)}s", flush=True)
            sleep(wait)


def publish_crates(selection, new_crates, trusted_token, new_token, runner=None, sleep=time.sleep):
    """Publish the selected crates: one `cargo publish --dry-run` for all of
    them, then one `cargo publish` per run of crates already on crates.io,
    and one per new crate (each waiting out the new-crate rate limit).
    Refuses before uploading anything if a group's token is missing."""
    upload = runner or run_capturing
    runner = runner or run
    chosen = selected("crates.io", selection)
    new = set(json.loads(new_crates or "[]"))
    groups = publish_groups(chosen, new)
    tokens = {"trusted": trusted_token, "new": new_token}
    if missing := [c for c, _ in groups if not tokens[c]]:
        need = {"trusted": "the Trusted Publishing token (rust-lang/crates-io-auth-action)",
                "new": "the new-crate token (the environment's CARGO_REGISTRY_TOKEN secret)"}
        raise RuntimeError("cannot publish: missing " + " and ".join(need[c] for c in dict.fromkeys(missing)))
    if not chosen:
        print("nothing to publish on crates.io", flush=True)
        return groups
    every = [arg for p in chosen for arg in ("-p", p.name)]
    runner(["cargo", "publish", "--dry-run", "--locked", *every], env={"CARGO_REGISTRY_TOKEN": ""})
    for credential, crates in groups:
        if credential == "new":
            for crate in crates:
                publish_new_crate(crate, tokens["new"], upload, sleep)
        else:
            runner(["cargo", "publish", "--locked", *[a for c in crates for a in ("-p", c)]],
                   env={"CARGO_REGISTRY_TOKEN": tokens[credential]})
    return groups


# PyPI uploads with Trusted Publishing, in the publish-pypi composite action
# itself: pypa/gh-action-pypi-publish runs a Docker image named after the
# calling action's repository and ref, which a composite action does not have
# (it pulled the release's own repository instead, and was denied). This is
# PyPI's documented manual exchange (docs.pypi.org/trusted-publishers/
# using-a-publisher/), then twine, with PEP 740 attestations from
# pypi-attestations, both from publish-pypi/requirements.txt.
PYPI = "https://pypi.org"
UPLOAD_URLS = {"https://pypi.org": "https://upload.pypi.org/legacy/",
               "https://test.pypi.org": "https://test.pypi.org/legacy/"}
CLAIMS = ("sub", "repository", "repository_owner", "repository_owner_id", "workflow_ref", "job_workflow_ref",
          "ref", "environment")
NO_ID_TOKEN = ("GitHub offers this job no OIDC token (ACTIONS_ID_TOKEN_REQUEST_URL is not set): give the "
               "publish-pypi job `permissions: id-token: write`. A pull request from a fork never gets one.")


def http_answer(url, data=None, headers=None, tries=3, sleep=time.sleep):
    """(status, body) of a request, an HTTP error's included (its body says
    why); tried again only when nothing answers."""
    request = Request(url, data=data, headers={"User-Agent": USER_AGENT, **(headers or {})})
    for attempt in range(tries):
        try:
            with urlopen(request, timeout=30) as response:
                return response.status, response.read()
        except HTTPError as error:
            return error.code, error.read()
        except URLError:
            if attempt + 1 < tries:
                sleep(2 ** attempt)
    raise RuntimeError(f"{url.split('?')[0]}: no answer; try again")


def token_claims(jwt):
    """The claims of an OIDC token, as lines for an error message (they say
    what PyPI compared with the trusted publisher)."""
    try:
        payload = jwt.split(".")[1]
        claims = json.loads(base64.urlsafe_b64decode(payload + "=" * (-len(payload) % 4)))
    except (IndexError, ValueError):
        return ["  (the token's claims could not be read)"]
    return [f"  {name}: {claims.get(name, 'MISSING')}" for name in CLAIMS]


def pypi_token(index=PYPI, env=None, fetch=None):
    """A short-lived PyPI API token for this job, by Trusted Publishing: the
    index's OIDC audience, GitHub's OIDC token for it, and the index's
    mint-token exchange. The token is masked in the job's log before it is
    returned."""
    env = os.environ if env is None else env
    fetch = fetch or http_answer
    status, body = fetch(f"{index}/_/oidc/audience")
    if status in (403, 404):
        raise RuntimeError(f"{index} " + ("has Trusted Publishing disabled" if status == 403 else
                                          "does not offer Trusted Publishing") + f" ({status} from /_/oidc/audience)")
    try:
        audience = json.loads(body)["audience"] if status == 200 else None
    except (ValueError, KeyError, TypeError):
        audience = None
    if not audience:
        raise RuntimeError(f"{index}/_/oidc/audience answered {status} without an audience; wait a few minutes "
                           "and try again (https://status.python.org/)")
    request_url, request_token = env.get("ACTIONS_ID_TOKEN_REQUEST_URL"), env.get("ACTIONS_ID_TOKEN_REQUEST_TOKEN")
    if not request_url or not request_token:
        raise RuntimeError(NO_ID_TOKEN)
    status, body = fetch(f"{request_url}{'&' if '?' in request_url else '?'}audience={quote(audience)}",
                         headers={"Authorization": f"bearer {request_token}"})
    try:
        oidc = json.loads(body)["value"] if status == 200 else None
    except (ValueError, KeyError, TypeError):
        oidc = None
    if not oidc:
        raise RuntimeError(f"GitHub refused an OIDC token for audience {audience!r} ({status}); the job needs "
                           "`permissions: id-token: write`")
    status, body = fetch(f"{index}/_/oidc/mint-token", data=json.dumps({"token": oidc}).encode(),
                         headers={"Content-Type": "application/json"})
    try:
        answer = json.loads(body)
    except ValueError:
        raise RuntimeError(f"{index}/_/oidc/mint-token answered an unexpected {status}; wait a few minutes and "
                           "try again (https://status.python.org/)") from None
    if status != 200:
        errors = answer.get("errors") if isinstance(answer, dict) else None
        reasons = [f"  {e.get('code', '?')}: {e.get('description', '')}" for e in errors or [] if isinstance(e, dict)]
        raise RuntimeError("\n".join([
            f"{index} refused the Trusted Publishing exchange ({status}):",
            *(reasons or [f"  {body.decode('utf-8', 'replace')[:500]}"]),
            "The publisher on PyPI must match this job's token (owner, repository, workflow file, environment):",
            *token_claims(oidc),
            "See https://docs.pypi.org/trusted-publishers/troubleshooting/"]))
    token = answer.get("token") if isinstance(answer, dict) else None
    if not token:
        raise RuntimeError(f"{index}/_/oidc/mint-token answered without a token; wait a few minutes and try again")
    print(f"::add-mask::{token}", flush=True)
    return token


def dist_hashes(path):
    """`print-hash`: the digests PyPI shows for a file."""
    data = Path(path).read_bytes()
    return [f"{Path(path).name}", f"  sha256: {hashlib.sha256(data).hexdigest()}",
            f"  md5: {hashlib.md5(data).hexdigest()}",  # noqa: S324 (a digest PyPI shows, not security)
            f"  blake2_256: {hashlib.blake2b(data, digest_size=32).hexdigest()}"]


def pypi_upload(directory, index=PYPI, attestations=True, env=None, fetch=None, runner=None, python=None):
    """Upload every wheel and sdist in `directory` to `index` with Trusted
    Publishing: `twine check`, a minted token (pypi_token), PEP 740
    attestations (`pypi-attestations sign`, with the job's OIDC identity;
    PyPI and TestPyPI only), each file's digests, then `twine upload
    --attestations`. Not --skip-existing: preflight refused anything already
    published. Returns the files uploaded."""
    runner = runner or run
    python = python or sys.executable
    dists = sorted(p for p in Path(directory).iterdir() if p.name.endswith((".whl", ".tar.gz")))
    if not dists:
        raise RuntimeError(f"no wheels or sdists in {directory}")
    if index not in UPLOAD_URLS:
        raise RuntimeError(f"{index}: rab uploads to {' or '.join(UPLOAD_URLS)}")
    runner([python, "-m", "twine", "check", *map(str, dists)])
    token = pypi_token(index, env, fetch)
    files = list(dists)
    if attestations:
        if signed := [d.name for d in dists if Path(f"{d}.publish.attestation").exists()]:
            raise RuntimeError(f"already attested, from an earlier step: {', '.join(signed)}")
        print("::notice::Signing PEP 740 attestations with this job's identity (Sigstore)", flush=True)
        runner([python, "-m", "pypi_attestations", "sign", *map(str, dists)])
        files = [f for d in dists for f in (d, Path(f"{d}.publish.attestation"))]
    for dist in dists:
        print("\n".join(dist_hashes(dist)), flush=True)
    runner([python, "-m", "twine", "upload", "--verbose", "--disable-progress-bar", "--non-interactive",
            *(["--attestations"] if attestations else []), *map(str, files)],
           env={"TWINE_USERNAME": "__token__", "TWINE_PASSWORD": token, "TWINE_REPOSITORY_URL": UPLOAD_URLS[index]})
    return files


def verify(registry, selection, status=published_on, timeout=900, sleep=time.sleep):
    """Wait until every selected package of `registry` is on it."""
    chosen = selected(registry, selection)
    deadline = time.monotonic() + timeout
    while missing := [p for p in chosen if not status(p)]:
        if time.monotonic() > deadline:
            raise RuntimeError(f"not on {registry} after {timeout // 60} minutes: "
                               + ", ".join(str(p) for p in missing))
        sleep(20)
    print(f"on {registry}: " + (", ".join(str(p) for p in chosen) or "nothing selected"), flush=True)


def has_binary(manifest, read=None):
    """Whether a Cargo package builds a binary: a [[bin]] table, or the
    default src/main.rs beside its manifest."""
    read = read or files_on_disk()
    if tomllib.loads(read(manifest)).get("bin"):
        return True
    try:
        read(str(PurePosixPath(manifest).parent / "src" / "main.rs"))
        return True
    except (FileNotFoundError, subprocess.CalledProcessError):
        return False


def consume(registry, selection, runner=None, read=None, tries=10, sleep=time.sleep):
    """Use each selected package as a stranger would, from its registry, in a
    fresh temporary directory with no registry credentials: crates.io installs
    a crate with a binary at its exact version (`cargo install --locked`) and
    checks that a new crate builds against a library; PyPI installs the version
    into a new virtualenv; npm resolves it. A registry's index can lag behind
    its API, so each attempt is retried."""
    runner = runner or run
    chosen = selected(registry, selection)
    clean = {"CARGO_REGISTRY_TOKEN": "", "NODE_AUTH_TOKEN": "", "PYPI_API_TOKEN": ""}

    def attempt(step, describe):
        for n in range(tries):
            try:
                step()
                return
            except subprocess.CalledProcessError:
                if n == tries - 1:
                    raise RuntimeError(f"{describe} failed {tries} times") from None
                sleep(30)

    for package in chosen:
        with tempfile.TemporaryDirectory(prefix="rab-consume-") as scratch:
            here = Path(scratch)
            if registry == "crates.io" and has_binary(package.manifest, read):
                attempt(lambda: runner(["cargo", "install", package.name, "--version", f"={package.version}",
                                        "--locked", "--root", str(here / "root")], cwd=scratch, env=clean),
                        f"installing {package}")
            elif registry == "crates.io":
                runner(["cargo", "new", "--quiet", "--lib", "consumer"], cwd=scratch, env=clean)
                consumer = str(here / "consumer")
                attempt(lambda: runner(["cargo", "add", f"{package.name}@={package.version}"], cwd=consumer,
                                       env=clean), f"adding {package}")
                runner(["cargo", "check", "--quiet"], cwd=consumer, env=clean)
            elif registry == "pypi":
                runner([sys.executable, "-m", "venv", str(here / "venv")], env=clean)
                python = here / "venv" / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
                attempt(lambda: runner([str(python), "-m", "pip", "install", "--quiet", "--no-cache-dir",
                                        f"{package.name}=={package.version}"], env=clean),
                        f"installing {package}")
            elif registry == "npm":
                attempt(lambda: runner(["npm", "view", f"{package.name}@{package.version}", "version"],
                                       cwd=scratch, env=clean), f"resolving {package}")
            else:
                continue  # github, vscode: `verify` has already seen the files
            print(f"used   {package} as a consumer would", flush=True)
    return chosen


# ---------------------------------------------------------------------------
# The release record: one JSON file per run, for coordinators

# Its schema, versioned: `schema_version` changes only when a field is removed,
# renamed or changes meaning; new fields may appear without it, so readers
# ignore what they do not know. docs/release-record.schema.json is this, as
# `release.py record --schema` prints it (a test keeps them equal).
RECORD_VERSION = 1
OUTCOMES = ("published", "already-published", "failed", "skipped", "unknown")
RESULTS = ("complete", "partial", "nothing-published", "unknown")
JOB_RESULTS = ("success", "failure", "cancelled", "skipped")
# The release.yml job that publishes each registry, and those that make a
# github package's channels.
PUBLISH_JOBS = {"github": "publish-github", "crates.io": "publish-crates", "pypi": "publish-pypi",
                "npm": "publish-npm", "vscode": "publish-vscode"}
CHANNEL_JOBS = {"homebrew": "publish-homebrew", "chocolatey": "publish-chocolatey"}
RECORD_SCHEMA = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "$id": "https://buchochelliq-labs.github.io/release-asset-bundle/release-record.schema.json",
    "title": "rab release record",
    "description": "What one release run set out to publish, and what came of it.",
    "type": "object",
    "required": ["schema_version", "repository", "release", "tag", "commit", "verify_only", "run",
                 "result", "jobs", "packages"],
    "properties": {
        "schema_version": {"const": RECORD_VERSION},
        "repository": {"type": "string", "description": "owner/name"},
        "release": {"type": ["string", "null"],
                    "description": "the release's name; null if rab.yml could not be read"},
        "tag": {"type": "string", "description": "the release tag the run was for"},
        "commit": {"type": ["string", "null"], "pattern": "^[0-9a-f]{40}$",
                   "description": "the tagged commit; null if the tag could not be resolved"},
        "verify_only": {"type": "boolean"},
        "run": {
            "type": "object",
            "required": ["id", "attempt", "url"],
            "properties": {
                "id": {"type": ["integer", "null"]},
                "attempt": {"type": ["integer", "null"]},
                "url": {"type": ["string", "null"]},
            },
        },
        "result": {"enum": list(RESULTS),
                   "description": "complete: every selected package is on its registry, its publish "
                                  "job and the jobs of the channels due for it succeeded; partial: this run published some of them; "
                                  "nothing-published: this run published none; unknown: a registry did "
                                  "not answer"},
        "jobs": {"type": "object", "description": "the result of each job the record job needs",
                 "additionalProperties": {"enum": list(JOB_RESULTS)}},
        "packages": {
            "type": "array",
            "description": "every package of rab.yml at the tagged commit, in its order",
            "items": {
                "type": "object",
                "required": ["name", "registry", "version", "tag", "selected", "outcome", "job", "url",
                             "files"],
                "properties": {
                    "name": {"type": "string"},
                    "registry": {"enum": list(REGISTRIES)},
                    "version": {"type": "string"},
                    "tag": {"type": "string", "description": "its record tag"},
                    "selected": {"type": "boolean", "description": "whether the gate selected it"},
                    "outcome": {"enum": list(OUTCOMES)},
                    "job": {"enum": [*JOB_RESULTS, None],
                            "description": "its publish job's result; null when not selected, or "
                                           "selected only to finish its channels"},
                    "url": {"type": ["string", "null"],
                            "description": "where its registry serves this version; null when it does not"},
                    "files": {
                        "type": "array",
                        "description": "the files this run built for it, from the build artifacts",
                        "items": {
                            "type": "object",
                            "required": ["name", "sha256", "size"],
                            "properties": {
                                "name": {"type": "string"},
                                "sha256": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
                                "size": {"type": "integer", "minimum": 0},
                            },
                        },
                    },
                    "open_vsx_url": {"type": ["string", "null"],
                                     "description": "a vscode package with open-vsx: true: where Open VSX "
                                                    "serves this version; null when it does not"},
                    "channels": {"type": "object",
                                 "description": "a selected github package's homebrew and chocolatey "
                                                "jobs, those due for it in this run: their results",
                                 "additionalProperties": {"enum": list(JOB_RESULTS)}},
                },
            },
        },
    },
}
_JSON_TYPES = {"object": dict, "array": list, "string": str, "boolean": bool, "null": type(None)}


def _is_type(value, kind):
    if kind == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    return isinstance(value, _JSON_TYPES[kind]) and (kind == "boolean" or not isinstance(value, bool))


def schema_errors(value, schema, where="record"):
    """What in `value` breaks `schema`, as messages: the JSON Schema keywords
    RECORD_SCHEMA uses (type, const, enum, pattern, minimum, required,
    properties, additionalProperties, items), so release.py needs no library."""
    kinds = schema["type"] if isinstance(schema.get("type"), list) else [schema["type"]] if "type" in schema else []
    if kinds and not any(_is_type(value, kind) for kind in kinds):
        return [f"{where}: {value!r} is not {' or '.join(kinds)}"]
    errors = []
    if "const" in schema and value != schema["const"]:
        errors.append(f"{where}: {value!r} is not {schema['const']!r}")
    if "enum" in schema and value not in schema["enum"]:
        errors.append(f"{where}: {value!r} is not one of {', '.join(map(str, schema['enum']))}")
    if "pattern" in schema and isinstance(value, str) and not re.search(schema["pattern"], value):
        errors.append(f"{where}: {value!r} does not match {schema['pattern']}")
    if "minimum" in schema and _is_type(value, "integer") and value < schema["minimum"]:
        errors.append(f"{where}: {value} is below {schema['minimum']}")
    if isinstance(value, dict):
        errors += [f"{where}: {key} is missing" for key in schema.get("required", []) if key not in value]
        for key, item in value.items():
            if key in schema.get("properties", {}):
                errors += schema_errors(item, schema["properties"][key], f"{where}.{key}")
            elif isinstance(schema.get("additionalProperties"), dict):
                errors += schema_errors(item, schema["additionalProperties"], f"{where}.{key}")
    if isinstance(value, list) and "items" in schema:
        for index, item in enumerate(value):
            errors += schema_errors(item, schema["items"], f"{where}[{index}]")
    return errors


def registry_url(package, repo):
    """The page where `package`'s registry serves its version."""
    name, version = package.name, package.version
    return {
        "github": f"https://github.com/{repo}/releases/tag/{quote(package.tag)}",
        "crates.io": f"https://crates.io/crates/{quote(name)}/{quote(version)}",
        "pypi": f"https://pypi.org/project/{quote(name)}/{quote(pep440(version))}/",
        "npm": f"https://www.npmjs.com/package/{quote(name, safe='@/')}/v/{quote(version)}",
        "vscode": f"https://marketplace.visualstudio.com/items?itemName={quote(name)}",
    }[package.registry]


def open_vsx_url(package):
    """The page where Open VSX serves an extension's version."""
    publisher, _, name = package.name.partition(".")
    return f"https://open-vsx.org/extension/{quote(publisher)}/{quote(name)}/{quote(package.version)}"


def built_files(dist, slug):
    """[{name, sha256, size}] of the files this run built for a package: every
    file in `<dist>/release--<slug>--*/` but the `.sha256` ones, each checked
    against its `.sha256` where the build wrote one (a github package's)."""
    pattern = re.sub(r"([*?\[])", r"[\1]", f"release--{slug}--") + "*/*"
    files = []
    for path in Path(dist).glob(pattern):
        if not path.is_file() or path.name.endswith(".sha256"):
            continue
        sha = hashlib.sha256(path.read_bytes()).hexdigest()
        sums = Path(f"{path}.sha256")
        if sums.exists() and parse_sums(sums.read_text(encoding="utf-8")).get(path.name) != sha:
            raise RuntimeError(f"{path}: its .sha256 does not match the file (SHA-256 {sha})")
        files.append({"name": path.name, "sha256": sha, "size": path.stat().st_size})
    return sorted(files, key=lambda f: (f["name"], f["sha256"]))


def job_results(needs):
    """{job: result} from a job's `toJSON(needs)` ({job: {result, outputs}})."""
    needs = json.loads(needs or "{}") if isinstance(needs, str) else needs
    return {job: value.get("result") if isinstance(value, dict) else value for job, value in needs.items()}


def run_info(repo):
    """The run this is, from the Actions environment (nulls outside it)."""
    ident, attempt = os.environ.get("GITHUB_RUN_ID", ""), os.environ.get("GITHUB_RUN_ATTEMPT", "")
    server = os.environ.get("GITHUB_SERVER_URL", "https://github.com")
    return {"id": int(ident) if ident.isdigit() else None,
            "attempt": int(attempt) if attempt.isdigit() else None,
            "url": f"{server}/{repo}/actions/runs/{ident}" if ident.isdigit() else None}


def record(tag_name, sha, selection, verify_only, needs, dist="dist", read=None, status=published_on,
           repo=None, run=None):
    """The release record of one run (RECORD_SCHEMA): the release, its commit,
    the run, its jobs' results, and every package of rab.yml with
    what came of it. The release workflow's last job writes it whatever
    happened before, so a coordinator can tell a run that published nothing
    from one that published part of the release. `needs` is that job's
    `toJSON(needs)`; `selection` and `sha` the gate's outputs (empty when
    the gate failed). A selected package whose publish job did not succeed
    is looked up on its registry: a job can fail after uploading. A package
    the gate selected only to finish the channels made from its release
    (its entry's `channels` leave out its registry) was already published:
    its record is those channel jobs' results."""
    jobs = job_results(needs)
    repo = repo or repository()
    gated = jobs.get("gate") == "success"
    chosen = {(s["registry"], s["name"]): s for s in json.loads(selection or "[]")} if gated else {}
    if not sha:
        try:
            sha = git("rev-parse", "--verify", f"refs/tags/{tag_name}^{{commit}}")
        except subprocess.CalledProcessError:
            sha = None
    try:
        release = load(read or files_at(sha)) if read or sha else None
    except (ValueError, RuntimeError, subprocess.CalledProcessError, FileNotFoundError) as error:
        print(f"cannot read {CONFIG} at {sha}: {error}", flush=True)
        release = None
    on_registry = "already-published" if verify_only else "published"
    packages, done, published_any = [], [], False
    for package in release.packages if release else ():
        selected = (package.registry, package.name) in chosen
        job, files, channels = None, [], {}
        if selected:
            entry = chosen[package.registry, package.name]
            # Its due channels made from a release (all of them, in a selection from before #20).
            channels = {channel: jobs.get(CHANNEL_JOBS[channel]) or "skipped"
                        for channel in entry.get("channels", channels_of(package)) if channel in CHANNEL_JOBS}
        if not selected:
            # A normal run's gate selects every package that is not yet published.
            outcome = "already-published" if gated and not verify_only else "skipped"
        elif not due_on(entry, package.registry):
            # Selected only to finish its channels: the gate saw it published.
            outcome = "already-published"
        else:
            name = PUBLISH_JOBS[package.registry]
            if name not in jobs:
                raise RuntimeError(f"the record job does not need {name}, which publishes {package}: "
                                   "add it to the job's `needs`")
            job = jobs[name]
            if job == "success":
                outcome = on_registry
            else:
                try:
                    there = status(package)
                except (RuntimeError, OSError, ValueError) as error:
                    print(f"{package}: cannot tell whether it is published: {error}", flush=True)
                    there = None
                outcome = ("unknown" if there is None else on_registry if there
                           else "skipped" if job == "skipped" else "failed")
            # Build artifacts are named by slug, not registry: a package that
            # builds nothing (a crate) must not take a same-named one's files.
            files = built_files(dist, package.slug) if package.artifacts else []
        if selected:
            # Done: its own upload (when due) and, outside a verify-only run
            # (which runs no channel job), every channel due for it.
            own = job is None or (outcome == on_registry and job == "success")
            done.append(own and (verify_only or all(r == "success" for r in channels.values())))
            published_any |= outcome == "published" or (
                not verify_only and any(r == "success" for r in channels.values()))
        entry = {"name": package.name, "registry": package.registry, "version": package.version,
                 "tag": package.tag, "selected": selected, "outcome": outcome, "job": job,
                 "url": registry_url(package, repo) if outcome in ("published", "already-published") else None,
                 "files": files}
        if package.registry == "vscode" and package.open_vsx is True:
            # Published means on both registries (published_on), so both pages serve it.
            entry["open_vsx_url"] = open_vsx_url(package) if entry["url"] else None
        if channels:
            entry["channels"] = channels
        packages.append(entry)
    mine = [p for p in packages if p["selected"]]
    if mine and all(done):
        result = "complete"
    elif published_any:
        result = "partial"
    elif any(p["outcome"] == "unknown" for p in mine):
        result = "unknown"
    else:
        result = "nothing-published"
    document = {"schema_version": RECORD_VERSION, "repository": repo,
                "release": release.name if release else None, "tag": tag_name, "commit": sha or None,
                "verify_only": bool(verify_only), "run": run or run_info(repo), "result": result,
                "jobs": jobs, "packages": packages}
    if errors := schema_errors(document, RECORD_SCHEMA):
        raise RuntimeError("the release record breaks its schema:\n  " + "\n  ".join(errors))
    return document


def record_lines(document):
    """The record for a person: one line for the run, one per package."""
    lines = [f"release {document['release']} ({document['tag']}): {document['result']}"]
    for package in document["packages"]:
        job = f" (publish job: {package['job']})" if package["job"] else ""
        if package.get("channels"):
            job += " (" + ", ".join(f"{c}: {r}" for c, r in package["channels"].items()) + ")"
        lines.append(f"  {package['name']} {package['version']} on {package['registry']}: "
                     f"{package['outcome']}{job}")
    return lines


# ---------------------------------------------------------------------------
# crates.io readiness: what would stop `cargo publish` after the tag, found
# by `check` (and again by `preflight --registry crates.io`) before it.
# Manifests are read with `cargo metadata`, so workspace inheritance and
# renamed dependencies mean what cargo says they mean.

OFFLINE = "RAB_OFFLINE"
OLD_OFFLINE = "RELEASE_KIT_OFFLINE"  # release-kit 1.x's name: still read, with a warning
LIBRARY_KINDS = {"lib", "rlib", "dylib", "proc-macro"}
# include_str!("..."), include_bytes!("...") and include!("..."), relative to
# the file, or concat!(env!("CARGO_MANIFEST_DIR"), "/..."), relative to the crate.
EMBED = re.compile(r'\binclude(?:_str|_bytes)?!\s*\(\s*(concat!\s*\(\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*)?'
                   r'"([^"]+)"')
# Packaged files that `cargo publish` does not build: their embeds cannot fail it.
NOT_BUILT = ("tests/", "benches/", "examples/")
# Nor does it build test code: an item under #[cfg(test)] or #[test].
TEST_ITEM = re.compile(r"#\[\s*(?:test\s*\]|cfg\s*\(\s*(?:all\s*\(\s*)?test\b)")


def offline():
    """Whether checks that ask crates.io are skipped (RAB_OFFLINE=1; release-kit
    1.x's RELEASE_KIT_OFFLINE is read too, with a warning, when RAB_OFFLINE is unset)."""
    value = os.environ.get(OFFLINE)
    if value is None and (value := os.environ.get(OLD_OFFLINE)) is not None:
        warn_once(f"{OLD_OFFLINE} is release-kit 1.x's name: set {OFFLINE} instead (the old name is read "
                  "until rab 3.0.0)")
    return (value or "").strip().lower() in {"1", "true", "yes"}


_last_api_call = [0.0]


def polite_fetch(url):
    """http_status, at most one crates.io API request a second (its data
    access policy); the sparse index is a CDN and needs no spacing."""
    if url.startswith("https://crates.io/api/"):
        time.sleep(max(0.0, _last_api_call[0] + 1 - time.monotonic()))
        _last_api_call[0] = time.monotonic()
    return http_status(url)


def cargo_run(args, cwd):
    return subprocess.run(["cargo", *args], cwd=cwd, text=True, encoding="utf-8", capture_output=True)


def cargo_failure(result):
    lines = [line for line in (result.stderr or "").splitlines() if line.strip()]
    errors = [line for line in lines if line.startswith("error")]
    return (errors[0] if errors else lines[-1] if lines else f"exit {result.returncode}").strip()


def index_url(name):
    """The crate's file in crates.io's sparse index: every version, one JSON
    object per line."""
    name = name.lower()
    prefix = {1: "1", 2: "2", 3: f"3/{name[:1]}"}.get(len(name), f"{name[:2]}/{name[2:4]}")
    return f"https://index.crates.io/{prefix}/{quote(name)}"


def crate_versions(name, fetch):
    """The versions of `name` on crates.io that are not yanked, or None if
    there is no such crate."""
    status, body = fetch(index_url(name))
    if status == 404:
        return None
    entries = [json.loads(line) for line in body.decode("utf-8").splitlines() if line.strip()]
    return [e["vers"] for e in entries if not e.get("yanked") and e.get("name", name).lower() == name.lower()]


def _semver(text):
    """(major, minor, patch, pre) from a version, or a partial one (missing
    parts are None); pre is a tuple of identifiers."""
    match = re.fullmatch(r"(\d+|[*xX])(?:\.(\d+|[*xX]))?(?:\.(\d+|[*xX]))?(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?",
                         text.strip())
    if not match:
        raise ValueError(f"not a version: {text!r}")
    parts = [None if p is None or p in "*xX" else int(p) for p in match.groups()[:3]]
    pre = tuple(match[4].split(".")) if match[4] else ()
    return (*parts, pre)


def _order(major, minor, patch, pre):
    """A sort key in SemVer precedence: a pre-release sorts before its release."""
    ids = tuple((0, int(i), "") if i.isdigit() else (1, 0, i) for i in pre)
    return (major, minor, patch, (0, ids) if pre else (1, ()))


def _comparator(text):
    """One comparator of a Cargo version requirement: its bounds (low,
    low_inclusive, high, high_inclusive) over `_order` keys (None for
    unbounded), and the (major, minor, patch) of the pre-release it names."""
    match = re.fullmatch(r"\s*(\^|~|=|>=|<=|>|<)?\s*(.+?)\s*", text)
    op, (major, minor, patch, pre) = match[1] or "^", _semver(match[2])
    if re.search(r"[*xX]", match[2]):
        op = "="   # 1.*, 1.2.x: like =1, =1.2
    if major is None:
        return (None, True, None, False), None
    low = _order(major, minor or 0, patch or 0, pre)
    named = (major, minor, patch) if pre else None

    def up(*version):
        return _order(*version, ())

    # The first version past a partial one (1 -> 2.0.0, 1.2 -> 1.3.0).
    past = up(major + 1, 0, 0) if minor is None else up(major, minor + 1, 0) if patch is None else None
    if op == "^":
        if past is None:
            past = up(major + 1, 0, 0) if major else up(0, minor + 1, 0) if minor else up(0, 0, patch + 1)
        elif minor is not None and major:
            past = up(major + 1, 0, 0)
        return (low, True, past, False), named
    if op == "~":
        return (low, True, past or up(major, minor + 1, 0), False), named
    if op == "=":
        return ((low, True, past, False) if past else (low, True, low, True)), named
    if op == ">=":
        return (low, True, None, False), named
    if op == ">":
        return ((past, True, None, False) if past else (low, False, None, False)), named
    if op == "<":
        return (None, True, low, False), named
    return ((None, True, past, False) if past else (None, True, low, True)), named   # <=


def requirement_matches(requirement, version):
    """Whether `version` satisfies a Cargo version requirement (`^1.2`,
    `~0.3.1`, `>=1, <2`, `=1.0.0`, `1.*`, ...). A pre-release matches only a
    requirement that names a pre-release of the same major.minor.patch, as
    in Cargo."""
    major, minor, patch, pre = _semver(version)
    key = _order(major, minor, patch, pre)
    allowed = not pre
    for text in requirement.split(","):
        (low, low_inclusive, high, high_inclusive), named = _comparator(text)
        allowed = allowed or named == (major, minor, patch)
        if low is not None and (key < low or (key == low and not low_inclusive)):
            return False
        if high is not None and (key > high or (key == high and not high_inclusive)):
            return False
    return allowed


def repository_of(url):
    """(host, owner, name) of a repository URL, lower-cased, or None."""
    match = re.match(r"^(?:[a-z+]+://)?(?:[^@/]+@)?([^/:]+)[/:]([^/]+)/([^/#?]+?)(?:\.git)?/?(?:[#?].*)?$",
                     (url or "").strip(), re.I)
    return tuple(part.lower() for part in match.groups()) if match else None


def owner_problem(name, repo, fetch):
    """Whether this repository can publish `name` on crates.io, judged from
    the public API: (None, None) when the name is free or ours, ("error",
    message) when it belongs to someone else, ("warning", message) when it
    cannot be told. The repository's owner (a GitHub user or organisation)
    is ours when crates.io lists that user, or a team of that organisation
    (github:<org>:<team>), among the crate's owners, or when the crate's
    `repository` is on GitHub under that owner (a crate an organisation
    member owns personally)."""
    status, body = fetch(f"https://crates.io/api/v1/crates/{quote(name)}")
    if status == 404:
        return None, None
    crate = json.loads(body).get("crate", {})
    if crate.get("name", name) != name:
        return "error", (f"{name}: crates.io has the crate {crate['name']}, and names that differ only in case, "
                         f"`-` or `_` are the same name; rename the package (e.g. {name}-cli, keeping the command "
                         f"with [[bin]] name = \"{name}\")")
    owner = repo.split("/")[0].lower() if repo else None
    declared = repository_of(crate.get("repository"))
    if owner and declared and declared[0] == "github.com" and declared[1] == owner:
        return None, None
    _, body = fetch(f"https://crates.io/api/v1/crates/{quote(name)}/owners")
    users = json.loads(body or b"{}").get("users", [])
    logins = ", ".join(u.get("login", "?") for u in users) or "nobody listed"
    if owner and any(u.get("login", "").lower() == owner or u.get("login", "").lower().startswith(f"github:{owner}:")
                     for u in users):
        return None, None
    if owner and declared and declared[0] == "github.com":
        return "error", (f"{name}: the name is taken on crates.io (owners: {logins}; repository "
                         f"{crate.get('repository')}), and {repo} cannot publish it. Rename the package "
                         f"(e.g. {name}-cli, keeping the command with [[bin]] name = \"{name}\"), or, if the crate "
                         f"is yours, have an owner add {owner} (cargo owner --add {owner}, or "
                         f"github:{owner}:<team> for an organisation)")
    return "warning", (f"{name}: crates.io's {name} is owned by {logins}"
                       + (f" (repository {crate['repository']})" if crate.get("repository") else "")
                       + f"; rab cannot tell whether {repo or 'this repository'} may publish it. Make sure "
                       "its Trusted Publisher names this repository, or that the token's account is an owner")


def without_tests(source):
    """Rust source without its test items (#[cfg(test)] or #[test], up to
    the end of the braced block that follows), which `cargo publish` does
    not compile. Braces are counted, not parsed: good enough for embeds."""
    kept, at = [], 0
    while match := TEST_ITEM.search(source, at):
        kept.append(source[at:match.start()])
        brace, semicolon = source.find("{", match.end()), source.find(";", match.end())
        if brace < 0 or 0 <= semicolon < brace:
            at = match.end()
            continue
        depth, at = 0, brace
        while at < len(source):
            depth += {"{": 1, "}": -1}.get(source[at], 0)
            at += 1
            if depth == 0:
                break
    return "".join(kept) + source[at:]


def embed_problems(name, crate_dir, packaged):
    """Files the crate's sources embed (include_str!, include_bytes!,
    include!) that its package does not carry: a package holds only its
    crate directory, so an embed from elsewhere fails `cargo publish`.
    `cargo package --list` prints paths with the platform's separator
    (`src\\main.rs` on Windows); they are compared as POSIX paths."""
    packaged = [file.replace("\\", "/") for file in packaged]
    problems, carried = [], set(packaged)
    for file in sorted(packaged):
        if not file.endswith(".rs") or file.startswith(NOT_BUILT):
            continue
        try:
            text = (crate_dir / file).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        for line in without_tests(text).splitlines():
            if line.lstrip().startswith("//"):
                continue
            for manifest_relative, literal in EMBED.findall(line):
                start = "" if manifest_relative else posixpath.dirname(file)
                resolved = posixpath.normpath(posixpath.join(start, literal.lstrip("/") if manifest_relative
                                                             else literal))
                if resolved == ".." or resolved.startswith("../"):
                    problems.append(f"{name}: {file} embeds {literal}, outside the crate; a package carries only "
                                    "its crate directory. Copy the file into the crate (and add a test that the "
                                    "copy matches the original)")
                elif resolved not in carried:
                    problems.append(f"{name}: {file} embeds {literal}, which the package does not carry; add it "
                                    "to `include` in Cargo.toml (or take it out of `exclude`)")
    return problems


def _workspaces(release, base, cargo, offline_mode):
    """{manifest path (resolved): (metadata package, workspace metadata)}
    for every Cargo.toml rab.yml names, plus the root workspace's
    members; and the error each unreadable manifest gave."""
    found, errors, seen = {}, {}, set()
    manifests = [p.manifest for p in release.packages if PurePosixPath(p.manifest).name == "Cargo.toml"]
    if (base / "Cargo.toml").is_file():
        manifests.append("Cargo.toml")
    for manifest in manifests:
        path = (base / manifest).resolve()
        if path in found or path in errors:
            continue
        args = ["metadata", "--format-version", "1", "--no-deps", "--manifest-path", str(path)]
        result = cargo(args + (["--offline"] if offline_mode else []), base)
        if result.returncode:
            errors[path] = cargo_failure(result)
            continue
        metadata = json.loads(result.stdout)
        if metadata["workspace_root"] in seen:
            continue
        seen.add(metadata["workspace_root"])
        for package in metadata["packages"]:
            found[Path(package["manifest_path"]).resolve()] = (package, metadata)
    return found, errors


def declared_crates(release, base, found):
    """The crates rab.yml publishes in some form: crates.io packages,
    any package whose manifest is a crate's, the crates maturin builds and
    the crates a rust-binary names."""
    names = {p.name for p in release.packages if p.registry == "crates.io"}
    for package in release.packages:
        manifests = [package.manifest]
        if PurePosixPath(package.manifest).name == "pyproject.toml":
            try:
                manifests.append(maturin_manifest(files_on_disk(base), package.manifest)[0])
            except (OSError, ValueError, tomllib.TOMLDecodeError):
                pass
        for manifest in manifests:
            if hit := found.get((base / manifest).resolve()):
                names.add(hit[0]["name"])
        names.update(a["crate"] for a in package.artifacts if a.get("kind") == "rust-binary" and a.get("crate"))
    return names


def crates_io_readiness(release, base, only=None, fetch=None, cargo=None, repo=None, offline_mode=None):
    """What would stop `cargo publish` for rab.yml's crates.io
    packages (or the ones named in `only`), as (errors, warnings):

    - the manifest says `publish = false`, or lists only other registries;
    - a dependency (normal or build) by `git` or `path` has no `version`, or
      comes from another registry;
    - a dependency that publishing turns into a crates.io one (a `git` or
      `path` dependency with a `version`) is not on crates.io at a matching
      version, and is not a crates.io package listed before this one;
    - the name is on crates.io and belongs to someone else (a warning when
      that cannot be told);
    - `cargo package --list` fails, or a source file embeds a file the
      package does not carry.

    With every package (no `only`), it also warns about the workspace's
    library crates rab.yml does not publish. Checks that ask
    crates.io are skipped offline (RAB_OFFLINE=1)."""
    offline_mode = offline() if offline_mode is None else offline_mode
    fetch = fetch or polite_fetch
    if cargo is None:
        if not shutil.which("cargo"):
            return [], ["cargo is not installed: the crates.io checks (manifests, dependencies, packaging) "
                        "were skipped"]
        cargo = cargo_run
    if repo is None:
        try:
            repo = repository()
        except (RuntimeError, subprocess.CalledProcessError):
            repo = ""
    errors, warnings = [], []
    if not repo and not offline_mode:
        warnings.append("cannot tell this repository's GitHub owner (no GITHUB_REPOSITORY, and origin is not on "
                        "GitHub): who owns each crate on crates.io was not checked")
    found, unreadable = _workspaces(release, base, cargo, offline_mode)
    crates = [p for p in release.packages if p.registry == "crates.io"]
    position = {p.name: i for i, p in enumerate(crates)}
    for package in crates:
        if only is not None and package.name not in only:
            continue
        path = (base / package.manifest).resolve()
        if path in unreadable:
            errors.append(f"{package.name}: cargo metadata cannot read {package.manifest}: {unreadable[path]}")
            continue
        if path not in found:
            continue   # `check` already says the manifest is missing
        meta, _ = found[path]
        problems = []
        publish = meta.get("publish")
        if publish == []:
            problems.append(f"{package.name}: {package.manifest} says `publish = false`, so cargo will not publish "
                            f"it; remove that line (or take the package out of {CONFIG} to keep the crate private)")
        elif publish is not None and "crates-io" not in publish:
            problems.append(f"{package.name}: {package.manifest} publishes only to {', '.join(publish)} "
                            f"(`publish = [...]`); add \"crates-io\" to the list, or remove `publish`")
        crate_dir = path.parent
        checked = set()
        for dep in meta["dependencies"]:
            if dep.get("kind") == "dev" or dep["name"] in checked:
                continue
            checked.add(dep["name"])
            source, local, requirement = dep.get("source") or "", dep.get("path"), dep.get("req") or "*"
            what = f"{dep['name']} (renamed {dep['rename']})" if dep.get("rename") else dep["name"]
            if dep.get("registry"):
                problems.append(f"{package.name}: depends on {what} from the registry {dep['registry']}; crates.io "
                                "accepts only dependencies on crates.io")
                continue
            if source.startswith("git+"):
                if requirement == "*":
                    problems.append(f"{package.name}: depends on {what} from git ({source[4:]}) with no version, "
                                    f"and crates.io refuses git dependencies. Publish {dep['name']} to crates.io "
                                    "first, then give the dependency a `version` (cargo builds from git locally "
                                    "and from crates.io once published)")
                    continue
            elif local:
                if requirement == "*":
                    target = found.get((Path(local) / "Cargo.toml").resolve())
                    version = target[0]["version"] if target else "X.Y.Z"
                    relative = Path(os.path.relpath(local, crate_dir)).as_posix()
                    problems.append(f"{package.name}: depends on {what} by path with no version; crates.io needs "
                                    f"one: {dep.get('rename') or dep['name']} = {{ path = \"{relative}\", "
                                    f"version = \"{version}\" }}")
                    continue
            else:
                continue   # a crates.io dependency, resolved by the lockfile
            # Published, a git or path dependency becomes a crates.io one.
            if dep["name"] in position:
                continue   # a package of this release: `check` orders it before this one
            if offline_mode:
                continue
            versions = crate_versions(dep["name"], fetch)
            fix = (f"publish {dep['name']} first (from its own repository), or list it in {CONFIG} "
                   f"(registry: crates.io) before {package.name}")
            if versions is None:
                problems.append(f"{package.name}: depends on {what} {requirement}, which is not on crates.io; {fix}")
            elif not any(requirement_matches(requirement, v) for v in versions):
                newest = max(versions, key=lambda v: _order(*_semver(v))) if versions else "none"
                problems.append(f"{package.name}: depends on {what} {requirement}, but crates.io has no matching "
                                f"version (newest: {newest}); {fix}")
        if not offline_mode and repo:
            kind, message = owner_problem(package.name, repo, fetch)
            (problems if kind == "error" else warnings).extend([message] if message else [])
        args = ["package", "--list", "--allow-dirty", "--manifest-path", str(path)]
        result = cargo(args + (["--offline"] if offline_mode else []), base)
        if result.returncode:
            if not problems:   # else most likely one of them
                problems.append(f"{package.name}: `cargo package --list` fails: {cargo_failure(result)}")
        else:
            problems.extend(embed_problems(package.name, crate_dir, result.stdout.splitlines()))
        errors.extend(problems)
    if only is None:
        declared = declared_crates(release, base, found)
        members = {}
        for meta, workspace in found.values():
            if meta["id"] in workspace.get("workspace_members", ()) and meta["name"] not in declared and any(
                    LIBRARY_KINDS & set(t["kind"]) for t in meta["targets"]):
                members[meta["name"]] = " (publish = false)" if meta.get("publish") == [] else ""
        if members:
            warnings.append(f"library crates {CONFIG} does not publish: "
                            + ", ".join(f"{n}{note}" for n, note in sorted(members.items()))
                            + ". To publish one, list it with registry: crates.io; a crate meant to stay "
                            "private needs nothing")
    return errors, warnings


def publish_dry_run(release, base, runner=None):
    """`cargo publish --dry-run --locked` over every crates.io package, as
    the release will run it (one cargo call per workspace, so each crate is
    verified against the others' packages). Builds every crate: slow, and
    meant for CI. Returns an error message, or None."""
    runner = runner or cargo_run
    groups = {}
    for package in release.packages:
        if package.registry == "crates.io":
            manifest = str((base / package.manifest).resolve())
            located = runner(["locate-project", "--workspace", "--message-format", "plain",
                              "--manifest-path", manifest], base)
            workspace = Path(located.stdout.strip() if not located.returncode else manifest).parent
            groups.setdefault(workspace, []).append(package.name)
    for directory, names in groups.items():
        args = ["publish", "--dry-run", "--locked", "--allow-dirty", *[a for n in names for a in ("-p", n)]]
        print(f"$ cargo {' '.join(args)}", flush=True)
        result = runner(args, directory)
        if result.returncode:
            print(result.stderr or "", end="", file=sys.stderr)
            return f"`cargo publish --dry-run` fails for {', '.join(names)}: {cargo_failure(result)}"
    return None


# ---------------------------------------------------------------------------
# Sites: static sites a repository deploys (rab.yml's `sites:`), each to one
# or more hosts. The descriptor is host-neutral; each host kind is one class
# in SITE_HOSTS that checks its target's fields, renders the host's own files
# (Cloudflare's `_headers`), deploys, and says where the site is served.

SITE_KEYS = {"name", "root", "build", "cache", "headers", "verify", "targets"}
SITE_NAME = re.compile(r"[a-z0-9][a-z0-9_-]*")
# A path pattern: from the site's root, with at most one `*`, which matches
# any characters, `/` included (as Cloudflare's splat does). No `:placeholder`,
# query or fragment: every host must be able to read it the same way.
SITE_PATH = re.compile(r"/[A-Za-z0-9._~!$&'()+,;=@%/*-]*")
HEADER_NAME = re.compile(r"[!#$%&'*+.^_`|~0-9A-Za-z-]+")
# A key that names a credential, anywhere under `sites:` (header names too).
KEPT_OUT_KEY = re.compile(r"token|secret|passw|api[_-]?key|credential|private[_-]?key|account[_-]?id|"
                        r"authorization|cookie", re.I)
# Written at the top of every file rab renders into a built directory, so a
# render can tell its own files (which it replaces) from the site's (which it
# refuses to overwrite).
RENDERED = "# Written by rab (release.py site render) from rab.yml; do not edit."
RENDERED_FILES = ("_headers",)  # every name a host renders: rab's own copies are removed for other hosts
# The deploy-site action installs wrangler from deploy-site/package-lock.json
# and passes it in RAB_WRANGLER; `npx wrangler@WRANGLER_VERSION` (the same
# version, a test checks) is for running `site deploy` by hand.
WRANGLER_VERSION = "4.169.1"
WRANGLER_ENV = "RAB_WRANGLER"  # the wrangler command to run instead (the action's locked install, tests)
# The Workers runtime date the Worker is deployed with: it only serves static
# assets, so the date changes nothing it does; moved with WRANGLER_VERSION.
COMPATIBILITY_DATE = "2026-11-01"
CLOUDFLARE_ENV = ("CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID")
# Fields every target takes, whatever its kind.
TARGET_KEYS = {"kind", "name", "verify_timeout"}
VERIFY_TIMEOUT_MAX = 1800  # seconds: half an hour is the longest a target may ask `verify` to wait
# The artifact actions/upload-pages-artifact uploads and actions/deploy-pages
# deploys (both actions' default name).
PAGES_ARTIFACT = "github-pages"


@dataclass(frozen=True)
class Site:
    name: str
    root: str
    build: str = ""
    cache: tuple = ()
    headers: tuple = ()
    verify: tuple = ()
    targets: tuple = ()

    def target(self, name):
        for target in self.targets:
            if target_name(target) == name:
                return target
        names = ", ".join(target_name(t) for t in self.targets)
        raise ValueError(f"site {self.name} has no target {name!r} (its targets: {names})")


def target_name(target):
    return target.get("name") or target.get("kind")


def pattern_regex(pattern):
    return re.compile(re.escape(pattern).replace(r"\*", ".*"))


def patterns_overlap(first, second):
    """Whether some path matches both patterns (each with at most one `*`)."""
    if "*" not in first or "*" not in second:
        literal, other = (first, second) if "*" not in first else (second, first)
        return bool(pattern_regex(other).fullmatch(literal))
    head1, tail1 = first.split("*")
    head2, tail2 = second.split("*")
    return (head1.startswith(head2) or head2.startswith(head1)) and (tail1.endswith(tail2) or tail2.endswith(tail1))


def cache_control(entry):
    """A `cache:` entry as a Cache-Control value."""
    if entry["max_age"] == 0:
        return "public, max-age=0, must-revalidate"
    return f"public, max-age={entry['max_age']}" + (", immutable" if entry.get("immutable") else "")


def header_rules(site):
    """[(path pattern, {header: value})] from `cache` and `headers`, in the
    order the patterns first appear. `check` has made sure no two rules that
    can match one path set the same header, so the order changes nothing."""
    rules = {}
    for entry in site.cache:
        rules.setdefault(entry["path"], {})["Cache-Control"] = cache_control(entry)
    for entry in site.headers:
        rules.setdefault(entry["path"], {}).update(entry["set"])
    return list(rules.items())


def headers_file(site):
    """Cloudflare's `_headers` for the site, or '' when it sets no header."""
    rules = header_rules(site)
    if not rules:
        return ""
    lines = [RENDERED]
    for path, values in rules:
        lines += ["", path] + [f"  {name}: {value}" for name, value in values.items()]
    return "\n".join(lines) + "\n"


class SiteHost:
    """One kind of host. To add one (Fastly, S3, Bunny, ...), subclass this,
    list its target fields, and add it to SITE_HOSTS: the descriptor, `check`,
    `site plan|render|deploy|verify` and the deploy-site action take it from
    there. See docs/sites.md, "Adding a host"."""

    kind = ""
    required = frozenset()    # target fields besides `kind` (and the optional `name`)
    optional = frozenset()
    applies_headers = True    # whether the host serves `cache` and `headers`
    # How long `verify` waits for the host to serve a new deploy: the first
    # retry `verify_delay` seconds after the first fetch, each later wait twice
    # the one before up to `verify_max_delay`, `verify_timeout` seconds in all.
    # A target's own `verify_timeout` replaces the default.
    verify_timeout = 60
    verify_delay = 6
    verify_max_delay = 6

    def target_errors(self, where, target):
        """What is wrong with this target's own fields, as messages."""
        return []

    def files(self, site, target):
        """{name: text}: the files the host reads from the built directory."""
        return {}

    def plan(self, site, target, directory):
        """What `site plan` shows beyond the files: the host's own config."""
        return {}

    def deploy(self, site, target, directory):
        """Deploy `directory`; returns the URL the site is served at."""
        raise NotImplementedError

    def url(self, site, target):
        """The URL the site is served at, when it is known without deploying."""
        return None


class Cloudflare(SiteHost):
    """Cloudflare Workers static assets: an assets-only Worker named `project`,
    deployed with `wrangler deploy`, on `domain` as a Custom Domain when given
    (else on its workers.dev URL). `_headers` carries `cache` and `headers`."""

    kind = "cloudflare"
    required = frozenset({"project"})
    optional = frozenset({"domain"})

    def target_errors(self, where, target):
        errors = []
        project = target.get("project")
        if "project" in target and not (isinstance(project, str) and len(project) <= 63
                                        and re.fullmatch(r"[a-z0-9]([a-z0-9-]*[a-z0-9])?", project)):
            errors.append(f"{where}: project is a Worker name: lowercase letters, digits and dashes, "
                          "at most 63 characters")
        domain = target.get("domain")
        if "domain" in target and not (isinstance(domain, str) and re.fullmatch(
                r"(?=.{1,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}", domain)):
            errors.append(f"{where}: domain is a host name, e.g. docs.example.com (no scheme, path or port)")
        return errors

    def files(self, site, target):
        # wrangler reads `_headers` from the assets directory and does not
        # upload it as an asset.
        headers = headers_file(site)
        return {"_headers": headers} if headers else {}

    def wrangler_config(self, site, target, directory):
        config = {
            "name": target["project"],
            "compatibility_date": COMPATIBILITY_DATE,
            "assets": {"directory": str(Path(directory).resolve()), "html_handling": "auto-trailing-slash",
                       "not_found_handling": "404-page"},
            "workers_dev": not target.get("domain"),
            "preview_urls": False,
        }
        if target.get("domain"):
            config["routes"] = [{"pattern": target["domain"], "custom_domain": True}]
        return config

    def command(self, config_path):
        override = os.environ.get(WRANGLER_ENV)
        wrangler = shlex.split(override) if override else ["npx", "--yes", f"wrangler@{WRANGLER_VERSION}"]
        return [*wrangler, "deploy", "--config", str(config_path)]

    def plan(self, site, target, directory):
        return {"wrangler": self.wrangler_config(site, target, directory),
                "command": self.command("<temporary>/wrangler.json")}

    def deploy(self, site, target, directory):
        missing = [name for name in CLOUDFLARE_ENV if not os.environ.get(name)]
        if missing:
            raise RuntimeError(f"site {site.name}: set {' and '.join(missing)} in the environment to deploy to "
                               "Cloudflare (from the environment's secrets; never in rab.yml)")
        with tempfile.TemporaryDirectory(prefix="rab-wrangler-") as temporary:
            config_path = Path(temporary) / "wrangler.json"
            config_path.write_text(json.dumps(self.wrangler_config(site, target, directory), indent=2) + "\n",
                                   encoding="utf-8")
            command = self.command(config_path)
            print(f"$ {' '.join(command)}", flush=True)
            # The credentials reach wrangler through the environment only.
            result = subprocess.run(command, cwd=temporary, env=dict(os.environ), text=True, encoding="utf-8",
                                    errors="replace", stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        print(result.stdout, end="", flush=True)
        if result.returncode != 0:
            raise RuntimeError(f"site {site.name}: wrangler deploy failed (exit {result.returncode}); "
                               "its output is above")
        if target.get("domain"):
            return f"https://{target['domain']}/"
        found = re.search(r"https://[A-Za-z0-9.-]+\.workers\.dev\b", result.stdout)
        if not found:
            raise RuntimeError(f"site {site.name}: wrangler reported no workers.dev URL to verify against; "
                               "give the target a domain, or check the Worker's workers.dev route")
        return found[0] + "/"

    def url(self, site, target):
        return f"https://{target['domain']}/" if target.get("domain") else None


class GitHubPages(SiteHost):
    """GitHub Pages, from a workflow: actions/upload-pages-artifact and
    actions/deploy-pages (the deploy-site action). Pages sets its own
    Cache-Control and takes no `_headers`: `cache` and `headers` are ignored."""

    kind = "github-pages"
    optional = frozenset({"url"})
    applies_headers = False
    # Pages can take many minutes to switch to a new deploy after
    # deploy-pages reports success: rs-rich-cli's docs served the old
    # index.html for more than five (runs 46933297752 and 46935629640, each
    # past the cache-busting query, where the CDN reported a miss) and the new
    # one within fifteen. Wait up to fifteen, backing off to 30 s between tries.
    verify_timeout = 900
    verify_delay = 5
    verify_max_delay = 30

    def target_errors(self, where, target):
        url = target.get("url")
        if "url" in target and not (isinstance(url, str) and re.fullmatch(r"https://[^\s/?#]+(/[^\s?#]*)?", url)):
            return [f"{where}: url is the site's https:// address, e.g. https://docs.example.com/"]
        return []

    def deploy(self, site, target, directory):
        raise RuntimeError(f"site {site.name}: GitHub Pages deploys from a workflow, with an OIDC token: use the "
                           "deploy-site action (it uploads the directory with actions/upload-pages-artifact, "
                           "deploys it with actions/deploy-pages, then runs `site verify`)")

    def url(self, site, target):
        if target.get("url"):
            return target["url"].rstrip("/") + "/"
        repo = os.environ.get("GITHUB_REPOSITORY", "")
        if "/" not in repo:
            return None
        owner, name = repo.split("/", 1)
        if name.lower() == f"{owner.lower()}.github.io":
            return f"https://{owner.lower()}.github.io/"
        return f"https://{owner.lower()}.github.io/{name}/"


SITE_HOSTS = {host.kind: host for host in (Cloudflare(), GitHubPages())}


def keys_kept_out(value, where):
    """Keys under `sites:` that name a credential, as messages.

    The messages name the key and where it is, never its value. (Named so
    that code scanning's clear-text-logging rule, which treats whatever a
    function called like a secret returns as one, does not flag `check`.)"""
    found = []
    if isinstance(value, dict):
        for key, inner in value.items():
            if isinstance(key, str) and KEPT_OUT_KEY.search(key):
                found.append(f"{where}: {key} looks like a credential; credentials come from the environment "
                             f"(for Cloudflare, {' and '.join(CLOUDFLARE_ENV)}), never from {CONFIG}")
            found += keys_kept_out(inner, f"{where}.{key}")
    elif isinstance(value, list):
        for index, inner in enumerate(value):
            found += keys_kept_out(inner, f"{where}[{index}]")
    return found


def path_errors(where, path):
    if not isinstance(path, str) or not SITE_PATH.fullmatch(path):
        return [f"{where}: path {path!r} is a pattern from the site's root, e.g. /index.json or /packages/*.json "
                "(letters, digits, ./_-~ and at most one *)"]
    if path.count("*") > 1:
        return [f"{where}: path {path} has more than one *; a host matches one"]
    return []


def site_errors(entries):
    """Every way `sites:` can be wrong, as messages."""
    if entries is None:
        return []
    if not isinstance(entries, list) or not all(isinstance(e, dict) for e in entries):
        return ["sites must be a list of mappings (name, root, targets)"]
    errors = keys_kept_out(entries, "sites")
    if errors:
        return errors
    seen = set()
    for index, entry in enumerate(entries):
        name = entry.get("name")
        where = f"site {name}" if isinstance(name, str) else f"sites[{index}]"
        if not (isinstance(name, str) and SITE_NAME.fullmatch(name)):
            errors.append(f"{where}: name is lowercase letters, digits, - and _ (e.g. docs)")
        elif name in seen:
            errors.append(f"{where}: listed twice")
        seen.add(name)
        if unknown := entry.keys() - SITE_KEYS:
            errors.append(f"{where}: does not take {', '.join(sorted(map(str, unknown)))}")
        site_root = entry.get("root")
        if not isinstance(site_root, str) or not site_root.strip():
            errors.append(f"{where}: root is the built directory, from the repository root (e.g. _site)")
        elif PurePosixPath(site_root).is_absolute() or ".." in PurePosixPath(site_root).parts:
            errors.append(f"{where}: root {site_root} must be inside the repository (a relative path, no ..)")
        elif PurePosixPath(site_root) == PurePosixPath("."):
            errors.append(f"{where}: root is the built directory, not the repository itself")
        if "build" in entry and not (isinstance(entry["build"], str) and entry["build"].strip()):
            errors.append(f"{where}: build is a bash command that writes the site into its root")
        cache = entry.get("cache") or []
        if not isinstance(cache, list) or not all(isinstance(c, dict) for c in cache):
            errors.append(f"{where}: cache is a list of {{path, max_age, immutable}}")
            cache = []
        for rule in cache:
            if unknown := rule.keys() - {"path", "max_age", "immutable"}:
                errors.append(f"{where}: a cache rule does not take {', '.join(sorted(map(str, unknown)))}")
            errors += path_errors(where, rule.get("path"))
            age = rule.get("max_age")
            if isinstance(age, bool) or not isinstance(age, int) or not 0 <= age <= 31536000:
                errors.append(f"{where}: cache for {rule.get('path')}: max_age is whole seconds, 0 to 31536000 "
                              "(a year)")
            if "immutable" in rule and not isinstance(rule["immutable"], bool):
                errors.append(f"{where}: cache for {rule.get('path')}: immutable is true or false")
            if rule.get("immutable") and age == 0:
                errors.append(f"{where}: cache for {rule.get('path')}: immutable needs a max_age")
        headers = entry.get("headers") or []
        if not isinstance(headers, list) or not all(isinstance(h, dict) for h in headers):
            errors.append(f"{where}: headers is a list of {{path, set: {{Header: value}}}}")
            headers = []
        for rule in headers:
            if unknown := rule.keys() - {"path", "set"}:
                errors.append(f"{where}: a headers rule does not take {', '.join(sorted(map(str, unknown)))}")
            errors += path_errors(where, rule.get("path"))
            values = rule.get("set")
            if not isinstance(values, dict) or not values:
                errors.append(f"{where}: headers for {rule.get('path')}: set is a mapping of header to value")
                continue
            for header, value in values.items():
                if not (isinstance(header, str) and HEADER_NAME.fullmatch(header)):
                    errors.append(f"{where}: {header!r} is not a header name")
                elif header.lower() == "cache-control":
                    errors.append(f"{where}: set Cache-Control with `cache:`, not `headers:`")
                if not isinstance(value, str) or not value.strip() or re.search(r"[\x00-\x1f\x7f]", value):
                    errors.append(f"{where}: {header}'s value is one line of text (quote it)")
        # Hosts add up the headers of every rule that matches a path (Cloudflare
        # joins two values of one header with a comma): refuse two rules that
        # can match one path and set the same header.
        sets = [(r["path"], "cache-control") for r in cache if isinstance(r.get("path"), str)]
        sets += [(r["path"], h.lower()) for r in headers if isinstance(r.get("path"), str)
                 and isinstance(r.get("set"), dict) for h in r["set"] if isinstance(h, str)]
        for i, (path, header) in enumerate(sets):
            for other, other_header in sets[i + 1:]:
                if header == other_header and patterns_overlap(path, other):
                    label = "cache" if header == "cache-control" else header
                    errors.append(f"{where}: {path} and {other} can match the same path and both set {label}; "
                                  "make the patterns disjoint (hosts add the two together)")
        verify = entry.get("verify") or []
        if not isinstance(verify, list) or not all(isinstance(v, str) for v in verify):
            errors.append(f"{where}: verify is a list of files in the built directory, e.g. [index.html]")
        else:
            for file in verify:
                pure = PurePosixPath(file)
                if not file or pure.is_absolute() or ".." in pure.parts or "*" in file or file.endswith("/"):
                    errors.append(f"{where}: verify {file!r} is a file's path inside the built directory "
                                  "(e.g. index.json)")
        targets = entry.get("targets")
        if not isinstance(targets, list) or not targets or not all(isinstance(t, dict) for t in targets):
            errors.append(f"{where}: targets is a list of hosts, e.g. [{{kind: github-pages}}]")
            continue
        names = set()
        for target in targets:
            kind = target.get("kind")
            label = f"{where} target {target_name(target)}"
            host = SITE_HOSTS.get(kind)
            if host is None:
                errors.append(f"{where}: unknown target kind {kind!r} (use {', '.join(SITE_HOSTS)})")
                continue
            tname = target_name(target)
            if not (isinstance(tname, str) and SITE_NAME.fullmatch(tname)):
                errors.append(f"{label}: name is lowercase letters, digits, - and _")
            elif tname in names:
                errors.append(f"{where}: two targets are named {tname}; give one a `name:`")
            names.add(tname)
            if missing := host.required - target.keys():
                errors.append(f"{label}: {kind} needs {', '.join(sorted(missing))}")
            if unknown := target.keys() - host.required - host.optional - TARGET_KEYS:
                errors.append(f"{label}: {kind} does not take {', '.join(sorted(map(str, unknown)))}")
            timeout = target.get("verify_timeout")
            if "verify_timeout" in target and (isinstance(timeout, bool) or not isinstance(timeout, int)
                                               or not 0 <= timeout <= VERIFY_TIMEOUT_MAX):
                errors.append(f"{label}: verify_timeout is how long `verify` waits for the host to serve the "
                              f"deploy, in whole seconds, 0 to {VERIFY_TIMEOUT_MAX} ({kind}'s default: "
                              f"{host.verify_timeout})")
            errors += host.target_errors(label, target)
    return errors


def site_entries(read):
    """The raw `sites:` of rab.yml, or None."""
    return parse_config(read_config(read)[1]).get("sites")


def load_sites(read):
    entries = site_entries(read)
    if errors := site_errors(entries):
        raise ValueError("\n".join(errors))
    return [Site(e["name"], e["root"].rstrip("/"), e.get("build", ""), tuple(e.get("cache") or ()),
                 tuple(e.get("headers") or ()), tuple(e.get("verify") or ()), tuple(e["targets"]))
            for e in entries or []]


def find_site(read, name):
    sites = load_sites(read)
    if not sites:
        raise ValueError(f"{CONFIG} declares no sites")
    for site in sites:
        if site.name == name:
            return site
    raise ValueError(f"{CONFIG} has no site {name!r} (its sites: {', '.join(s.name for s in sites)})")


def site_plan(read, base, only_site=None, only_target=None):
    """What each target of each site gets, as JSON-ready data."""
    sites = load_sites(read)
    if only_site:
        sites = [find_site(read, only_site)]
    plans = []
    for site in sites:
        targets = [site.target(only_target)] if only_target else list(site.targets)
        directory = Path(base) / site.root
        entry = {"name": site.name, "root": site.root, "build": site.build or None, "verify": list(site.verify),
                 "targets": []}
        for target in targets:
            host = SITE_HOSTS[target["kind"]]
            entry["targets"].append({
                "name": target_name(target), "kind": host.kind, "url": host.url(site, target),
                "verify_timeout": target.get("verify_timeout", host.verify_timeout),
                "files": host.files(site, target),
                "ignored": [] if host.applies_headers else [k for k in ("cache", "headers") if getattr(site, k)],
                **host.plan(site, target, directory)})
        plans.append(entry)
    return {"sites": plans}


def build_site(site, base):
    """Run the site's `build` (if any); returns its built directory."""
    directory = Path(base) / site.root
    if site.build:
        run(site.build, cwd=base, env={"SITE": site.name, "OUT": str(directory.resolve())}, shell=True)
    if not directory.is_dir():
        raise RuntimeError(f"site {site.name}: {site.root} is not a directory"
                           + ("" if site.build else " (build it first, or give the site a `build`, or pass --dir)"))
    return directory


def render_site(site, target, directory):
    """Write the host's files into the built directory; returns their names.
    A file of the same name that rab did not write is refused, not replaced.
    Every host renders before it uploads (`deploy`, and the action's GitHub
    Pages steps), so a build missing a `verify` file is refused here, before
    anything is deployed, not after the live site was replaced."""
    directory = Path(directory)
    if not directory.is_dir():
        raise RuntimeError(f"site {site.name}: {directory} is not a directory")
    for file in site.verify:
        if not (directory / file).is_file():
            raise RuntimeError(f"site {site.name}: verify names {file}, which {directory} does not have")
    host = SITE_HOSTS[target["kind"]]
    files = host.files(site, target)
    for name in RENDERED_FILES:
        existing = directory / name
        if existing.is_file() and not existing.read_text(encoding="utf-8", errors="replace").startswith(RENDERED):
            if name in files:
                raise RuntimeError(f"site {site.name}: {existing} is the site's own, not rab's; declare its rules "
                                   f"in {CONFIG} (cache, headers) and stop writing it, or deploy it another way")
        elif existing.is_file() and name not in files:
            existing.unlink()  # rab's file for another host: this one would serve it as a page
    for name, text in files.items():
        (directory / name).write_text(text, encoding="utf-8")
    return sorted(files)


VERIFY_HEADERS = ("server", "via", "age", "cache-control", "x-cache", "x-served-by", "cf-cache-status",
                  "cf-ray", "x-github-request-id", "last-modified", "content-type", "location")


def site_fetch(url):
    """(status, body, details) of a GET, with no cache in between. `details`
    names the address the request ended at (after redirects) and the
    response's caching and serving headers, for `verify` to show when what
    was served is not what was built.

    It asks for `*/*`: with no `Accept`, Cloudflare treats the request as a
    browser's and Web Analytics adds its beacon `<script>` to an HTML page,
    so the page served is not the one deployed."""
    request = Request(url, headers={"User-Agent": USER_AGENT, "Accept": "*/*", "Cache-Control": "no-cache"})

    def details(response, headers):
        found = {"url": response.geturl()} if hasattr(response, "geturl") else {}
        found.update((name, headers[name]) for name in VERIFY_HEADERS if headers and headers.get(name))
        return found
    try:
        with urlopen(request, timeout=30) as response:
            return response.status, response.read(), details(response, response.headers)
    except HTTPError as error:
        try:
            body = error.read(2048)
        except OSError:
            body = b""
        return error.code, body, details(error, error.headers)
    except URLError as error:
        return 0, str(error.reason).encode(), {}


def served_details(body, details):
    """What a host served, in one line: its first bytes and the headers that
    say who served it and from which cache."""
    text = " ".join(body[:160].decode("utf-8", "replace").split())
    parts = [f"first bytes {text!r}"] if body else ["empty body"]
    parts += [f"{name}: {value}" for name, value in details.items()]
    return "; ".join(parts)


def verify_waits(timeout, delay, max_delay):
    """The pauses between `verify`'s tries: `delay` first, each later one
    twice the one before up to `max_delay`, the last cut short so they add up
    to `timeout` exactly. A timeout of 0 is a single try."""
    waits, total = [], 0
    while total < timeout:
        wait = min(delay, max_delay, timeout - total)
        waits.append(wait)
        total += wait
        delay *= 2
    return waits


def target_verify_waits(target):
    """`verify_waits` for a target: its host's schedule, over the target's
    own `verify_timeout` when it has one."""
    host = SITE_HOSTS[target["kind"]]
    return verify_waits(target.get("verify_timeout", host.verify_timeout), host.verify_delay,
                        host.verify_max_delay)


def verify_site(site, directory, base_url, fetch=site_fetch, waits=None, sleep=time.sleep, progress=None):
    """Fetch each `verify` file back from `base_url` and compare its SHA-256
    with the built file's, retrying after each of `waits` (seconds; default:
    about a minute, 6 s apart) while the host catches up. `progress` gets a
    line before each wait. Returns the lines to print; raises when a file
    still differs once the waits are spent."""
    directory = Path(directory)
    waits = verify_waits(60, 6, 6) if waits is None else list(waits)
    want = {}
    for file in site.verify:
        local = directory / file
        if not local.is_file():
            raise RuntimeError(f"site {site.name}: verify names {file}, which the built directory "
                               f"{directory} does not have")
        want[file] = digest(local)
    if not want:
        return [f"site {site.name}: nothing to verify (no `verify:` files)"]
    base = base_url.rstrip("/") + "/"
    pending, problems, lines = dict(want), {}, []
    tries = len(waits) + 1
    for attempt in range(tries):
        bust = f"rab-verify={int(time.time())}-{attempt}"
        for file in list(pending):
            url = base + quote(file) + "?" + bust
            result = fetch(url)
            status, body = result[0], result[1]
            details = result[2] if len(result) > 2 else {}
            served = hashlib.sha256(body).hexdigest() if status == 200 else None
            if served == pending[file]:
                lines.append(f"{base}{file}: sha256 {served} matches the build")
                del pending[file]
                problems.pop(file, None)
            else:
                problems[file] = (f"HTTP {status}" if status != 200 else f"served sha256 {served}") \
                    + f", built {pending[file]}" + (f"\n    ({served_details(body, details)})" if details else "")
        if not pending:
            return lines
        if attempt < len(waits):
            if progress:
                progress(f"{base}: {', '.join(sorted(pending))} not yet as built (try {attempt + 1} of {tries}); "
                         f"trying again in {waits[attempt]} s")
            sleep(waits[attempt])
    raise RuntimeError(f"site {site.name}: {base} does not serve what was built, after {tries} tries over "
                       f"{sum(waits)} s:\n"
                       + "\n".join(f"  {file}: {problem}" for file, problem in sorted(problems.items()))
                       + "\n(a host that is slow to switch to a new deploy needs a longer `verify_timeout` "
                       f"on the target, at most {VERIFY_TIMEOUT_MAX} s)")


def artifacts_fetch(url, timeout=30):
    """(status, JSON or None) of a GET on the GitHub API, with GITHUB_TOKEN
    (or GH_TOKEN) when set. Any failure to get an answer, a stalled response
    included, is (0, None): the caller's check is best effort."""
    headers = {"User-Agent": USER_AGENT, "Accept": "application/vnd.github+json",
               "X-GitHub-Api-Version": "2022-11-28"}
    if token := os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN"):
        headers["Authorization"] = f"Bearer {token}"
    try:
        with urlopen(Request(url, headers=headers), timeout=timeout) as response:
            return response.status, json.loads(response.read())
    except HTTPError as error:
        return error.code, None
    except (OSError, ValueError):  # URLError, TimeoutError, a reset connection, a body that is not JSON
        return 0, None


def wait_for_artifact(name, repository, run_id, api="https://api.github.com", fetch=artifacts_fetch,
                      timeout=120, delay=5, sleep=time.sleep, clock=time.monotonic):
    """Wait until the workflow run lists the artifact `name`, so that
    deploy-pages, which looks it up right after upload-pages-artifact, finds
    it (GitHub's listing can lag an upload by seconds). Returns (listed,
    message). Best effort: a token that cannot list artifacts, or a listing
    that stays empty, is reported and the deploy goes ahead. `timeout` bounds
    the whole wait, requests included: each request gets at most what is left
    of it, so a slow API cannot hold the deploy back longer."""
    url = (f"{api.rstrip('/')}/repos/{repository}/actions/runs/{quote(str(run_id))}/artifacts"
           f"?name={quote(name)}&per_page=100")
    start = clock()

    def left():
        return timeout - (clock() - start)

    while True:
        status, data = fetch(url, timeout=max(1, min(30, left())))
        waited = round(clock() - start)
        if status in (401, 403, 404):
            return False, (f"cannot list run {run_id}'s artifacts (HTTP {status}; the job needs `actions: read`): "
                           f"deploying without waiting for {name}")
        artifacts = data.get("artifacts", []) if status == 200 and isinstance(data, dict) else []
        if any(a.get("name") == name and not a.get("expired") for a in artifacts if isinstance(a, dict)):
            return True, f"run {run_id} lists artifact {name}" + (f" (after {waited} s)" if waited else "")
        if left() <= 0:
            problem = f"HTTP {status}" if status != 200 else "not listed"
            return False, f"artifact {name}: {problem} after {waited} s; deploying anyway"
        sleep(min(delay, left()))


def deploy_site(site, target, base, directory=None, url=None, verify=True):
    """Build (when no directory is given), render, deploy and verify one target.
    Returns the URL the site is served at."""
    host = SITE_HOSTS[target["kind"]]
    directory = Path(directory) if directory else build_site(site, base)
    render_site(site, target, directory)  # checks the directory and its verify files first
    served = host.deploy(site, target, directory)
    if verify:
        for line in verify_site(site, directory, url or served, waits=target_verify_waits(target),
                                progress=lambda line: print(line, flush=True)):
            print(line, flush=True)
    return url or served


def site_command(args):
    """`release.py site plan|build|render|deploy|verify`."""
    read, base = files_on_disk(), root()
    if args.site_command == "plan":
        print(json.dumps(site_plan(read, base, args.site, args.target), indent=2))
        return
    if args.site_command == "wait-artifact":
        missing = [name for name in ("GITHUB_REPOSITORY", "GITHUB_RUN_ID") if not os.environ.get(name)]
        if missing:
            raise ValueError(f"site wait-artifact runs in a workflow: {' and '.join(missing)} not set")
        listed, message = wait_for_artifact(args.name, os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_RUN_ID"],
                                            os.environ.get("GITHUB_API_URL") or "https://api.github.com",
                                            timeout=args.timeout)
        print(message if listed else f"::warning::{message}")
        if output := os.environ.get("GITHUB_OUTPUT"):
            with open(output, "a", encoding="utf-8") as handle:
                handle.write(f"listed={str(listed).lower()}\n")
        return
    site = find_site(read, args.site)
    if args.site_command == "build":
        directory = build_site(site, base)
        print(directory)
        if output := os.environ.get("GITHUB_OUTPUT"):
            with open(output, "a", encoding="utf-8") as handle:
                handle.write(f"dir={directory}\n")
        return
    target = site.target(args.target)
    host = SITE_HOSTS[target["kind"]]
    if args.site_command == "kind":
        print(host.kind)
        if output := os.environ.get("GITHUB_OUTPUT"):
            with open(output, "a", encoding="utf-8") as handle:
                handle.write(f"kind={host.kind}\n")
        return
    if args.site_command == "render":
        written = render_site(site, target, args.dir)
        report = {"site": site.name, "target": target_name(target), "kind": host.kind, "wrote": written}
        if isinstance(host, Cloudflare):
            config = Path(tempfile.mkdtemp(prefix="rab-wrangler-")) / "wrangler.json"
            config.write_text(json.dumps(host.wrangler_config(site, target, args.dir), indent=2) + "\n",
                              encoding="utf-8")
            report["wrangler-config"] = str(config)
        print(json.dumps(report, indent=2))
    elif args.site_command == "deploy":
        served = deploy_site(site, target, base, args.dir, args.url, verify=not args.no_verify)
        print(f"site {site.name} ({target_name(target)}) is served at {served}")
        if output := os.environ.get("GITHUB_OUTPUT"):
            with open(output, "a", encoding="utf-8") as handle:
                handle.write(f"url={served}\n")
    elif args.site_command == "verify":
        url = args.url or host.url(site, target)
        if not url:
            raise ValueError(f"site {site.name} ({target_name(target)}): pass --url; the address is known only "
                             "once deployed")
        if args.timeout is not None and not 0 <= args.timeout <= VERIFY_TIMEOUT_MAX:
            raise ValueError(f"--timeout is whole seconds, 0 to {VERIFY_TIMEOUT_MAX}")
        waits = target_verify_waits(target) if args.timeout is None else verify_waits(
            args.timeout, host.verify_delay, host.verify_max_delay)
        for line in verify_site(site, Path(args.dir) if args.dir else base / site.root, url, waits=waits,
                                progress=lambda line: print(line, flush=True)):
            print(line, flush=True)


def site_parser(commands):
    """The `site` subcommands, on main's parser."""
    site_cmd = commands.add_parser("site", help="build, render, deploy and verify the static sites in rab.yml")
    sub = site_cmd.add_subparsers(dest="site_command", required=True)
    planner = sub.add_parser("plan", help="what each target gets (JSON), the host's files included")
    planner.add_argument("--site")
    planner.add_argument("--target")
    builder = sub.add_parser("build", help="run the site's build; print its directory")
    builder.add_argument("--site", required=True)
    kind = sub.add_parser("kind", help="print a target's host kind (and write kind= to GITHUB_OUTPUT)")
    kind.add_argument("--site", required=True)
    kind.add_argument("--target", required=True)
    renderer = sub.add_parser("render", help="write the host's files into the built directory")
    renderer.add_argument("--site", required=True)
    renderer.add_argument("--target", required=True)
    renderer.add_argument("--dir", required=True, help="the built directory")
    deployer = sub.add_parser("deploy", help="build (unless --dir), render, deploy, verify")
    deployer.add_argument("--site", required=True)
    deployer.add_argument("--target", required=True)
    deployer.add_argument("--dir", help="an already built directory (default: build the site into its root)")
    deployer.add_argument("--url", help="verify against this address instead of the one the host reports")
    deployer.add_argument("--no-verify", action="store_true", help="deploy without fetching the files back")
    verifier = sub.add_parser("verify", help="fetch the verify files back and compare their SHA-256")
    verifier.add_argument("--site", required=True)
    verifier.add_argument("--target", required=True)
    verifier.add_argument("--dir", help="the built directory (default: the site's root)")
    verifier.add_argument("--url", help="the site's address (default: the target's domain or url)")
    verifier.add_argument("--timeout", type=int, help="seconds to wait for the host to serve the build "
                          "(default: the target's verify_timeout, else its kind's)")
    waiter = sub.add_parser("wait-artifact", help="in a workflow: wait until this run lists an artifact "
                            "(the deploy-site action, before actions/deploy-pages)")
    waiter.add_argument("--name", default=PAGES_ARTIFACT)
    waiter.add_argument("--timeout", type=int, default=120, help="seconds to wait (default: 120)")


# ---------------------------------------------------------------------------
# Installing: repositories use a copy of the kit, pinned and reviewable: a
# repository's release changes only when it installs a newer kit.

KIT = Path(__file__).resolve().parent.parent
VENDOR = ".github/rab"
BUILD_WORKFLOW = ".github/workflows/rab-build.yml"
MANIFEST = f"{VENDOR}/manifest.json"
# release-kit 1.x's layout: `vendored` still accepts a copy there, with a
# warning, and `install` migrates it (until rab 3.0.0).
OLD_VENDOR = ".github/release-kit"
OLD_BUILD_WORKFLOW = ".github/workflows/release-kit-build.yml"
OLD_MANIFEST = f"{OLD_VENDOR}/manifest.json"
# What `install` rewrites in the repository's own workflows when it migrates.
OLD_PATHS = ((f"{OLD_VENDOR}/", f"{VENDOR}/"), ("release-kit-build.yml", "rab-build.yml"))
NOTICE = """# rab, the Release Asset Bundle (installed copy)

Installed from buchochelliq-labs/release-asset-bundle {version} ({commit}) by
`release.py install`. Do not edit these files: CI checks them against
manifest.json (`python3 .github/rab/scripts/release.py vendored`).
To update, install again from a newer checkout of the kit:

    python3 ../release-asset-bundle/scripts/release.py install

This repository's release is configured in rab.yml at its root.
"""


def kit_layout(paths):
    """{path in the repository: path in the kit} of the kit's files among
    `paths` (POSIX, relative to the kit): what an install copies, from a
    checkout or from a tree on GitHub."""
    paths = set(paths)
    layout = {f"{VENDOR}/scripts/release.py": "scripts/release.py", BUILD_WORKFLOW: "workflows/rab-build.yml"}
    # The actions, what one installs (hashes pinned), and npm tools an action installs (integrity locked).
    for name in ("action.yml", "requirements.txt", "package.json", "package-lock.json"):
        for path in sorted(p for p in paths if p.count("/") == 1 and p.endswith(f"/{name}")):
            layout[f"{VENDOR}/{path}"] = path
    # The release-mode step that `estate` checks packages embed, and `estate step` writes.
    layout[f"{VENDOR}/estate/release_mode_step.sh"] = "estate/release_mode_step.sh"
    return {installed: path for installed, path in layout.items() if path in paths}


def kit_files(kit=KIT):
    """{path in the repository: source file} for an install."""
    paths = [p.relative_to(kit).as_posix() for p in kit.glob("*/*") if p.is_file()]
    return {installed: kit / path for installed, path in kit_layout(paths).items()}


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def migrate(target):
    """Move a repository from release-kit 1.x's names to rab's: release-kit.yml
    becomes rab.yml (`git mv` when git tracks it), the old installed copy and
    build workflow are removed, and the old paths in the repository's own
    workflows are rewritten. Refuses, changing nothing, when both config names
    exist. Returns what it changed, as lines to print."""
    target = Path(target)
    new, old = target / CONFIG, target / OLD_CONFIG
    if new.is_file() and old.is_file():
        raise RuntimeError(f"both {CONFIG} and {OLD_CONFIG} exist in {target}: keep {CONFIG}, delete "
                           f"{OLD_CONFIG}, and install again")
    changes = []
    if old.is_file():
        tracked = subprocess.run(["git", "ls-files", "--error-unmatch", OLD_CONFIG], cwd=target,
                                 capture_output=True, text=True).returncode == 0
        if tracked:
            subprocess.run(["git", "mv", OLD_CONFIG, CONFIG], cwd=target, check=True, capture_output=True)
        else:
            old.rename(new)
        changes.append(f"renamed {OLD_CONFIG} -> {CONFIG}{' (git mv)' if tracked else ''}")
    if (target / OLD_VENDOR).is_dir():
        shutil.rmtree(target / OLD_VENDOR)
        changes.append(f"removed {OLD_VENDOR}/ (replaced by {VENDOR}/)")
    if (target / OLD_BUILD_WORKFLOW).is_file():
        (target / OLD_BUILD_WORKFLOW).unlink()
        changes.append(f"removed {OLD_BUILD_WORKFLOW} (replaced by {BUILD_WORKFLOW})")
    workflows = target / ".github" / "workflows"
    for workflow in sorted(workflows.glob("*.y*ml")) if workflows.is_dir() else ():
        if workflow.name == PurePosixPath(BUILD_WORKFLOW).name:
            continue
        text = workflow.read_text(encoding="utf-8")
        rewritten, count = text, 0
        for before, after in OLD_PATHS:
            count += rewritten.count(before)
            rewritten = rewritten.replace(before, after)
        if count:
            workflow.write_text(rewritten, encoding="utf-8")
            changes.append(f"rewrote {count} old path{'s' if count > 1 else ''} in "
                           f"{workflow.relative_to(target).as_posix()} ({OLD_VENDOR}/ -> {VENDOR}/, "
                           "release-kit-build.yml -> rab-build.yml)")
    return changes


def install(target=None, kit=KIT):
    """Copy the kit into the repository at `target` (default: the one you are
    in), migrating a release-kit 1.x layout first. Returns the paths written."""
    if not (kit / "workflows" / "rab-build.yml").exists():
        raise RuntimeError("install runs from a checkout of the kit, not from an installed copy: "
                           "git clone https://github.com/buchochelliq-labs/release-asset-bundle")
    target = Path(target) if target else root()
    if target.resolve() == kit.resolve():
        raise RuntimeError("run install from the repository to install into, not from the kit itself")
    # rab's versions are its vX.Y.Z tags; its release-X.Y.Z tag (on the same
    # commit, since rab releases itself) names the same version otherwise.
    version = subprocess.run(["git", "describe", "--tags", "--match", "v[0-9]*", "--always", "--dirty"], cwd=kit,
                             text=True, capture_output=True).stdout.strip() or f"v{VERSION}"
    commit = subprocess.run(["git", "rev-parse", "HEAD"], cwd=kit, text=True, capture_output=True).stdout.strip()
    migrated = migrate(target)
    vendor = target / VENDOR
    if vendor.exists():
        shutil.rmtree(vendor)  # a clean copy: files the new version dropped go too
    written = []
    for path, source in kit_files(kit).items():
        destination = target / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, destination)
        written.append(path)
    (vendor / "README.md").write_text(NOTICE.format(version=version, commit=commit[:12]), encoding="utf-8")
    manifest = {"source": "buchochelliq-labs/release-asset-bundle", "version": version, "commit": commit,
                "files": {path: digest(target / path) for path in sorted(written)}}
    (target / MANIFEST).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    written += [f"{VENDOR}/README.md", MANIFEST]
    starter = target / ".github" / "workflows" / "release.yml"
    if not starter.exists():
        starter.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(kit / "templates" / "release.yml", starter)
        written.append(".github/workflows/release.yml")
    # A repository whose rab.yml declares signed indexes gets the signing
    # workflow too, when it has none: its own file, edited like release.yml.
    signing = target / ".github" / "workflows" / "sign-index.yml"
    if not signing.exists() and (config_data(files_on_disk(target)) or {}).get("indexes"):
        shutil.copy2(kit / "templates" / "sign-index.yml", signing)
        written.append(".github/workflows/sign-index.yml")
    dependabot, dependabot_lines = install_dependabot(target)
    if dependabot:
        written.append(dependabot)
    if migrated:
        print(f"migrated {target} from release-kit 1.x:", flush=True)
        for line in migrated:
            print(f"  {line}", flush=True)
    print(f"installed rab {version} into {target}:", flush=True)
    for path in written:
        print(f"  {path}", flush=True)
    if dependabot_lines:
        print("Dependabot (rab's own Dependabot updates the copy's pins; reinstall to pick them up):", flush=True)
        for line in dependabot_lines:
            print(f"  {line}", flush=True)
    if migrated:
        print("Review the changes (git status, git diff) and commit them together.", flush=True)
    return written


def vendored(target=None):
    """Problems with the installed copy: files edited, missing, or added. A
    copy at release-kit 1.x's .github/release-kit/ is checked too, with a
    warning, when there is none at .github/rab/."""
    target = Path(target) if target else root()
    manifest_path, vendor = MANIFEST, VENDOR
    if not (target / MANIFEST).exists() and (target / OLD_MANIFEST).exists():
        manifest_path, vendor = OLD_MANIFEST, OLD_VENDOR
        warn_once(f"the installed copy is at {OLD_VENDOR}/, release-kit 1.x's path; install rab again to "
                  f"move it to {VENDOR}/ (the old path is accepted until rab 3.0.0)")
    try:
        manifest = json.loads((target / manifest_path).read_text(encoding="utf-8"))
    except FileNotFoundError:
        return [f"{MANIFEST} is missing: install rab (release.py install)"]
    problems = []
    if vendor == VENDOR and (target / OLD_VENDOR).exists():
        problems.append(f"{OLD_VENDOR}/ is left from release-kit 1.x: delete it (install migrates it)")
    for path, expected in manifest["files"].items():
        file = target / path
        if not file.exists():
            problems.append(f"{path} is missing")
        elif digest(file) != expected:
            problems.append(f"{path} was edited; the kit's files change only by installing again")
    known = set(manifest["files"]) | {manifest_path, f"{vendor}/README.md"}
    for file in sorted((target / vendor).rglob("*")):
        relative = file.relative_to(target).as_posix()
        if file.is_file() and relative not in known and "__pycache__" not in relative:
            problems.append(f"{relative} is not part of the kit {manifest['version']}")
    return problems


# ---------------------------------------------------------------------------
# Dependabot: the installed copy changes only by installing again, so
# Dependabot must not open pull requests against it (they fail `vendored`).
# rab's own Dependabot updates its pins; a repository picks them up by
# reinstalling. `install` writes `exclude-paths` (globs from the repository
# root) into the entries of the ecosystems that can read rab's files, and
# `check` warns about a configuration that would still scan them.

DEPENDABOT = (".github/dependabot.yml", ".github/dependabot.yaml")
# The ecosystems that read a file of the installed copy, and what each must
# exclude. github-actions reads .github/workflows/ (so rab-build.yml) and, when
# a `directories` glob reaches them, the copy's action.yml files; pip reads
# publish-pypi/requirements.txt; npm reads deploy-site/package.json and its
# lockfile. No other ecosystem reads anything rab installs.
DEPENDABOT_EXCLUDE = {"github-actions": [f"{VENDOR}/**", BUILD_WORKFLOW], "pip": [f"{VENDOR}/**"],
                      "npm": [f"{VENDOR}/**"]}
DEPENDABOT_COMMENT = "# rab's installed copy changes only by reinstalling (release.py install)"
# Signs a repository's own files are in an ecosystem (outside the copy).
PIP_FILES = ("requirements*.txt", "pyproject.toml", "setup.py", "setup.cfg", "Pipfile")


def dependabot_path(target):
    """The repository's Dependabot configuration, or None."""
    return next((Path(target) / name for name in DEPENDABOT if (Path(target) / name).is_file()), None)


def _node_value(mapping, key):
    return next((v for k, v in mapping.value if getattr(k, "value", None) == key), None)


def dependabot_updates(text):
    """[(index, ecosystem, entry node)] for each `updates` entry, from the YAML
    nodes, whose marks say where each is written."""
    import yaml
    root_node = yaml.compose(text)
    updates = _node_value(root_node, "updates") if isinstance(root_node, yaml.MappingNode) else None
    found = []
    for index, entry in enumerate(getattr(updates, "value", None) or []):
        if isinstance(entry, yaml.MappingNode):
            found.append((index, getattr(_node_value(entry, "package-ecosystem"), "value", None), entry))
    return found


def _strings(node):
    """The scalar strings of a node that is a string or a list of strings."""
    if node is None:
        return []
    if isinstance(node.value, str):
        return [node.value]
    return [item.value for item in node.value if isinstance(item.value, str)]


def _inside_copy(directory):
    path = directory.strip().strip("/")
    return path == VENDOR or path.startswith(f"{VENDOR}/")


def _directory_glob(pattern):
    """A Dependabot `directories` glob as a regex: * within a segment, ** across."""
    parts = re.split(r"(\*\*|\*)", pattern.strip().rstrip("/") or "/")
    return re.compile("".join(".*" if p == "**" else "[^/]*" if p == "*" else re.escape(p) for p in parts) + "$")


def _globs_into_copy(directory):
    """Whether a `directories` glob can match a directory inside the copy."""
    if "*" not in directory:
        return False
    pattern = _directory_glob("/" + directory.strip().lstrip("/"))
    # The copy's own directories (KIT is the checkout, or the copy itself), and any below.
    names = {path.parent.name for path in KIT.glob("*/action.yml")} | {"scripts", "estate", "x", "x/y"}
    return bool(pattern.match(f"/{VENDOR}")) or any(pattern.match(f"/{VENDOR}/{name}") for name in names)


def wanted_exclusions(ecosystem, entry):
    """The exclude-paths an entry needs. GitHub's options reference reads the
    patterns relative to the entry's directory, its 2025 changelog relative to
    the repository root: the root-relative patterns, plus each made relative
    to every listed directory (not a glob) that contains it, satisfy both."""
    root_paths = DEPENDABOT_EXCLUDE[ecosystem]
    wanted = list(root_paths)
    directories = _strings(_node_value(entry, "directory")) + _strings(_node_value(entry, "directories"))
    for directory in directories:
        base = directory.strip().strip("/")
        if "*" in base or not base or _inside_copy(directory):
            continue
        wanted += [p[len(base) + 1:] for p in root_paths if p.startswith(f"{base}/")]
    return list(dict.fromkeys(wanted))


def _alias_or_anchor(lines, key):
    """Whether the value after `key:` on its line is an alias or carries an anchor."""
    rest = lines[key.start_mark.line][key.end_mark.column:].lstrip()
    return rest.startswith(":") and rest[1:].lstrip().startswith(("&", "*"))


def dependabot_problems(text, where=DEPENDABOT[0]):
    """Why this Dependabot configuration would open pull requests against the
    installed copy, as messages (empty: it would not)."""
    import yaml
    try:
        entries = dependabot_updates(text)
    except yaml.YAMLError as error:
        return [f"{where}: not YAML ({error.__class__.__name__}); cannot tell whether Dependabot scans {VENDOR}/"]
    problems = []
    for index, ecosystem, entry in entries:
        wanted = DEPENDABOT_EXCLUDE.get(ecosystem)
        if wanted is None:
            continue
        directories = _strings(_node_value(entry, "directory")) + _strings(_node_value(entry, "directories"))
        inside = [d for d in directories if _inside_copy(d)]
        if inside:
            problems.append(f"{where}: updates[{index}] ({ecosystem}) lists {', '.join(inside)}, inside the "
                            f"installed copy: remove {'it' if len(inside) == 1 else 'them'} (rab's own "
                            "Dependabot updates those pins; reinstall to pick them up)")
        for directory in directories:
            if _globs_into_copy(directory):
                problems.append(f"{where}: updates[{index}] ({ecosystem}) has the directories glob {directory}, "
                                f"which reaches into {VENDOR}/; exclude-paths may not exclude it (GitHub reads "
                                "them relative to each matched directory): list the directories instead")
        wanted = wanted_exclusions(ecosystem, entry)
        missing = [p for p in wanted if p not in _strings(_node_value(entry, "exclude-paths"))]
        if missing:
            problems.append(f"{where}: updates[{index}] ({ecosystem}) would scan the installed copy: add "
                            f"{', '.join(missing)} to its exclude-paths (release.py install does)")
    return problems


def exclude_vendored(text):
    """`text` with every entry of an ecosystem in DEPENDABOT_EXCLUDE excluding
    the installed copy, edited in place (comments, order and other entries are
    kept), and what was changed, as lines. An entry written in flow style
    (`- {package-ecosystem: pip, ...}`) is left alone and reported."""
    import yaml
    lines = text.splitlines(keepends=True)
    if lines and not lines[-1].endswith("\n"):
        lines[-1] += "\n"
    edits, changes = [], []  # (line index, new lines, whether they replace that line)
    for index, ecosystem, entry in dependabot_updates(text):
        if ecosystem not in DEPENDABOT_EXCLUDE:
            continue
        # A directory inside the copy is there only to scan it, which
        # exclude-paths cannot undo: drop it from a block list that keeps others.
        listed = _node_value(entry, "directories")
        if listed is not None and not entry.flow_style and not isinstance(listed.value, str) \
                and not listed.flow_style:
            inside = [item for item in listed.value if isinstance(item.value, str) and _inside_copy(item.value)]
            if inside and len(inside) < len(listed.value) \
                    and all(re.match(r"^\s*-\s+\S+\s*(#.*)?$", lines[i.start_mark.line]) for i in inside):
                edits += [(item.start_mark.line, [], True) for item in inside]
                changes.append(f"updates[{index}] ({ecosystem}): directories -= "
                               f"{', '.join(i.value for i in inside)} (inside the installed copy)")
        node = _node_value(entry, "exclude-paths")
        have = _strings(node)
        missing = [p for p in wanted_exclusions(ecosystem, entry) if p not in have]
        if not missing:
            continue
        what = f"updates[{index}] ({ecosystem}): exclude-paths += {', '.join(missing)}"
        if entry.flow_style:
            changes.append(f"left updates[{index}] ({ecosystem}) alone: it is written in flow style; add "
                           f"{', '.join(missing)} to its exclude-paths by hand")
            continue
        key = next((k for k, _ in entry.value if getattr(k, "value", None) == "exclude-paths"), None)
        if key is not None and _alias_or_anchor(lines, key):
            # Shared with other entries (&anchor / *alias): an edit here changes them too, or breaks them.
            changes.append(f"left updates[{index}] ({ecosystem}) alone: its exclude-paths is a YAML anchor or "
                           f"alias; add {', '.join(missing)} by hand")
            continue
        if node is None:
            # A new key, after the entry's package-ecosystem line, at its indent.
            eco_key = next(k for k, _ in entry.value if getattr(k, "value", None) == "package-ecosystem")
            indent = " " * eco_key.start_mark.column
            block = [f"{indent}exclude-paths:  {DEPENDABOT_COMMENT}\n"]
            block += [f'{indent}  - "{p}"\n' for p in missing]
            edits.append((_node_value(entry, "package-ecosystem").end_mark.line + 1, block, False))
        elif isinstance(node.value, str) or node.flow_style or not node.value:
            # One string or [a, b]: rewrite the value as a flow list, in place.
            start, end = node.start_mark, node.end_mark
            if start.line != end.line:
                changes.append(f"left updates[{index}] ({ecosystem}) alone: its exclude-paths spans lines; add "
                               f"{', '.join(missing)} by hand")
                continue
            items = ", ".join(f'"{p}"' for p in have + missing)
            line = lines[start.line]
            edits.append((start.line, [line[:start.column] + f"[{items}]" + line[end.column:]], True))
        else:
            last = node.value[-1]
            prefix = re.match(r"^(\s*-\s+)", lines[last.start_mark.line])
            prefix = prefix[1] if prefix else " " * max(last.start_mark.column - 2, 0) + "- "
            edits.append((last.end_mark.line + 1, [f'{prefix}"{p}"\n' for p in missing], False))
        changes.append(what)
    for at, block, replace in sorted(edits, key=lambda e: e[0], reverse=True):
        lines[at:at + 1 if replace else at] = block
    edited = "".join(lines)
    try:
        yaml.safe_load(edited)
    except yaml.YAMLError as error:
        # Never write a configuration Dependabot cannot read.
        return text, [f"left the file alone: the edit would not be valid YAML ({error.__class__.__name__}); "
                      f"exclude {VENDOR}/** from its github-actions, pip and npm entries by hand"]
    return edited, changes


def dependabot_ecosystems(target):
    """The ecosystems of DEPENDABOT_EXCLUDE the repository's own files are in."""
    target = Path(target)
    found = []
    workflows = target / ".github" / "workflows"
    own = [w for w in (sorted(workflows.glob("*.y*ml")) if workflows.is_dir() else ())
           if w.name != PurePosixPath(BUILD_WORKFLOW).name]
    if own or (target / "action.yml").is_file() or (target / "action.yaml").is_file():
        found.append("github-actions")
    for pattern in PIP_FILES:
        if any(VENDOR not in p.relative_to(target).as_posix() and ".git/" not in p.relative_to(target).as_posix()
               for p in target.glob(pattern)):
            found.append("pip")
            break
    if (target / "package.json").is_file():
        found.append("npm")
    return found


def minimal_dependabot(ecosystems):
    """A dependabot.yml with one weekly entry per ecosystem, each excluding the copy."""
    text = ("# Written by rab's release.py install. Dependabot keeps this repository's own\n"
            "# dependencies current; the installed copy under .github/rab/ (and\n"
            "# .github/workflows/rab-build.yml) is excluded: it changes only by reinstalling,\n"
            "# and rab's own Dependabot updates its pins.\n"
            "version: 2\nupdates:\n")
    for ecosystem in ecosystems:
        text += (f"  - package-ecosystem: {ecosystem}\n    directory: \"/\"\n    schedule:\n      interval: weekly\n"
                 f"    exclude-paths:  {DEPENDABOT_COMMENT}\n")
        text += "".join(f'      - "{p}"\n' for p in DEPENDABOT_EXCLUDE[ecosystem])
    return text


def dependabot_warnings(target):
    """`check`'s warnings: the Dependabot configuration would scan the
    installed copy. None without an installed copy or a configuration."""
    target = Path(target)
    path = dependabot_path(target)
    if path is None or not (target / VENDOR).is_dir():
        return []
    return dependabot_problems(path.read_text(encoding="utf-8"), path.relative_to(target).as_posix())


def install_dependabot(target):
    """Keep the repository's Dependabot off the installed copy: edit its
    configuration, or write a minimal one when it has none and its own files
    are in an ecosystem Dependabot updates. Returns (path written or None, lines)."""
    target = Path(target)
    path = dependabot_path(target)
    if path is None:
        ecosystems = dependabot_ecosystems(target)
        if not ecosystems:
            return None, []
        path = target / DEPENDABOT[0]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(minimal_dependabot(ecosystems), encoding="utf-8")
        return DEPENDABOT[0], [f"wrote {DEPENDABOT[0]} ({', '.join(ecosystems)}, weekly), excluding {VENDOR}/"]
    name = path.relative_to(target).as_posix()
    text = path.read_text(encoding="utf-8")
    import yaml
    try:
        edited, changes = exclude_vendored(text)
    except yaml.YAMLError:
        return None, [f"left {name} alone: it is not YAML; exclude {VENDOR}/** from its github-actions, pip and npm "
                      "entries by hand"]
    lines = [f"{name}: {line}" for line in changes]
    # What the edit could not fix (a directory inside the copy, a glob into it), from check's warnings.
    lines += [f"{name}: {p.split(': ', 1)[1]}" for p in dependabot_problems(edited, name)
              if "inside the installed copy" in p or "directories glob" in p]
    if edited != text:
        path.write_text(edited, encoding="utf-8")
        return name, lines
    return None, lines



# ---------------------------------------------------------------------------
# Is the installed copy the latest release? (`status`). rab's pins are updated
# here, by rab's own Dependabot; a repository picks them up by reinstalling.

KIT_REPOSITORY = "buchochelliq-labs/release-asset-bundle"


def public_api(path):
    """The JSON of a GET on GitHub's REST API. No token is needed (the
    unauthenticated limit is 60 requests an hour); GH_TOKEN or GITHUB_TOKEN,
    when set, raises it."""
    headers = {"User-Agent": USER_AGENT, "Accept": "application/vnd.github+json",
               "X-GitHub-Api-Version": "2022-11-28"}
    if token := os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN"):
        headers["Authorization"] = f"Bearer {token}"
    with urlopen(Request(f"https://api.github.com{path}", headers=headers), timeout=20) as response:
        return json.loads(response.read())


def git_blob_sha(data):
    """The id git (and GitHub's trees API) gives a file's bytes."""
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def release_key(version):
    """((major, minor, patch), commits after it) of a tag or `git describe`
    (v2.3.0, v2.3.0-4-gabc1234-dirty), or None for anything else."""
    match = re.match(r"v?(\d+)\.(\d+)\.(\d+)(?:-(\d+)-g[0-9a-f]+)?(?:-dirty)?$", version or "")
    return ((int(match[1]), int(match[2]), int(match[3])), int(match[4] or 0)) if match else None


def latest_lines(target=None, fetch=public_api, offline_mode=None):
    """Whether the installed copy is behind rab's latest release, and which of
    its files (the script, actions, workflow and pinned requirements) differ
    from that release's: two GitHub API requests. Offline, or when GitHub does
    not answer, it says so and checks nothing."""
    target = Path(target) if target else root()
    try:
        manifest = json.loads((target / MANIFEST).read_text(encoding="utf-8"))
    except FileNotFoundError:
        return [f"rab: no installed copy ({MANIFEST} is missing)"]
    installed = manifest.get("version", "?")
    if offline() if offline_mode is None else offline_mode:
        return [f"rab {installed} installed; not compared with the latest release (offline)"]
    try:
        tag = fetch(f"/repos/{KIT_REPOSITORY}/releases/latest")["tag_name"]
        tree = fetch(f"/repos/{KIT_REPOSITORY}/git/trees/{quote(tag)}?recursive=1")
        blobs = {entry["path"]: entry["sha"] for entry in tree["tree"] if entry.get("type") == "blob"}
    except (OSError, ValueError, KeyError, TypeError) as error:  # URLError and HTTPError are OSErrors
        reason = getattr(error, "reason", None) or error.__class__.__name__
        return [f"rab {installed} installed; GitHub did not say which release is the latest ({reason}): "
                "not compared"]
    layout = kit_layout(blobs)
    differ = []
    for path, kit_path in layout.items():
        file = target / path
        if not file.is_file():
            differ.append(f"{path} (new in {tag})")
        elif git_blob_sha(file.read_bytes()) != blobs[kit_path]:
            differ.append(path)
    differ += [f"{path} (not in {tag})" for path in manifest.get("files", {}) if path not in layout]
    mine, latest = release_key(installed), release_key(tag)
    behind = mine is not None and latest is not None and mine[0] < latest[0]
    if behind:
        lines = [f"rab {installed} installed; {tag} is the latest release: install it again from a checkout of "
                 f"{tag} (git -C ../release-asset-bundle checkout {tag}, then release.py install)"]
    elif not differ:
        return [f"rab {installed} installed; {tag} is the latest release, and the copy matches it"]
    else:
        lines = [f"rab {installed} installed; {tag} is the latest release"]
    if differ:
        lines.append(f"  files that differ from {tag}:")
        lines += [f"    {path}" for path in differ]
    if tree.get("truncated"):
        lines.append("  (GitHub truncated the tree: the list may be incomplete)")
    return lines


# ---------------------------------------------------------------------------
# Tagging (person)


def releases_tagged(existing, release_tag_pattern):
    """{commit: Release} for commits carrying a release tag."""
    found = {}
    for name, commit in existing.items():
        if re.fullmatch(release_tag_pattern, name):
            try:
                found[commit] = load(files_at(commit))
            except (subprocess.CalledProcessError, ValueError, tomllib.TOMLDecodeError):
                continue  # not a release of the kit (from before adoption): not resumed
    return found


def resolve(commit, wanted, remote, existing, binds, published, finishing=None):
    """The commit to release: --commit; else where an unfinished release
    (--release, or the newest tagged) was started; else, for --release, the
    last commit on the default branch naming it; else HEAD. A release is
    unfinished while a package is unpublished, or while `finishing(release,
    commit)` says a channel made from a published one is not done."""
    if commit:
        return git("rev-parse", "--verify", f"{commit}^{{commit}}"), "--commit"
    here = load(files_on_disk())
    pattern = re.escape(here.tag_format).replace(r"\{release\}", ".+")
    have_commits(existing, remote)
    tagged = releases_tagged(existing, pattern)
    target = wanted or max((r.name for r in tagged.values()), key=version_key, default=None)
    for candidate, release in tagged.items():
        if release.name != target:
            continue
        mine = [p for p in release.packages if existing.get(p.tag) == candidate]
        if not any(binds(p, candidate) for p in mine) or split_from(release, existing, candidate, binds):
            continue
        if wanted or any(not published(p) for p in release.packages) or (finishing and finishing(release, candidate)):
            return candidate, f"release {target} is already tagged there"
    if wanted:
        branch = here.branch
        for candidate in git("rev-list", "--first-parent", f"{remote}/{branch}").splitlines():
            try:
                name = load(files_at(candidate)).name
            except (subprocess.CalledProcessError, ValueError, tomllib.TOMLDecodeError):
                break
            if name == wanted:
                return candidate, f"the last commit on {remote}/{branch} naming release {wanted}"
            if version_key(name) < version_key(wanted):
                break
        raise RuntimeError(f"no commit on {remote}/{branch} names release {wanted}")
    return git("rev-parse", "--verify", "HEAD^{commit}"), "the local checkout (HEAD)"


def local_tag(name):
    return subprocess.run(["git", "rev-parse", "--verify", "--quiet", f"refs/tags/{name}^{{commit}}"],
                          cwd=root(), text=True, capture_output=True).stdout.strip()


def wait_for(tag_name, packages, timeout, status=published_on, run=run_of, sleep=time.sleep, stale=None,
             channels=(), channel_status=None, settle=10):
    """Return once the release run succeeded and every package is published.
    `channels` are (package, channel) pairs made from a release; once the rest
    is done they are polled up to `settle` more times, and any not done then is
    named (a run that succeeds without finishing one, e.g. Homebrew without a
    tap token, is not waited on for hours)."""
    deadline = time.monotonic() + timeout
    while True:
        missing = [p for p in packages if not status(p)]
        latest = run(tag_name)
        if latest and latest["url"] == stale:
            latest = None
        if latest and latest["status"] == "completed" and latest["conclusion"] != "success":
            raise RuntimeError(f"the {tag_name} run ended {latest['conclusion']}: {latest['url']} "
                               f"({len(packages) - len(missing)} of {len(packages)} published). Fix the cause, "
                               "then run `release.py tag` again: it pushes the tag again and the new run "
                               "publishes only what is still due.")
        if not missing and (latest is None or latest["status"] == "completed"):
            unfinished = [(p, c, state) for p, c in channels if (state := channel_status(p, c)) not in DONE]
            # A terminal state will not change by waiting.
            if any(s not in TERMINAL for _, _, s in unfinished) and settle > 0 and time.monotonic() <= deadline:
                settle -= 1
                sleep(30)
                continue
            print(f"{tag_name}: published " + ", ".join(str(p) for p in packages), flush=True)
            for package, channel, state in unfinished:
                if state in TERMINAL:
                    print(f"note   {channel} of {package} is {TERMINAL[state]}", flush=True)
                    continue
                print(f"note   {channel} of {package} is {state}, not done: see the run's publish-{channel} job. "
                      "Fix the cause (a missing token or a rejected package), then run `release.py tag` again "
                      f"to finish it.", flush=True)
            return
        if time.monotonic() > deadline:
            still = latest and latest["status"] != "completed"
            raise RuntimeError(f"not published within {timeout // 60} minutes: "
                               + ", ".join(str(p) for p in missing)
                               + (f". The run is still going ({latest['url']}); run `release.py tag` again "
                                  "to keep waiting: it changes nothing while the run is live." if still else ""))
        sleep(30)


def tag(commit=None, remote="origin", timeout=10800, dry_run=False, wanted=None,
        status=published_on, run=run_of, wait=wait_for, channel_status=channel_state):
    """Tag the release on its commit and wait for it to be published. A
    published package whose derived channels (Homebrew, Chocolatey) are not
    done is finished: the release tag is pushed again with only them due."""
    existing = remote_tags(remote)

    def binds(package, tagged):
        # A tag elsewhere holds the release there unless its run provably
        # published nothing; then the tag is moved.
        return status(package) or not dead(run(release_at(tagged, package).tag), tagged)

    def carried_to(sha):
        # The commit the release tag on `sha` was carried from, if it was.
        name = release_at(sha).tag
        if existing.get(name) != sha:
            return None
        ref = f"refs/tags/{name}"
        git("fetch", "--quiet", "--no-tags", remote, f"+{ref}:{ref}")
        return trailers(name).get("Carried-from")

    asked = [bool(commit)]  # carrying was asked for: --commit, or HEAD fixes the tagged commit

    def carries(tagged, sha):
        # Asked for by --commit (or HEAD's fix, below) only: a release whose run at `tagged` stopped
        # (ended without success, so nothing is uploading) is finished from
        # `sha`, a later commit. The split check has proved that every package
        # tagged there ships the same files here; its published packages keep
        # their records there, the rest are tagged here. Once carried, the
        # release tag on `sha` records it, and a later `tag` keeps finishing
        # it there (with or without --commit) while no run is live.
        if tagged == sha or subprocess.run(["git", "merge-base", "--is-ancestor", tagged, sha],
                                           cwd=root()).returncode:
            return False
        if carried_to(sha) == tagged:
            latest = run(release_at(sha).tag)
            return bool(latest and latest["head_sha"] == sha and latest["status"] == "completed")
        if not asked[0]:
            return False  # nothing to read on `tagged` (it may predate rab.yml)
        latest = run(release_at(tagged).tag)
        return bool(latest and latest["head_sha"] == tagged and latest["status"] == "completed"
                    and latest["conclusion"] != "success")

    here = load(files_on_disk())
    unpublished = [p for p in here.packages if not status(p)]
    if foreign := not_its_own(here, existing, None, remote, unpublished):
        raise RuntimeError(foreign_error(foreign, existing))

    def finishing(release, candidate):
        # A newer release on HEAD replaces an older one's formula and package:
        # going back to finish them would publish a downgrade.
        pending = {p: c for p in release.packages if existing.get(p.tag) == candidate and status(p)
                   and (c := pending_channels(p, lambda q, ch: channel_status(q, ch, candidate)))}
        if pending and version_key(here.name) > version_key(release.name):
            print(f"note   release {release.name} has channels not done ("
                  + "; ".join(f"{p}: {', '.join(c)}" for p, c in pending.items())
                  + f"), but HEAD names release {here.name}: run `tag --release {release.name}` to finish them",
                  flush=True)
            return False
        return bool(pending)

    sha, why = resolve(commit, wanted, remote, existing, binds, status, finishing)
    read = files_at(sha)
    release = load(read)
    if subprocess.run(["git", "merge-base", "--is-ancestor", sha, f"{remote}/{release.branch}"],
                      cwd=root()).returncode:
        raise RuntimeError(f"{sha[:12]} is not on {remote}/{release.branch} as last fetched: release from the "
                           "default branch after the release PR merges (git fetch first)")
    if errors := check(read):
        message = f"{CONFIG} at {sha[:12]} disagrees with the repository:\n  " + "\n  ".join(errors)
        head = git("rev-parse", "--verify", "HEAD^{commit}")
        later = (not commit and head != sha
                 and not subprocess.run(["git", "merge-base", "--is-ancestor", sha, head], cwd=root()).returncode)
        if later and load(files_at(head)).name == release.name and not check(files_at(head)) and not subprocess.run(
                ["git", "merge-base", "--is-ancestor", head, f"{remote}/{release.branch}"], cwd=root()).returncode:
            # `tag` went back to where the release is tagged, and its files fail
            # the check, but HEAD (on the default branch, the same release) fixes
            # them: finish the release from HEAD. The split check below still
            # proves every package ships the same files there, and carrying
            # still needs the run at the tagged commit to have stopped.
            print(f"note   {CONFIG} at {sha[:12]} fails the check; HEAD {head[:12]} fixes it, so release "
                  f"{release.name} is finished from HEAD", flush=True)
            sha, why, read = head, f"HEAD fixes {CONFIG} at {sha[:12]}", files_at(head)
            release = load(read)
            asked[0] = True
        else:
            if later:
                message += (f"\nRelease {release.name} is tagged at {sha[:12]} ({why}), and those are its files. "
                            f"If a later commit fixes this without changing what the packages ship, finish the "
                            f"release from there: release.py tag --commit {head[:12]}")
            raise RuntimeError(message)
    have_commits(existing, remote)
    if split := split_from(release, existing, sha, binds):
        raise RuntimeError(split_error(sha, split))
    print(f"Release {release.name} from {sha} ({why})", flush=True)

    deletions, records, due, channels, carried = [], [], [], {}, None
    for package in release.packages:
        if status(package):
            # Its upload is done; the channels made from it may not be. They
            # are finished from the commit it was released from, or from a
            # later one the release is carried to.
            pending, ended = {}, {}
            tagged = existing.get(package.tag)
            if tagged and (tagged == sha or carries(tagged, sha)):
                if tagged != sha:
                    carried = tagged
                pending = pending_channels(package, lambda p, c: channel_status(p, c, sha), ended)
            for channel, state in ended.items():
                print(f"note   {channel} of {package} is {TERMINAL[state]}; not retried", flush=True)
            if not pending:
                print(f"skip   {package.tag}: {package} is already published", flush=True)
                continue
            print(f"finish {package.tag}: {package} is published; "
                  + ", ".join(f"{c} is {state} ({RETRY[c]})" for c, state in pending.items()), flush=True)
            due.append(package)
            channels[package] = list(pending)
            continue
        tagged = existing.get(package.tag)
        if tagged and tagged != sha:
            if binds(package, tagged) and carries(tagged, sha):
                print(f"carry  {package.tag}: the release run at {tagged[:12]} stopped before publishing it; "
                      f"{sha[:12]} ships the same files", flush=True)
                deletions.append(package.tag)
                tagged, carried = None, tagged
            elif binds(package, tagged):
                # Tagged elsewhere, shipping the same files (the split check
                # passed), and its run there may publish it: wait for that run.
                print(f"wait   {package.tag}: tagged at {tagged[:12]}, which ships the same files; "
                      "waiting for its release run", flush=True)
                if not dry_run:
                    wait(release_at(tagged, package).tag, [package], timeout, status)
                continue
            else:
                print(f"move   {package.tag}: the release run at {tagged[:12]} published nothing", flush=True)
                deletions.append(package.tag)
                tagged = None
        if tagged:
            print(f"keep   {package.tag}: already tagged here", flush=True)
        else:
            print(f"tag    {package.tag} at {sha[:12]} (a record)", flush=True)
            records.append((package.tag, tag_message(str(package), release, sha)))
        due.append(package)
        channels[package] = channels_of(package)
    if not due:
        print(f"Every package of release {release.name} is published.")
        return

    start, stale = None, None
    tagged = existing.get(release.tag)
    latest = run(release.tag) if tagged else None
    if tagged and tagged != sha:
        if dead(latest, tagged):
            print(f"move   {release.tag}: its run at {tagged[:12]} ended {latest['conclusion']} before publishing",
                  flush=True)
        elif carries(tagged, sha):
            print(f"carry  {release.tag}: its run at {tagged[:12]} ended {latest['conclusion']}; the release is "
                  f"finished from {sha[:12]}", flush=True)
            carried = tagged
        else:
            raise RuntimeError(f"{release.tag} is on {tagged[:12]}, not {sha[:12]}, and its run there may have "
                               f"published: release from that commit (--commit {tagged[:12]}) or wait for it")
        deletions.append(release.tag)
        tagged = None
    elif tagged and latest and latest["status"] == "completed" and (
            latest["conclusion"] != "success" or all(status(p) for p in due)):
        # A run that succeeded is run again only to finish derived channels:
        # everything due is published, so the new run uploads nothing else.
        print(f"retag  {release.tag}: its run ended {latest['conclusion']}; the new run publishes only what "
              "is still due", flush=True)
        deletions.append(release.tag)
        stale, tagged = latest["url"], None
    if tagged:
        print(f"wait   {release.tag}: already tagged here", flush=True)
    else:
        subjects = "".join(f"{p}\n" if channels[p] == channels_of(p) else f"{p}: {', '.join(channels[p])}\n"
                           for p in due)
        start = (release.tag, tag_message(f"Release {release.name}\n\n{subjects}".rstrip(), release, sha, carried))
        print(f"tag    {release.tag} at {sha[:12]} (starts the release run: "
              + ", ".join(p.name if channels[p] == channels_of(p) else f"{p.name} ({', '.join(channels[p])})"
                          for p in due) + ")", flush=True)

    if dry_run:
        print("Dry run: nothing was tagged.")
        return
    if deletions:
        git("push", "--atomic", remote, *(f":refs/tags/{t}" for t in deletions), capture=False)
    for tag_name, message in records + ([start] if start else []):
        if local_tag(tag_name):
            git("tag", "-d", tag_name)
        git("tag", "-a", tag_name, "-m", message, sha)
    # Records first, in one atomic push; then the release tag alone, since
    # GitHub starts no workflow for a push of more than three tags.
    if records:
        git("push", "--atomic", remote, *(f"refs/tags/{t}" for t, _ in records), capture=False)
    if start:
        git("push", remote, f"refs/tags/{start[0]}", capture=False)
        print(f"pushed {start[0]}; waiting for the release run", flush=True)
    wait(release.tag, due, timeout, status, stale=stale,
         channels=[(p, c) for p in due for c in channels[p] if c in CHANNEL_KEYS],
         channel_status=lambda p, c: channel_status(p, c, sha))


def status_lines(read=None, status=published_on, remote="origin", channel_status=channel_state):
    release = load(read or files_on_disk())
    try:
        existing = remote_tags(remote)
    except subprocess.CalledProcessError:
        existing = {}
    lines = [f"Release {release.name} (tag {release.tag}: "
             f"{existing[release.tag][:12] if release.tag in existing else 'not tagged'})"]
    for package in release.packages:
        tagged = existing.get(package.tag)
        published = status(package)
        lines.append(f"  {str(package):<48} {package.tag:<28} "
                     f"{'tagged ' + tagged[:12] if tagged else 'untagged':<20} "
                     f"{'published' if published else 'due'}")
        # The channels made from its release: due until it is out, then read live.
        for channel in channels_of(package)[1:]:
            state = channel_status(package, channel, tagged) if published else "due"
            lines.append(f"    {channel:<46} {RETRY[channel]:<49} {state_text(state)}")
    return lines


# ---------------------------------------------------------------------------
# Estate releases: several repositories, released from one manifest
#
# `release.py estate ...` releases packages that live in other repositories,
# in order, from a JSON manifest (release.json) that lists them and holds their
# *pins*: the release-branch CI run, source commit and exact artifact bytes each
# one ships. Nothing is rebuilt. Each package's own publish.yml still publishes
# (Trusted Publishing and Marketplace tokens stay in that repository); `estate
# release` creates its tag and dispatches that workflow with every pin as an
# input.
#
# An orchestrated release is told apart from a repo release (a maintainer
# pushing a tag in the package's repository, which keeps working) by the tag:
# the orchestrator creates an *annotated* tag whose message ends in
# `Release-Orchestrator: <run URL>`. A package's publish.yml only reads that
# marker, in the shell step estate/release_mode_step.sh, which it must embed
# verbatim (`estate plan` and `estate release` check; `estate step` writes it).
# Ported from buchochelliq-labs/intentumdiff-release's orchestrate.py, which
# shipped intentumdiff-python 0.0.3b2; its behaviour is unchanged.

ESTATE_MANIFEST = "release.json"
ESTATE_STEP = KIT / "estate" / "release_mode_step.sh"
ESTATE_CONTRACT = "intentumdiff-release-contract: 1"
ESTATE_STEP_NAME = "name: Read the tag's Release-Orchestrator marker"
ESTATE_ORCHESTRATOR = "buchochelliq-labs/intentumdiff-release"
ESTATE_ORCHESTRATOR_RUN = re.compile(
    r"^https://github\.com/" + re.escape(ESTATE_ORCHESTRATOR) + r"/actions/runs/[0-9]+(?:/attempts/[0-9]+)?$")
ESTATE_TRAILER = re.compile(r"^Release-Orchestrator:[ \t]*(\S+)[ \t]*$", re.MULTILINE)
HEX40 = re.compile(r"^[0-9a-f]{40}$")
HEX64 = re.compile(r"^[0-9a-f]{64}$")
ESTATE_VERSION = re.compile(r"^(\d+\.\d+\.\d+)(?:(?:a|b|rc)\d+)?$")


class EstateError(RuntimeError):
    """Refuse: something does not match what was reviewed."""


class EstateNotFound(EstateError):
    pass


def require(condition, message):
    if not condition:
        raise EstateError(message)


class EstateGitHub:
    """The GitHub REST API with JSON in and out, with the token every rab command
    reads (GH_TOKEN or GITHUB_TOKEN, else `gh auth token`). Tests replace it with
    a fake of the same shape."""

    def __init__(self):
        self._token = None

    def token(self):
        if self._token is None:
            self._token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN") or gh_token()
            if not self._token:
                raise EstateError("estate needs a GitHub token in GH_TOKEN (in Actions, the release App's); "
                                  "at a terminal, `gh auth login` gives one")
        return self._token

    def _request(self, method, path, body=None, accept="application/vnd.github+json", follow=True):
        headers = {"User-Agent": USER_AGENT, "Accept": accept, "Authorization": f"Bearer {self.token()}",
                   "X-GitHub-Api-Version": "2022-11-28"}
        data = None
        if body is not None:
            data = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        request = Request(f"https://api.github.com/{path}", data=data, method=method, headers=headers)
        opener = build_opener() if follow else build_opener(_NoRedirect)
        try:
            with opener.open(request, timeout=120) as response:
                return response.status, dict(response.headers), response.read()
        except HTTPError as error:
            return error.code, dict(error.headers or {}), error.read()
        except URLError as error:
            raise EstateError(f"GitHub API {method} {path}: {error.reason}") from None

    @staticmethod
    def _refuse(method, path, status, body):
        if status == 404:
            raise EstateNotFound(f"GitHub API {method} {path}: HTTP 404")
        try:
            message = json.loads(body).get("message") or ""
        except (ValueError, AttributeError):
            message = body[:200].decode(errors="replace")
        raise EstateError(f"GitHub API {method} {path}: HTTP {status} {message}".rstrip())

    def get(self, path):
        status, _, body = self._request("GET", path)
        if status != 200:
            self._refuse("GET", path, status, body)
        return json.loads(body or b"{}")

    def post(self, path, body):
        status, _, out = self._request("POST", path, body)
        if not 200 <= status < 300:
            self._refuse("POST", path, status, out)
        return json.loads(out) if out.strip() else {}

    def download(self, path):
        """An artifact's archive: the API answers with a signed URL, fetched without the token."""
        status, headers, body = self._request("GET", path, follow=False)
        location = {k.lower(): v for k, v in headers.items()}.get("location")
        if status in (301, 302, 303, 307, 308) and location:
            return download(location)
        if status != 200:
            self._refuse("GET", path, status, body)
        return body

    def raw(self, path):
        status, _, body = self._request("GET", path, accept="application/vnd.github.raw")
        if status != 200:
            self._refuse("GET", path, status, body)
        return body


def estate_http_json(url):
    """GET a public JSON document; None on 404."""
    request = Request(url, headers={"Accept": "application/json", "User-Agent": USER_AGENT})
    try:
        with urlopen(request, timeout=30) as response:
            return json.load(response)
    except HTTPError as error:
        if error.code == 404:
            return None
        raise


# The manifest


def estate_load(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    estate_check(data)
    return data


def estate_save(data, path):
    estate_check(data)
    Path(path).write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def rc_branch(package):
    if package.get("rc_branch"):
        return package["rc_branch"]
    match = ESTATE_VERSION.match(package["version"])
    require(match is not None, f"{package['name']}: unsupported version {package['version']!r}")
    return f"release/v{match.group(1)}-rc"


def estate_check(data):
    require(isinstance(data.get("release"), str) and data["release"], "release.json: 'release' missing")
    packages = data.get("packages")
    require(isinstance(packages, list) and packages, "release.json: no packages")
    seen = set()
    for package in packages:
        name = package.get("name")
        require(isinstance(name, str) and name and name not in seen, f"release.json: bad or duplicate name {name!r}")
        seen.add(name)
        for key in ("repo", "kind", "version", "tag", "branch", "workflow"):
            require(isinstance(package.get(key), str) and package[key], f"{name}: '{key}' missing")
        require(package["kind"] in ESTATE_KIND, f"{name}: kind must be one of {tuple(ESTATE_KIND)}")
        require(re.fullmatch(r"buchochelliq-labs/[A-Za-z0-9._-]+", package["repo"]) is not None,
                f"{name}: repo must be in buchochelliq-labs")
        require(ESTATE_VERSION.match(package["version"]) is not None, f"{name}: unsupported version")
        require(package["tag"] == f"v{package['version']}", f"{name}: tag must be v<version>")
        if package["kind"] == "vsix":
            # Without a listing to read back, a published release could never be confirmed:
            # refuse here, before any tag or dispatch, not after publishing.
            require(isinstance(package.get("open_vsx"), str)
                    and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*/[A-Za-z0-9][A-Za-z0-9._-]*", package["open_vsx"]) is not None,
                    f"{name}: a vsix package needs 'open_vsx' (publisher/name) to verify its release")
        pins = package.get("pins")
        if pins is not None:
            ESTATE_KIND[package["kind"]].check_pins(name, pins)


# Checks every package kind makes


def successful_run(gh, package, run_id, workflow_name):
    repo = package["repo"]
    run = gh.get(f"repos/{repo}/actions/runs/{run_id}")
    require(run.get("name") == workflow_name,
            f"{package['name']}: run {run_id} is {run.get('name')!r}, not {workflow_name!r}")
    require(run.get("event") == "push", f"{package['name']}: run {run_id} was not a push to the release branch")
    branch = rc_branch(package)
    require(run.get("head_branch") == branch,
            f"{package['name']}: run {run_id} tested {run.get('head_branch')!r}, not {branch}")
    require(run.get("status") == "completed" and run.get("conclusion") == "success",
            f"{package['name']}: run {run_id} did not succeed ({run.get('status')}/{run.get('conclusion')})")
    jobs = gh.get(f"repos/{repo}/actions/runs/{run_id}/jobs?per_page=100").get("jobs", [])
    failed = [j.get("name") for j in jobs if j.get("conclusion") not in ("success", "skipped")]
    require(jobs and not failed, f"{package['name']}: run {run_id} has jobs that did not pass: {failed}")
    return run


def estate_run_artifacts(gh, repo, run_id):
    return gh.get(f"repos/{repo}/actions/runs/{run_id}/artifacts?per_page=100").get("artifacts", [])


def one_artifact(artifacts, name, where):
    found = [a for a in artifacts if a.get("name") == name]
    require(len(found) == 1, f"{where}: expected exactly one artifact {name!r}, found {len(found)}")
    require(found[0].get("expired") is False, f"{where}: artifact {name!r} has expired")
    return found[0]


def fetch_archive(gh, repo, artifact):
    blob = gh.download(f"repos/{repo}/actions/artifacts/{artifact['id']}/zip")
    recorded = artifact.get("digest") or ""
    if recorded.startswith("sha256:"):
        require(hashlib.sha256(blob).hexdigest() == recorded.split(":", 1)[1],
                f"artifact {artifact['id']}: archive bytes differ from GitHub's recorded digest")
    archive = zipfile.ZipFile(io.BytesIO(blob))
    for name in archive.namelist():
        parts = PurePosixPath(name).parts
        require(not name.startswith("/") and ".." not in parts, f"artifact {artifact['id']}: unsafe path {name!r}")
    return archive


def artifact_alive(gh, repo, artifact_id, run_id, source, name_pattern):
    art = gh.get(f"repos/{repo}/actions/artifacts/{artifact_id}")
    require(re.fullmatch(name_pattern, art.get("name", "")) is not None,
            f"artifact {artifact_id}: unexpected name {art.get('name')!r}")
    require(art.get("expired") is False, f"artifact {artifact_id} has expired: pin a newer run")
    origin = art.get("workflow_run") or {}
    require(origin.get("id") == run_id and origin.get("head_sha") == source,
            f"artifact {artifact_id} is not from run {run_id} at {source[:12]}")


# Package kinds


class PypiWheels:
    """intentumdiff-python: four platform wheels from one release-branch `CI` run."""

    workflow_name = "CI"
    platforms = {
        "ubuntu-latest": r"manylinux[^/]*_x86_64",
        "macos-latest": r"macosx_",
        "windows-latest": r"win_amd64",
        "windows-11-arm": r"win_arm64",
    }
    required_inputs = ("candidate_run_id", "candidate_source_sha", "candidate_core_sha", "candidate_wheels_json")

    @classmethod
    def check_pins(cls, name, pins):
        require(isinstance(pins.get("run_id"), int), f"{name}: pins.run_id must be an integer")
        require(HEX40.match(str(pins.get("source_sha"))) is not None, f"{name}: pins.source_sha must be 40 hex")
        require(HEX40.match(str(pins.get("core_sha"))) is not None, f"{name}: pins.core_sha must be 40 hex")
        wheels = pins.get("wheels")
        require(isinstance(wheels, dict) and set(wheels) == set(cls.platforms),
                f"{name}: pins.wheels must cover {sorted(cls.platforms)}")
        for platform, spec in wheels.items():
            require(isinstance(spec.get("id"), int) and HEX64.match(str(spec.get("sha256"))) is not None,
                    f"{name}: pins.wheels.{platform} needs an integer id and a 64-hex sha256")

    @classmethod
    def pin(cls, gh, package, run_id):
        repo, version = package["repo"], package["version"]
        run = successful_run(gh, package, run_id, cls.workflow_name)
        source = run["head_sha"]
        attempt = int(run.get("run_attempt") or 0)
        require(attempt > 0, f"run {run_id}: no run attempt")
        artifacts = estate_run_artifacts(gh, repo, run_id)
        wheels, cores, notes = {}, set(), []
        dist = re.sub(r"[-.]+", "_", package.get("distribution", package["name"])).lower()
        for platform, tag_pattern in cls.platforms.items():
            artifact = one_artifact(artifacts, f"candidate-evidence-{platform}-{attempt}", f"{package['name']} {platform}")
            archive = fetch_archive(gh, repo, artifact)
            names = archive.namelist()
            found = [n for n in names if n.startswith("dist/") and n.endswith(".whl")]
            require(len(found) == 1, f"{platform}: expected one wheel in the evidence, found {found}")
            wheel = found[0]
            require(PurePosixPath(wheel).name.startswith(f"{dist}-{version}-"), f"{platform}: {wheel} is not {dist} {version}")
            require(re.search(tag_pattern, wheel) is not None, f"{platform}: {wheel} is not a {platform} wheel")
            wheel_sha = hashlib.sha256(archive.read(wheel)).hexdigest()

            def text(member):
                require(member in names, f"{platform}: evidence lacks {member}")
                return archive.read(member).decode().strip()

            require(f"{wheel_sha}  {wheel}" in text("evidence/wheels.sha256").splitlines(),
                    f"{platform}: the wheel's SHA-256 is not the one its own evidence recorded")
            require(text("evidence/python-tested-commit.txt") == source, f"{platform}: evidence tested another commit")
            require(text("evidence/wheel-build-profile.txt") == "release", f"{platform}: not a release-profile wheel")
            cores.add(text("evidence/core-commit.txt"))
            wheels[platform] = {"id": int(artifact["id"]), "sha256": wheel_sha}
            notes.append(f"{platform}: artifact {artifact['id']} {PurePosixPath(wheel).name} sha256 {wheel_sha[:12]}")
        require(len(cores) == 1, f"platforms were built from different core commits: {sorted(cores)}")
        core = cores.pop()
        require(HEX40.match(core) is not None, f"core commit {core!r} is not 40 hex")
        pins = {"run_id": run_id, "source_sha": source, "core_sha": core, "wheels": wheels}
        cls.check_pins(package["name"], pins)
        return pins, [f"run {run_id} ({run.get('head_branch')} at {source[:12]}, core {core[:12]})", *notes]

    @classmethod
    def verify_alive(cls, gh, package):
        pins = package["pins"]
        for platform, spec in pins["wheels"].items():
            artifact_alive(gh, package["repo"], spec["id"], pins["run_id"], pins["source_sha"],
                           rf"candidate-evidence-{re.escape(platform)}-[0-9]+")

    @classmethod
    def inputs(cls, package):
        pins = package["pins"]
        return {
            "candidate_run_id": str(pins["run_id"]),
            "candidate_source_sha": pins["source_sha"],
            "candidate_core_sha": pins["core_sha"],
            "candidate_wheels_json": json.dumps(pins["wheels"], separators=(",", ":"), sort_keys=True),
        }

    @classmethod
    def published(cls, package, fetch=estate_http_json):
        """True: this version is on PyPI with exactly the pinned wheels. None: not yet."""
        name = package.get("distribution", package["name"])
        document = fetch(f"https://pypi.org/pypi/{quote(name)}/{quote(package['version'])}/json")
        if document is None:
            return None
        served = {u["digests"]["sha256"] for u in document.get("urls", []) if u.get("packagetype") == "bdist_wheel"}
        pinned = {spec["sha256"] for spec in package["pins"]["wheels"].values()}
        if not served:
            return None
        require(served == pinned, f"{name} {package['version']} is on PyPI with different wheels than pinned")
        return True


class Vsix:
    """intentumdiff-vscode: the one VSIX that installed-runtime acceptance reviewed,
    and the release media captured from it in the same run."""

    workflow_name = "Packaged extension real-runtime acceptance"
    artifact_name = "rc-candidate-vsix"
    media_name = "rc-release-media"
    required_inputs = ("candidate_run_id", "candidate_artifact_id", "candidate_sha256", "candidate_source_sha",
                       "candidate_media_artifact_id", "candidate_media_sha256")

    @classmethod
    def check_pins(cls, name, pins):
        require(isinstance(pins.get("run_id"), int), f"{name}: pins.run_id must be an integer")
        require(isinstance(pins.get("artifact_id"), int), f"{name}: pins.artifact_id must be an integer")
        require(HEX64.match(str(pins.get("sha256"))) is not None, f"{name}: pins.sha256 must be 64 hex")
        require(HEX40.match(str(pins.get("source_sha"))) is not None, f"{name}: pins.source_sha must be 40 hex")
        require(isinstance(pins.get("media_artifact_id"), int), f"{name}: pins.media_artifact_id must be an integer")
        require(HEX64.match(str(pins.get("media_sha256"))) is not None, f"{name}: pins.media_sha256 must be 64 hex")

    @classmethod
    def media(cls, gh, package, artifacts, run, vsix_sha256):
        """The run's rc-release-media: built by build_release_media.py from this candidate's captures."""
        artifact = one_artifact(artifacts, cls.media_name, package["name"])
        archive = fetch_archive(gh, package["repo"], artifact)
        require("manifest.json" in archive.namelist(), f"{package['name']}: release media has no manifest.json")
        manifest = json.loads(archive.read("manifest.json"))
        require(manifest.get("schema_version") == 2 and manifest.get("status") == "captured"
                and manifest.get("generated_by") == "scripts/build_release_media.py",
                f"{package['name']}: release media was not built by build_release_media.py")
        require(manifest.get("extension_version") == package["version"],
                f"{package['name']}: release media is for another version")
        require(manifest.get("commit") == run["head_sha"], f"{package['name']}: release media is for another commit")
        require(manifest.get("vsix_sha256") == vsix_sha256,
                f"{package['name']}: release media was captured from another VSIX")
        require(manifest.get("workflow_run") == run["id"], f"{package['name']}: release media is from another run")
        for entry in manifest.get("screenshots") or []:
            name = entry.get("screenshot_path", "")
            require(name in archive.namelist() and hashlib.sha256(archive.read(name)).hexdigest() == entry.get("sha256"),
                    f"{package['name']}: release media {name!r} differs from its manifest")
        require(manifest.get("screenshots"), f"{package['name']}: release media has no screenshots")
        media_sha = (artifact.get("digest") or "").split(":", 1)[-1]
        require(HEX64.match(media_sha) is not None, f"{package['name']}: GitHub records no digest for the release media")
        where = f"https://github.com/{package['repo']}/actions/runs/{run['id']}/artifacts/{artifact['id']}"
        return ({"media_artifact_id": int(artifact["id"]), "media_sha256": media_sha},
                f"release media: artifact {artifact['id']}, {len(manifest['screenshots'])} surfaces, sha256 "
                f"{media_sha[:12]}. Pinning approves them: look at every image ({where}) before merging the pin")

    @classmethod
    def pin(cls, gh, package, run_id):
        repo, version = package["repo"], package["version"]
        run = successful_run(gh, package, run_id, cls.workflow_name)
        artifacts = estate_run_artifacts(gh, repo, run_id)
        artifact = one_artifact(artifacts, cls.artifact_name, package["name"])
        archive = fetch_archive(gh, repo, artifact)
        found = [n for n in archive.namelist() if n.endswith(".vsix")]
        expected = f"{package.get('vsix_name', 'intentumdiff')}-{version}.vsix"
        require(found == [expected], f"{package['name']}: expected exactly {expected}, found {found}")
        vsix_sha = hashlib.sha256(archive.read(expected)).hexdigest()
        media, media_note = cls.media(gh, package, artifacts, run, vsix_sha)
        pins = {"run_id": run_id, "artifact_id": int(artifact["id"]), "sha256": vsix_sha,
                "source_sha": run["head_sha"], **media}
        cls.check_pins(package["name"], pins)
        return pins, [f"run {run_id} ({run.get('head_branch')} at {run['head_sha'][:12]})",
                      f"artifact {artifact['id']} {expected} sha256 {vsix_sha[:12]}", media_note]

    @classmethod
    def verify_alive(cls, gh, package):
        pins = package["pins"]
        artifact_alive(gh, package["repo"], pins["artifact_id"], pins["run_id"], pins["source_sha"],
                       re.escape(cls.artifact_name))
        artifact_alive(gh, package["repo"], pins["media_artifact_id"], pins["run_id"], pins["source_sha"],
                       re.escape(cls.media_name))

    @classmethod
    def inputs(cls, package):
        pins = package["pins"]
        return {
            "candidate_run_id": str(pins["run_id"]),
            "candidate_artifact_id": str(pins["artifact_id"]),
            "candidate_sha256": pins["sha256"],
            "candidate_source_sha": pins["source_sha"],
            "candidate_media_artifact_id": str(pins["media_artifact_id"]),
            "candidate_media_sha256": pins["media_sha256"],
        }

    @classmethod
    def published(cls, package, fetch=estate_http_json):
        listing = package.get("open_vsx")
        if not listing:
            return None
        document = fetch(f"https://open-vsx.org/api/{listing}/{quote(package['version'])}")
        return True if document and document.get("version") == package["version"] else None


ESTATE_KIND = {"pypi-wheels": PypiWheels, "vsix": Vsix}


# The release-mode step a package's publish.yml embeds


def estate_step_text():
    return ESTATE_STEP.read_text(encoding="utf-8")


def _step_block(lines):
    """(first, end, indent) of the release-mode step's `run: |` body in a workflow's lines."""
    at = next((i for i, line in enumerate(lines) if line.strip().endswith(ESTATE_STEP_NAME)), None)
    require(at is not None, "no release-mode step")
    # The step ends where the next line at its own indent or less starts (the next step,
    # job or key): the run block must be the named step's own, never a later step's.
    step_indent = len(lines[at]) - len(lines[at].lstrip())
    step_end = next((i for i in range(at + 1, len(lines))
                     if lines[i].strip() and len(lines[i]) - len(lines[i].lstrip()) <= step_indent), len(lines))
    run_at = next((i for i in range(at + 1, step_end) if lines[i].strip() == "run: |"), None)
    require(run_at is not None and run_at + 1 < len(lines), "release-mode step has no run block")
    indent = len(lines[run_at + 1]) - len(lines[run_at + 1].lstrip())
    end = run_at + 1
    while end < len(lines) and not (lines[end].strip() and not lines[end].startswith(" " * indent)):
        end += 1
    while end > run_at + 1 and not lines[end - 1].strip():
        end -= 1
    return run_at + 1, end, indent


def estate_workflow_step(workflow):
    """The release-mode step's shell, as a workflow embeds it (dedented `run: |` block)."""
    lines = workflow.splitlines()
    first, end, indent = _step_block(lines)
    return "\n".join(line[indent:] for line in lines[first:end]) + "\n"


def estate_embed_step(workflow):
    """`workflow` with its release-mode step's body replaced by the canonical step."""
    lines = workflow.splitlines(True)
    first, end, indent = _step_block([line.rstrip("\r\n") for line in lines])
    body = "".join((" " * indent + line) if line.strip() else "\n"
                   for line in estate_step_text().splitlines(True))
    rewritten = "".join(lines[:first]) + body + "".join(lines[end:])
    require(estate_workflow_step(rewritten) == estate_step_text(), "the rewritten step does not read back")
    return rewritten


def release_mode_matches(gh, package, ref):
    """The package's publish.yml must embed rab's release-mode step, verbatim.

    That step reads the Release-Orchestrator line on the tag; without it the package cannot
    tell an orchestrated release from a repo release, so its tag push would publish too.
    """
    try:
        workflow = gh.raw(f"repos/{package['repo']}/contents/.github/workflows/{package['workflow']}?ref={ref}").decode()
    except EstateNotFound:
        raise EstateError(f"{package['name']}: {ref} has no {package['workflow']}") from None
    require(ESTATE_CONTRACT in workflow,
            f"{package['name']}: {package['workflow']} at {ref} does not declare {ESTATE_CONTRACT!r}; "
            "land the release-mode step there first (release.py estate step --workflow)")
    try:
        step = estate_workflow_step(workflow)
    except EstateError as error:
        raise EstateError(f"{package['name']}: {package['workflow']} at {ref}: {error}") from None
    require(step == estate_step_text(),
            f"{package['name']}: the release-mode step in {package['workflow']} at {ref} differs from rab's "
            "estate/release_mode_step.sh (rewrite it with release.py estate step --workflow)")


# Planning and releasing


def estate_tag_message(package, orchestrator_run):
    return (
        f"{package['name']} {package['version']}\n\n"
        f"Released by the IntentumDiff release orchestrator ({ESTATE_ORCHESTRATOR}).\n"
        f"Publishes from that run's dispatch of {package['workflow']}, not from this tag push.\n\n"
        f"Release-Orchestrator: {orchestrator_run}\n"
    )


def existing_tag(gh, package):
    """{'commit', 'orchestrator'} for an existing tag, else None."""
    repo, tag_name = package["repo"], package["tag"]
    try:
        ref = gh.get(f"repos/{repo}/git/ref/tags/{tag_name}")
    except EstateNotFound:
        return None
    target = ref.get("object") or {}
    if target.get("type") == "commit":
        return {"commit": target["sha"], "orchestrator": None}
    require(target.get("type") == "tag", f"{tag_name}: unexpected tag target {target.get('type')!r}")
    tag_object = gh.get(f"repos/{repo}/git/tags/{target['sha']}")
    found = ESTATE_TRAILER.findall(tag_object.get("message", ""))
    return {"commit": (tag_object.get("object") or {}).get("sha"), "orchestrator": found[0] if len(found) == 1 else None}


def tree_of(gh, repo, commit):
    return gh.get(f"repos/{repo}/git/commits/{commit}")["tree"]["sha"]


def estate_plan_package(gh, package):
    """Read-only: the commit to tag and every check a release would make before acting."""
    name = package["name"]
    pins = package.get("pins")
    require(pins is not None, f"{name}: not pinned yet (run: release.py estate pin {name} --run <RC CI run>)")
    kind = ESTATE_KIND[package["kind"]]
    repo = package["repo"]
    head = gh.get(f"repos/{repo}/commits/{package['branch']}")["sha"]
    require(tree_of(gh, repo, head) == tree_of(gh, repo, pins["source_sha"]),
            f"{name}: {package['branch']} ({head[:12]}) does not have the reviewed tree of {pins['source_sha'][:12]}; "
            "merge the release PR (with a merge commit) first")
    release_mode_matches(gh, package, head)
    kind.verify_alive(gh, package)
    found = existing_tag(gh, package)
    if found is not None:
        require(found["orchestrator"] is not None,
                f"{name}: {package['tag']} already exists as a repo release (no Release-Orchestrator line); "
                "it publishes from its own tag push, not from here")
        require(tree_of(gh, repo, found["commit"]) == tree_of(gh, repo, pins["source_sha"]),
                f"{name}: {package['tag']} exists on a commit without the reviewed tree")
    return {"head": head, "tag": found}


def find_dispatched_run(gh, package, orchestrator_run, since, sleep=time.sleep, attempts=20):
    """The dispatch API may not return the run; its run name carries the orchestrator URL."""
    path = f"repos/{package['repo']}/actions/workflows/{package['workflow']}/runs?event=workflow_dispatch&per_page=30"
    for _ in range(attempts):
        for run in gh.get(path).get("workflow_runs", []):
            created = run.get("created_at", "")
            if orchestrator_run in (run.get("display_title") or "") and created >= time.strftime(
                    "%Y-%m-%dT%H:%M:%SZ", time.gmtime(since - 120)):
                return run
        sleep(15)
    raise EstateError(f"{package['name']}: the dispatched {package['workflow']} run did not appear")


def estate_wait_for(gh, package, run_id, minutes, sleep=time.sleep):
    deadline = time.time() + minutes * 60
    while True:
        run = gh.get(f"repos/{package['repo']}/actions/runs/{run_id}")
        if run.get("status") == "completed":
            require(run.get("conclusion") == "success",
                    f"{package['name']}: {package['workflow']} run {run_id} ended {run.get('conclusion')}: "
                    f"{run.get('html_url')}")
            return run
        require(time.time() < deadline, f"{package['name']}: run {run_id} still {run.get('status')} after {minutes} minutes")
        sleep(30)


def estate_release_package(gh, package, orchestrator_run, dry_run, say, minutes=120, sleep=time.sleep,
                           fetch=estate_http_json):
    name = package["name"]
    kind = ESTATE_KIND[package["kind"]]
    if kind.published(package, fetch):
        say(f"{name} {package['version']}: already published with the pinned bytes; skipped")
        return
    planned = estate_plan_package(gh, package)
    head, found = planned["head"], planned["tag"]
    ref = package["tag"]
    if found is None:
        if dry_run:
            ref = package["branch"]
            say(f"{name}: would tag {package['tag']} on {head[:12]}; rehearsing on {ref}")
        else:
            tag_object = gh.post(f"repos/{package['repo']}/git/tags", {
                "tag": package["tag"], "message": estate_tag_message(package, orchestrator_run),
                "object": head, "type": "commit"})
            gh.post(f"repos/{package['repo']}/git/refs", {"ref": f"refs/tags/{package['tag']}", "sha": tag_object["sha"]})
            say(f"{name}: tagged {package['tag']} on {head[:12]} (annotated, Release-Orchestrator)")
    else:
        say(f"{name}: {package['tag']} already exists from {found['orchestrator']}; dispatching again")
    inputs = {**kind.inputs(package), "dry_run": "true" if dry_run else "false", "orchestrator_run": orchestrator_run}
    since = time.time()
    gh.post(f"repos/{package['repo']}/actions/workflows/{package['workflow']}/dispatches", {"ref": ref, "inputs": inputs})
    run_id = find_dispatched_run(gh, package, orchestrator_run, since, sleep)["id"]
    say(f"{name}: dispatched {package['workflow']} on {ref}: https://github.com/{package['repo']}/actions/runs/{run_id}")
    estate_wait_for(gh, package, int(run_id), minutes, sleep)
    if dry_run:
        say(f"{name}: rehearsal passed")
        return
    for _ in range(30):
        if kind.published(package, fetch):
            say(f"{name} {package['version']}: published, and the registry serves the pinned bytes")
            return
        sleep(30)
    raise EstateError(f"{name}: {package['workflow']} succeeded but the registry does not serve {package['version']} yet")


def estate_selected(data, only):
    if not only:
        return data["packages"]
    chosen = [p for p in data["packages"] if p["name"] == only]
    require(chosen, f"no package {only!r} in release.json")
    return chosen


def estate_summary(lines):
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as handle:
            handle.write("".join(f"- {line}\n" for line in lines))


def estate(args, gh=None):
    """`release.py estate <command>`; returns the exit status. Every line it says
    also goes to the job summary, and a refusal ends it there."""
    lines = []

    def say(line):
        print(line, flush=True)
        lines.append(line)

    try:
        if args.estate == "step":
            if not args.workflow:
                sys.stdout.write(estate_step_text())
                return 0
            path = Path(args.workflow)
            text = path.read_text(encoding="utf-8")
            require(ESTATE_CONTRACT in text, f"{path}: declare {ESTATE_CONTRACT!r} (in a comment) and add a step "
                    f"`- {ESTATE_STEP_NAME}` with a `run: |` block for the step to go in")
            rewritten = estate_embed_step(text)
            if rewritten == text:
                say(f"{path}: the release-mode step is already rab's")
            else:
                path.write_text(rewritten, encoding="utf-8")
                say(f"{path}: wrote rab's release-mode step; commit it")
            return 0
        manifest = Path(args.manifest) if args.manifest else root() / ESTATE_MANIFEST
        data = estate_load(manifest)
        if args.estate == "check":
            say(f"{manifest.name} is valid: {data['release']}, {len(data['packages'])} package(s)")
            return 0
        if args.estate == "repositories":
            print(",".join(sorted({p["repo"].split("/", 1)[1] for p in data["packages"]})))
            return 0
        gh = gh or EstateGitHub()
        if args.estate == "pin":
            package = estate_selected(data, args.name)[0]
            pins, notes = ESTATE_KIND[package["kind"]].pin(gh, package, args.run)
            for note in notes:
                say(f"{package['name']}: {note}")
            if args.dry_run:
                say(f"dry run: {manifest.name} not changed")
            else:
                package["pins"] = pins
                estate_save(data, manifest)
                say(f"wrote {manifest.name}: commit it and merge it before releasing")
        elif args.estate == "plan":
            for package in data["packages"]:
                if package.get("pins") is None:
                    say(f"{package['name']}: not pinned; skipped by a release")
                    continue
                planned = estate_plan_package(gh, package)
                state = "absent" if planned["tag"] is None else f"exists ({planned['tag']['orchestrator']})"
                say(f"{package['name']} {package['version']}: tag {package['tag']} {state}; "
                    f"would release {package['branch']} at {planned['head'][:12]}")
        elif args.estate == "release":
            require(ESTATE_ORCHESTRATOR_RUN.match(args.orchestrator_run) is not None,
                    f"--orchestrator-run must be a run URL of {ESTATE_ORCHESTRATOR}")
            packages = [p for p in estate_selected(data, args.package) if p.get("pins") is not None]
            require(packages, "nothing is pinned: run release.py estate pin first")
            say(f"{'Rehearsal' if args.dry_run else 'Release'} {data['release']}: "
                + ", ".join(p["name"] for p in packages))
            for package in packages:
                estate_release_package(gh, package, args.orchestrator_run, args.dry_run, say, args.wait_minutes)
    except (RuntimeError, ValueError, OSError) as error:
        print(f"error: {error}", file=sys.stderr)
        estate_summary([*lines, f"**Refused:** {error}"])
        return 1
    estate_summary(lines)
    return 0


def estate_parser(commands):
    """The `estate` subcommands, on main's parser."""
    estate_cmd = commands.add_parser("estate", help="release packages of several repositories from release.json")
    sub = estate_cmd.add_subparsers(dest="estate", required=True)
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--manifest", help=f"the estate manifest (default: {ESTATE_MANIFEST} at the repository root)")
    sub.add_parser("check", parents=[common], help="validate the manifest")
    sub.add_parser("repositories", parents=[common], help="comma list of repository names (for the App token)")
    sub.add_parser("plan", parents=[common], help="what a release would do, read-only")
    pinner = sub.add_parser("pin", parents=[common], help="pin NAME to a passed release-branch CI run")
    pinner.add_argument("name")
    pinner.add_argument("--run", type=int, required=True)
    pinner.add_argument("--dry-run", action="store_true")
    releaser = sub.add_parser("release", parents=[common], help="tag and dispatch each pinned package, in order")
    releaser.add_argument("--orchestrator-run", required=True)
    releaser.add_argument("--package")
    releaser.add_argument("--dry-run", action="store_true")
    releaser.add_argument("--wait-minutes", type=int, default=120)
    stepper = sub.add_parser("step", help="print the release-mode step, or write it into a package's workflow")
    stepper.add_argument("--workflow", help="a publish.yml whose release-mode step to rewrite in place")


# ---------------------------------------------------------------------------
# Signed indexes (rab.yml `indexes:`)
#
# A signed index is a JSON document that clients trust only with its detached
# signature: generalised from the rs-rich plugin marketplace, whose formats it
# keeps byte for byte. The index carries a `serial` that only grows (rollback
# protection) and an `expires` time (freeze protection); the signature's
# trusted comment repeats the serial. Keys come in generations,
# `keys/keys-N.json`, each a main key (signs indexes) and a backup key (signs
# only the next generation, `keys-N.json.backup.minisig`, with the main key's
# `keys-N.json.main.minisig` beside it for a planned rotation). See
# docs/indexes.md for the threat model.

INDEX_FIELDS = ("name", "file", "signature", "build", "signer", "keys", "serial", "expires_after", "resign_every",
                "warn_before", "environment", "deploy", "url", "comment_prefix")
INDEX_NAME = re.compile(r"[a-z0-9][a-z0-9-]*")
DURATION = re.compile(r"([1-9][0-9]*)([hdw])")
DURATION_UNITS = {"h": 3600, "d": 86400, "w": 7 * 86400}
STAMP = "%Y-%m-%dT%H:%M:%SZ"
STAMPED = ("serial", "generated", "expires")  # the fields rab writes; the rest is the build's
KEYS_FILE = re.compile(r"keys-([1-9][0-9]*)\.json")
KEYS_SCHEMA_VERSION = 1
# The secret half of the signing key and its password: read from the
# environment only, kept out of the build's environment, never printed.
MINISIGN_KEY_ENV = "RAB_MINISIGN_KEY"
MINISIGN_PASSWORD_ENV = "RAB_MINISIGN_PASSWORD"
ALERT_MARKER = "<!-- rab-index-alert: {name} -->"
# A run of the signing workflow that has not started signing: waiting for an
# environment's approval, or queued behind one that is.
STALE_RUN_STATES = ("waiting", "pending", "queued", "requested")


class IndexProblem(ValueError):
    """An index, signature or key chain that must not be trusted."""


def duration(text):
    """'30d', '12h' or '2w' as a timedelta."""
    import datetime
    found = DURATION.fullmatch(str(text).strip()) if isinstance(text, str) else None
    if not found:
        raise ValueError(f"{text!r} is not a duration (a whole number of hours, days or weeks: 12h, 30d, 2w)")
    return datetime.timedelta(seconds=int(found[1]) * DURATION_UNITS[found[2]])


def human(delta):
    """A timedelta as '6d 3h', '45m' or '-2d 1h' (in the past)."""
    seconds = int(delta.total_seconds())
    sign, seconds = ("-" if seconds < 0 else ""), abs(seconds)
    days, hours, minutes = seconds // 86400, seconds % 86400 // 3600, seconds % 3600 // 60
    if days:
        return f"{sign}{days}d {hours}h"
    return f"{sign}{hours}h {minutes}m" if hours else f"{sign}{minutes}m"


def utcnow():
    import datetime
    return datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)


def parse_stamp(text, what):
    import datetime
    try:
        return datetime.datetime.strptime(text, STAMP).replace(tzinfo=datetime.timezone.utc)
    except (TypeError, ValueError):
        raise IndexProblem(f"{what}: {text!r} is not a UTC time like 2026-12-01T21:57:23Z") from None


@dataclass(frozen=True)
class Index:
    name: str
    file: str
    signature: str
    keys: str
    build: str = ""
    signer: str = "minisign"
    serial: bool = True
    expires_after: object = None
    resign_every: object = None
    warn_before: object = None
    environment: str = ""
    deploy: tuple = ()
    url: str = ""
    comment_prefix: str = ""

    def index_comment(self, serial):
        """The signature's trusted comment: `<prefix> index serial=N`."""
        return f"{self.comment_prefix} index serial={serial}" if self.serial else f"{self.comment_prefix} index"

    def keys_comment(self, generation):
        """A rotation's trusted comment: `<prefix> keys generation=N`."""
        return f"{self.comment_prefix} keys generation={generation}"

    @property
    def signature_url(self):
        return self.url.rsplit("/", 1)[0] + "/" + PurePosixPath(self.signature).name if self.url else ""


def _relative(value):
    return (isinstance(value, str) and value and not value.startswith("/") and "\\" not in value
            and ".." not in PurePosixPath(value).parts)


def index_errors(data, read=None):
    """Every way rab.yml's `indexes:` is wrong, as messages ([] when it has none)."""
    entries = data.get("indexes")
    if entries is None:
        return []
    if not isinstance(entries, list) or not all(isinstance(e, dict) for e in entries):
        return ["indexes: must be a list of mappings"]
    sites = data.get("sites")
    site_names = {s.get("name") for s in sites if isinstance(s, dict)} if isinstance(sites, list) else None
    errors, names = [], set()
    for number, entry in enumerate(entries, 1):
        name = entry.get("name")
        where = f"indexes: {name}" if isinstance(name, str) else f"indexes: entry {number}"
        if not isinstance(name, str) or not INDEX_NAME.fullmatch(name):
            errors.append(f"{where}: name must be lower-case letters, digits and hyphens")
        elif name in names:
            errors.append(f"{where}: listed twice")
        names.add(name)
        unknown = sorted(set(entry) - set(INDEX_FIELDS))
        if unknown:
            errors.append(f"{where}: unknown key{'s' if len(unknown) > 1 else ''} {', '.join(unknown)} "
                          f"(an index takes {', '.join(INDEX_FIELDS)})")
        for key in ("file", "keys"):
            if not _relative(entry.get(key)):
                errors.append(f"{where}: {key} must be a path relative to the repository root")
        if "signature" in entry and not _relative(entry["signature"]):
            errors.append(f"{where}: signature must be a path relative to the repository root")
        signer = entry.get("signer", "minisign")
        if signer == "cosign":
            errors.append(f"{where}: signer cosign is not supported yet (the signer is an adapter, SIGNERS in "
                          "release.py; minisign is the one there is)")
        elif signer not in SIGNERS:
            errors.append(f"{where}: unknown signer {signer!r} (use {', '.join(sorted(SIGNERS))})")
        for key in ("build", "environment", "comment_prefix"):
            if key in entry and (not isinstance(entry[key], str) or not entry[key].strip()):
                errors.append(f"{where}: {key} must be a non-empty string")
        if isinstance(entry.get("comment_prefix"), str) and ("\n" in entry["comment_prefix"]
                                                              or "\r" in entry["comment_prefix"]):
            errors.append(f"{where}: comment_prefix must be one line")
        if "serial" in entry and not isinstance(entry["serial"], bool):
            errors.append(f"{where}: serial must be true or false")
        times = {}
        for key, default in (("expires_after", "30d"), ("resign_every", "7d"), ("warn_before", "7d")):
            try:
                times[key] = duration(entry.get(key, default))
            except ValueError as error:
                errors.append(f"{where}: {key}: {error}")
        if len(times) == 3:
            import datetime
            if not datetime.timedelta(hours=1) <= times["expires_after"] <= datetime.timedelta(days=365):
                errors.append(f"{where}: expires_after must be between 1h and 365d")
            elif times["resign_every"] + times["warn_before"] >= times["expires_after"]:
                errors.append(f"{where}: resign_every ({entry.get('resign_every', '7d')}) plus warn_before "
                              f"({entry.get('warn_before', '7d')}) must be less than expires_after "
                              f"({entry.get('expires_after', '30d')}), or every index would be in the alert window "
                              "before it is re-signed")
        url = entry.get("url")
        if url is not None and (not isinstance(url, str) or not re.fullmatch(r"https://[^\s/]+/\S*", url)
                                or url.endswith("/")):
            errors.append(f"{where}: url must be the https:// URL the index is served at")
        deploy = entry.get("deploy", [])
        if not isinstance(deploy, list) or not all(isinstance(d, str) for d in deploy):
            errors.append(f"{where}: deploy must be a list of site names")
        elif deploy and site_names is None:
            errors.append(f"{where}: deploy names {', '.join(deploy)}, but {CONFIG} has no sites:")
        else:
            for site in deploy:
                if site not in site_names:
                    errors.append(f"{where}: deploy names site {site!r}, which sites: does not list")
        if read is not None and _relative(entry.get("keys")) and (signer in SIGNERS):
            try:
                read(f"{entry['keys'].rstrip('/')}/keys-1.json")
            except (OSError, KeyError, subprocess.CalledProcessError):
                errors.append(f"{where}: {entry['keys'].rstrip('/')}/keys-1.json is missing (the first key "
                              "generation, which clients trust as the root)")
    return errors


def indexes_of(data):
    """rab.yml's `indexes:` as Index objects; ValueError when they are wrong."""
    if errors := index_errors(data):
        raise ValueError("\n".join(errors))
    found = []
    for entry in data.get("indexes") or []:
        found.append(Index(
            name=entry["name"], file=entry["file"], signature=entry.get("signature", entry["file"] + ".minisig"),
            keys=entry["keys"].rstrip("/"), build=entry.get("build", ""), signer=entry.get("signer", "minisign"),
            serial=entry.get("serial", True), expires_after=duration(entry.get("expires_after", "30d")),
            resign_every=duration(entry.get("resign_every", "7d")), warn_before=duration(entry.get("warn_before", "7d")),
            environment=entry.get("environment", ""), deploy=tuple(entry.get("deploy", ())), url=entry.get("url", ""),
            comment_prefix=entry.get("comment_prefix", entry["name"])))
    return found


def config_data(read):
    """rab.yml as a mapping, or None when it cannot be read (load says why)."""
    try:
        return parse_config(read_config(read)[1])
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError):
        return None


def without_packages(data):
    """A rab.yml with no packages, only indexes (or sites): valid, and only those are checked."""
    return bool(data) and not data.get("packages") and bool(data.get("indexes") or data.get("sites"))


def pick_index(indexes, name):
    if not indexes:
        raise ValueError(f"{CONFIG} declares no indexes")
    if name is None:
        if len(indexes) > 1:
            raise ValueError(f"{CONFIG} declares {len(indexes)} indexes: name one with --name "
                             f"({', '.join(i.name for i in indexes)})")
        return indexes[0]
    for index in indexes:
        if index.name == name:
            return index
    raise ValueError(f"{CONFIG} declares no index {name!r} (it has {', '.join(i.name for i in indexes)})")


# Ed25519 (RFC 8032), verification only, so that checking a signature needs
# nothing installed. Signing is the signer's job (the minisign binary).

_P = 2 ** 255 - 19
_Q = 2 ** 252 + 27742317777372353535851937790883648493
_D = -121665 * pow(121666, _P - 2, _P) % _P
_SQRT_M1 = pow(2, (_P - 1) // 4, _P)


def _ed_add(a, b):
    x = (a[1] - a[0]) * (b[1] - b[0]) % _P
    y = (a[1] + a[0]) * (b[1] + b[0]) % _P
    c = 2 * a[3] * b[3] * _D % _P
    d = 2 * a[2] * b[2] % _P
    e, f, g, h = y - x, d - c, d + c, y + x
    return e * f % _P, g * h % _P, f * g % _P, e * h % _P


def _ed_mul(scalar, point):
    result = (0, 1, 1, 0)
    while scalar:
        if scalar & 1:
            result = _ed_add(result, point)
        point = _ed_add(point, point)
        scalar >>= 1
    return result


def _ed_x(y, sign):
    if y >= _P:
        return None
    x2 = (y * y - 1) * pow(_D * y * y + 1, _P - 2, _P)
    if x2 % _P == 0:
        return None if sign else 0
    x = pow(x2, (_P + 3) // 8, _P)
    if (x * x - x2) % _P:
        x = x * _SQRT_M1 % _P
    if (x * x - x2) % _P:
        return None
    return _P - x if (x & 1) != sign else x


_G_Y = 4 * pow(5, _P - 2, _P) % _P
_G = (_ed_x(_G_Y, 0), _G_Y, 1, _ed_x(_G_Y, 0) * _G_Y % _P)


def _ed_point(encoded):
    y = int.from_bytes(encoded, "little")
    sign, y = y >> 255, y & ((1 << 255) - 1)
    x = _ed_x(y, sign)
    return None if x is None else (x, y, 1, x * y % _P)


def _ed_equal(a, b):
    return (a[0] * b[2] - b[0] * a[2]) % _P == 0 and (a[1] * b[2] - b[1] * a[2]) % _P == 0


def ed25519_verify(public, message, signature):
    if len(public) != 32 or len(signature) != 64:
        return False
    point, r = _ed_point(public), _ed_point(signature[:32])
    s = int.from_bytes(signature[32:], "little")
    if point is None or r is None or s >= _Q:
        return False
    h = int.from_bytes(hashlib.sha512(signature[:32] + public + message).digest(), "little") % _Q
    return _ed_equal(_ed_mul(s, _G), _ed_add(r, _ed_mul(h, point)))


# minisign's formats: a public key is base64 of "Ed", the 8-byte key number
# and the 32-byte key; a signature file is an untrusted comment, base64 of
# "ED" (the message pre-hashed with BLAKE2b-512), the key number and the
# signature, the trusted comment, and base64 of the signature over the first
# signature and the trusted comment. A key id prints as minisign prints it:
# the key number as a little-endian integer, 16 upper-case hex digits.

def key_id(number):
    return number[::-1].hex().upper()


def minisign_public(text):
    """(key id, 32-byte key) of a minisign public key: its base64 line, or a whole .pub file."""
    lines = [line.strip() for line in str(text).replace("\r", "").split("\n")]
    lines = [line for line in lines if line and not line.startswith("untrusted comment:")]
    try:
        raw = base64.b64decode(lines[0], validate=True) if len(lines) == 1 else b""
    except ValueError:
        raw = b""
    if len(raw) != 42 or raw[:2] != b"Ed":
        raise IndexProblem("not a minisign public key (one base64 line of 56 characters, starting RW)")
    return key_id(raw[2:10]), raw[10:]


def minisign_signature(text):
    """{key_id, signature, comment, global} of a .minisig file's text."""
    lines = str(text).replace("\r", "").split("\n")
    if len(lines) < 4 or not lines[0].startswith("untrusted comment:") \
            or not lines[2].startswith("trusted comment: "):
        raise IndexProblem("not a minisign signature (untrusted comment, signature, trusted comment, "
                           "global signature)")
    try:
        raw, overall = base64.b64decode(lines[1], validate=True), base64.b64decode(lines[3], validate=True)
    except ValueError:
        raise IndexProblem("not a minisign signature: a signature line is not base64") from None
    if len(raw) != 74 or len(overall) != 64:
        raise IndexProblem("not a minisign signature: wrong length")
    if raw[:2] != b"ED":
        raise IndexProblem("the signature uses minisign's legacy unhashed algorithm (Ed); sign with a current "
                           "minisign, which pre-hashes (ED)")
    return {"key_id": key_id(raw[2:10]), "signature": raw[10:], "comment": lines[2][len("trusted comment: "):],
            "global": overall}


def minisign_verify(public, data, signature_text, comment=None):
    """Check a .minisig over `data` by the public key `public` (base64), and,
    when given, its trusted comment. Returns the trusted comment."""
    want, key = minisign_public(public)
    parsed = minisign_signature(signature_text)
    if parsed["key_id"] != want:
        raise IndexProblem(f"signed by key {parsed['key_id']}, not by {want}")
    if not ed25519_verify(key, hashlib.blake2b(data, digest_size=64).digest(), parsed["signature"]):
        raise IndexProblem(f"the signature by {want} does not match the file")
    if not ed25519_verify(key, parsed["signature"] + parsed["comment"].encode("utf-8"), parsed["global"]):
        raise IndexProblem(f"the trusted comment is not signed by {want}")
    if comment is not None and parsed["comment"] != comment:
        raise IndexProblem(f"the trusted comment is {parsed['comment']!r}, not {comment!r}")
    return parsed["comment"]


# The key chain

@dataclass(frozen=True)
class KeyGeneration:
    generation: int
    main: tuple    # (id, base64 public key)
    backup: tuple
    revoked: tuple
    accepted: str  # "root", "planned" or "main key replaced"


def keys_document(text, where):
    """A keys-N.json document, checked as the client checks it."""
    try:
        data = json.loads(text)
    except ValueError as error:
        raise IndexProblem(f"{where}: not JSON ({error})") from None
    if not isinstance(data, dict):
        raise IndexProblem(f"{where}: not a JSON object")
    if data.get("schema_version") != KEYS_SCHEMA_VERSION:
        raise IndexProblem(f"{where}: schema_version must be {KEYS_SCHEMA_VERSION}")
    generation = data.get("generation")
    if not isinstance(generation, int) or isinstance(generation, bool) or generation < 1:
        raise IndexProblem(f"{where}: generation must be a positive integer")
    keys = {}
    for which in ("main", "backup"):
        entry = data.get(which)
        if not isinstance(entry, dict) or not isinstance(entry.get("public_key"), str):
            raise IndexProblem(f"{where}: {which}.public_key is missing")
        try:
            own, _ = minisign_public(entry["public_key"])
        except IndexProblem as error:
            raise IndexProblem(f"{where}: {which}: {error}") from None
        declared = entry.get("id")
        if not isinstance(declared, str) or not re.fullmatch(r"[0-9A-Fa-f]{16}", declared):
            raise IndexProblem(f"{where}: {which}.id must be 16 hex digits")
        if declared.upper() != own:
            raise IndexProblem(f"{where}: {which}.id is {declared}, but the key's own id is {own}")
        keys[which] = (own, entry["public_key"])
    if keys["main"][0] == keys["backup"][0]:
        raise IndexProblem(f"{where}: the main and backup keys are the same key")
    revoked = data.get("revoked", [])
    if not isinstance(revoked, list) or not all(isinstance(r, str) and re.fullmatch(r"[0-9A-Fa-f]{16}", r)
                                                for r in revoked):
        raise IndexProblem(f"{where}: revoked must be a list of 16-hex-digit key ids")
    revoked = tuple(r.upper() for r in revoked)
    for which in ("main", "backup"):
        if keys[which][0] in revoked:
            raise IndexProblem(f"{where}: revoked: {keys[which][0]} is one of this generation's keys")
    return generation, keys["main"], keys["backup"], revoked


def key_chain(index, base):
    """Every generation in `keys/`, each accepted against the one before as the
    client accepts it: generation 1 is the root (clients have it compiled in);
    N+1 is signed by N's backup key, and by N's main key too unless it revokes
    N's main key (a lost or leaked main key), keeping the backup key."""
    directory = Path(base) / index.keys
    numbers = sorted(int(m[1]) for p in directory.glob("keys-*.json") if (m := KEYS_FILE.fullmatch(p.name)))
    if not numbers:
        raise IndexProblem(f"{index.keys}/ has no keys-1.json")
    if numbers != list(range(1, len(numbers) + 1)):
        raise IndexProblem(f"{index.keys}/ has generations {numbers}: they must run 1, 2, 3 ... with no gap")
    chain = []
    for number in numbers:
        name = f"{index.keys}/keys-{number}.json"
        data = (directory / f"keys-{number}.json").read_bytes()
        generation, main, backup, revoked = keys_document(data, name)
        if generation != number:
            raise IndexProblem(f"{name}: generation is {generation}, not {number}")
        if number == 1:
            chain.append(KeyGeneration(1, main, backup, revoked, "root"))
            continue
        before, comment = chain[-1], index.keys_comment(number)
        signatures = {which: directory / f"keys-{number}.json.{which}.minisig" for which in ("main", "backup")}
        if not signatures["backup"].is_file():
            raise IndexProblem(f"{name}.backup.minisig is missing: generation {number - 1}'s backup key signs "
                               "every rotation")
        try:
            minisign_verify(before.backup[1], data, signatures["backup"].read_text(encoding="utf-8"), comment)
        except IndexProblem as error:
            raise IndexProblem(f"{name}.backup.minisig: {error}") from None
        if signatures["main"].is_file():
            try:
                minisign_verify(before.main[1], data, signatures["main"].read_text(encoding="utf-8"), comment)
            except IndexProblem as error:
                raise IndexProblem(f"{name}.main.minisig: {error}") from None
        carried = revoked + tuple(r for r in before.revoked if r not in revoked)
        for which, key in (("main", main), ("backup", backup)):
            if key[0] in carried:
                raise IndexProblem(f"{name}: its {which} key {key[0]} was revoked; a revoked key never comes back")
        if signatures["main"].is_file():
            accepted = "planned"
        else:
            if before.main[0] not in carried or main[0] == before.main[0]:
                raise IndexProblem(f"{name}.main.minisig is missing: without generation {number - 1}'s main key, "
                                   f"generation {number} must revoke it ({before.main[0]}) and replace it")
            if backup[0] != before.backup[0]:
                raise IndexProblem(f"{name}: the backup key cannot be replaced without the main key's signature")
            accepted = "main key replaced"
        chain.append(KeyGeneration(number, main, backup, carried, accepted))
    return chain


# The index itself

def index_document(data, index, where):
    try:
        document = json.loads(data)
    except ValueError as error:
        raise IndexProblem(f"{where}: not JSON ({error})") from None
    if not isinstance(document, dict):
        raise IndexProblem(f"{where}: not a JSON object")
    if index.serial:
        serial = document.get("serial")
        if not isinstance(serial, int) or isinstance(serial, bool) or serial < 1:
            raise IndexProblem(f"{where}: serial is not a positive integer")
    generated = parse_stamp(document.get("generated"), f"{where}: generated")
    expires = parse_stamp(document.get("expires"), f"{where}: expires")
    if expires <= generated:
        raise IndexProblem(f"{where}: expires is not after generated")
    return document, generated, expires


def index_state(index, base, data=None, signature=None, now=None, chain=None, where=None):
    """Verify an index (the committed one, or `data` and `signature` as
    served) against the newest key generation's main key, as the client
    does. Returns what it found; raises IndexProblem when it must not be
    trusted. Expiry is reported (`expired`, `left`), not raised."""
    base = Path(base)
    where = where or index.file
    chain = chain or key_chain(index, base)
    newest = chain[-1]
    if data is None:
        path = base / index.file
        if not path.is_file():
            raise IndexProblem(f"{index.file} does not exist yet: sign it (release.py index sign)")
        data = path.read_bytes()
    if signature is None:
        path = base / index.signature
        if not path.is_file():
            raise IndexProblem(f"{index.signature} does not exist: sign the index (release.py index sign)")
        signature = path.read_text(encoding="utf-8")
    if isinstance(signature, bytes):
        signature = signature.decode("utf-8", errors="replace")
    signer = minisign_signature(signature)["key_id"]
    if signer in newest.revoked:
        raise IndexProblem(f"{where} is signed by {signer}, a revoked key")
    if signer != newest.main[0]:
        older = [g.generation for g in chain if g.main[0] == signer]
        hint = (f": generation {older[0]}'s main key; generation {newest.generation} is newer, so sign again "
                "with its main key" if older else "")
        raise IndexProblem(f"{where} is signed by {signer}, not by generation {newest.generation}'s main key "
                           f"{newest.main[0]}{hint}")
    try:
        comment = minisign_verify(newest.main[1], data, signature)
    except IndexProblem as error:
        raise IndexProblem(f"{where}: {error}") from None
    document, generated, expires = index_document(data, index, where)
    if comment != index.index_comment(document.get("serial")):
        raise IndexProblem(f"{where}: the trusted comment is {comment!r}, but the index says "
                           f"{index.index_comment(document.get('serial'))!r}")
    now = now or utcnow()
    return {"serial": document.get("serial"), "generated": generated, "expires": expires, "left": expires - now,
            "age": now - generated, "expired": now >= expires, "key_id": signer,
            "generation": newest.generation, "sha256": hashlib.sha256(data).hexdigest()}


def describe_state(index, state):
    serial = f"serial {state['serial']}, " if index.serial else ""
    when = (f"EXPIRED {human(-state['left'])} ago" if state["expired"] else f"expires in {human(state['left'])}")
    return (f"{index.name}: {serial}signed {state['generated'].strftime(STAMP)} by {state['key_id']} "
            f"(generation {state['generation']}'s main key), {when} ({state['expires'].strftime(STAMP)})")


def stamped(document, index, serial, now):
    """The built document with rab's fields set: `serial` (when the index has
    one), `generated` and `expires`. Fields the build wrote keep their place;
    missing ones go after `schema_version` (else first), as the marketplace's
    index has them."""
    fields = {"generated": now.strftime(STAMP), "expires": (now + index.expires_after).strftime(STAMP)}
    if index.serial:
        fields = {"serial": serial, **fields}
    missing = {k: v for k, v in fields.items() if k not in document}
    result = {} if "schema_version" in document else dict(missing)
    for key, value in document.items():
        result[key] = fields.get(key, value)
        if key == "schema_version":
            result.update(missing)
    return result


def index_bytes(document):
    """An index as written: two-space JSON and a newline (the marketplace's format)."""
    return (json.dumps(document, indent=2) + "\n").encode("utf-8")


def content_of(document):
    return {k: v for k, v in document.items() if k not in STAMPED}


def secretless_env():
    return {k: v for k, v in os.environ.items() if k not in (MINISIGN_KEY_ENV, MINISIGN_PASSWORD_ENV)}


def run_build(index, base, runner=None):
    """The index's `build` command, in bash at the repository root, without the
    signing secrets in its environment."""
    print(f"$ {index.build}", flush=True)
    (runner or subprocess.run)(bash_command(index.build), cwd=base, env=secretless_env(), check=True)


class MinisignSigner:
    """Signs with the minisign binary. The secret key (the text of the
    minisign `.key` file) and its password come from the environment only:
    RAB_MINISIGN_KEY and RAB_MINISIGN_PASSWORD. The key, which minisign keeps
    encrypted with the password, is written for minisign's -s to a private
    temporary file that is removed at once; a key that is not encrypted is
    refused. The password goes to minisign on standard input. Neither is ever
    printed: an error describes only the key's shape."""

    name = "minisign"

    def __init__(self, env=None, runner=None, tool="minisign"):
        env = os.environ if env is None else env
        self._key, self._password = env.get(MINISIGN_KEY_ENV, ""), env.get(MINISIGN_PASSWORD_ENV, "")
        self._runner, self._tool = runner or subprocess.run, tool

    def secret_key(self):
        """The key as minisign reads it (an untrusted comment and the base64
        line), from a paste that may have CRs, blank lines or no comment."""
        lines = [line.strip() for line in self._key.replace("\r", "").split("\n")]
        lines = [line for line in lines if line]
        if not lines:
            raise RuntimeError(f"{MINISIGN_KEY_ENV} is not set: the signing job needs the main key's secret half "
                               "(the whole minisign .key file) in it, from the protected environment's secret")
        comment = next((line for line in lines if line.startswith("untrusted comment:")), None)
        body = [line for line in lines if not line.startswith("untrusted comment:")]
        shape = (f"{len(lines)} non-empty line(s), comment line {'present' if comment else 'missing'}, "
                 f"{len(body)} key line(s) of {[len(line) for line in body]} characters")
        raw = b""
        if len(body) == 1 and re.fullmatch(r"[A-Za-z0-9+/]+={0,2}", body[0]):
            try:
                raw = base64.b64decode(body[0], validate=True)
            except ValueError:
                raw = b""
        # A secret key is 158 bytes (212 base64 characters); a public key, 42.
        if len(raw) != 158 or raw[:2] != b"Ed":
            raise RuntimeError(f"{MINISIGN_KEY_ENV} is not a minisign secret key: {shape}. Paste the whole .key "
                               "file (an untrusted comment line, then one base64 line of 212 characters), not "
                               "the .pub file")
        if raw[2:4] != b"Sc":
            raise RuntimeError(f"{MINISIGN_KEY_ENV} is a minisign secret key that is not encrypted with a "
                               "password; rab does not write an unencrypted key to disk. Encrypt it "
                               "(minisign -C) or make a new one with a password")
        if not self._password:
            raise RuntimeError(f"{MINISIGN_PASSWORD_ENV} is not set: the key is encrypted with a password")
        return (comment or "untrusted comment: minisign encrypted secret key") + "\n" + body[0] + "\n"

    def sign(self, path, signature, comment):
        key = self.secret_key()
        if not shutil.which(self._tool) and self._runner is subprocess.run:
            raise RuntimeError(f"{self._tool} is not installed (apt-get install minisign; brew install minisign)")
        scratch = os.environ.get("RUNNER_TEMP") or None
        with tempfile.TemporaryDirectory(prefix="rab-sign-", dir=scratch) as directory:
            os.chmod(directory, 0o700)
            secret = os.path.join(directory, "main.key")
            handle = os.open(secret, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            try:
                with os.fdopen(handle, "w", encoding="ascii") as out:
                    out.write(key)
                result = self._runner([self._tool, "-S", "-s", secret, "-m", str(path), "-x", str(signature),
                                       "-t", comment], input=self._password.rstrip("\r\n") + "\n",
                                      capture_output=True, text=True, env=secretless_env())
            finally:
                os.unlink(secret)
        if result.returncode != 0:
            said = " ".join((result.stderr or "").replace(self._password, "***").split())[-300:] \
                if self._password else ""
            raise RuntimeError(f"minisign could not sign {path} (exit {result.returncode}): {said or 'no output'}. "
                               "Is the password the key's?")


SIGNERS = {"minisign": MinisignSigner}


def next_serial(path, signature, index):
    """One above the committed index's serial; 1 when it has never been signed."""
    if not index.serial:
        return None
    if not path.is_file():
        return 1
    try:
        old = json.loads(path.read_bytes()).get("serial")
    except (ValueError, AttributeError):
        raise ValueError(f"{index.file}: the committed index is not a JSON object") from None
    if old is None and not signature.is_file():
        return 1  # built, never signed
    if not isinstance(old, int) or isinstance(old, bool) or old < 1:
        raise ValueError(f"{index.file}: serial is not a positive integer")
    return old + 1


def index_sign(index, base, signer, now=None, runner=None):
    """Build the index (its `build`, if any), set the next serial, `generated`
    and `expires`, sign it, and verify the signature with the newest key
    generation's main key. On any failure the committed files are put back.
    Returns the new state."""
    base = Path(base)
    now = now or utcnow()
    path, signature = base / index.file, base / index.signature
    chain = key_chain(index, base)  # a broken chain fails before anything is built or signed
    saved = {p: p.read_bytes() if p.is_file() else None for p in (path, signature)}
    try:
        serial = next_serial(path, signature, index)
        if index.build:
            run_build(index, base, runner)
        if not path.is_file():
            raise ValueError(f"{index.file} does not exist" + (f" after `{index.build}`" if index.build else
                                                               ": give the index a build command, or write it"))
        try:
            document = json.loads(path.read_bytes())
        except ValueError as error:
            raise ValueError(f"{index.file}: not JSON ({error})") from None
        if not isinstance(document, dict):
            raise ValueError(f"{index.file}: not a JSON object")
        path.write_bytes(index_bytes(stamped(document, index, serial, now)))
        signer.sign(path, signature, index.index_comment(serial))
        try:
            state = index_state(index, base, now=now, chain=chain)
        except IndexProblem as error:
            raise RuntimeError(f"the new signature does not verify: {error}. If the keys were rotated, the "
                               "signing secret must be the newest generation's main key") from None
        if state["serial"] != serial:
            raise RuntimeError(f"signed serial {state['serial']}, expected {serial}")
        return state
    except BaseException:
        for file, data in saved.items():
            if data is None:
                file.unlink(missing_ok=True)
            else:
                file.write_bytes(data)
        raise


def index_due(index, base, now=None, runner=None, build=True):
    """(due, why): whether the index needs signing now. Due when it is
    unsigned, does not verify, is within `warn_before` of expiring, is older
    than `resign_every`, or (with `build`) when its build changes it."""
    base = Path(base)
    now = now or utcnow()
    try:
        state = index_state(index, base, now=now)
    except IndexProblem as error:
        return True, f"it does not verify: {error}"
    if state["expired"]:
        return True, f"it expired {human(-state['left'])} ago"
    if state["left"] <= index.warn_before:
        return True, f"it expires in {human(state['left'])}, within warn_before"
    if build and index.build:
        path = base / index.file
        before = path.read_bytes()
        try:
            run_build(index, base, runner)
            built = json.loads(path.read_bytes())
        except ValueError as error:
            raise ValueError(f"{index.file} after `{index.build}`: not JSON ({error})") from None
        finally:
            path.write_bytes(before)
        if not isinstance(built, dict) or content_of(built) != content_of(json.loads(before)):
            return True, "its build changes it (the listings changed)"
    if state["age"] >= index.resign_every:
        return True, f"it was signed {human(state['age'])} ago; it is re-signed every {human(index.resign_every)}"
    return False, (f"serial {state['serial']} signed {human(state['age'])} ago, expires in {human(state['left'])}; "
                   f"next re-sign in {human(index.resign_every - state['age'])}")


def index_rotate(index, base, main_pub, backup_pub=None, revoke_main=False):
    """Write keys-(N+1).json for a new generation, and return (path, the
    instructions for signing it). Touches no private key."""
    base = Path(base)
    numbers = [int(m[1]) for p in (base / index.keys).glob("keys-*.json") if (m := KEYS_FILE.fullmatch(p.name))]
    newest = max(numbers, default=0)
    if newest > 1 and not (base / index.keys / f"keys-{newest}.json.backup.minisig").is_file():
        raise ValueError(f"{index.keys}/keys-{newest}.json already exists and is not signed yet: sign it as "
                         "`index rotate` said, or delete it to start again")
    try:
        chain = key_chain(index, base)
    except IndexProblem as error:
        raise ValueError(f"the key chain does not verify, so no generation can follow it: {error}") from None
    current = chain[-1]
    number = current.generation + 1
    path = base / index.keys / f"keys-{number}.json"

    def public(text, what):
        candidate = Path(text)
        if not text.startswith("RW") and candidate.is_file():
            text = candidate.read_text(encoding="utf-8")
        try:
            own, _ = minisign_public(text)
        except IndexProblem as error:
            raise ValueError(f"{what}: {error}") from None
        line = next(line.strip() for line in text.replace("\r", "").split("\n")
                    if line.strip() and not line.startswith("untrusted comment:"))
        return own, line

    main = public(main_pub, "--main-pub")
    backup = public(backup_pub, "--backup-pub") if backup_pub else current.backup
    revoked = list(current.revoked)
    if revoke_main:
        if main[0] == current.main[0]:
            raise ValueError("--revoke-main needs a new main key (--main-pub): the old one is revoked")
        if backup[0] != current.backup[0]:
            raise ValueError("a rotation that revokes the main key keeps the backup key: it is the only key that "
                             "signs it, and the backup key cannot be replaced without the main key")
        revoked.append(current.main[0])
    elif main[0] == current.main[0] and backup[0] == current.backup[0]:
        raise ValueError("the new generation has the same keys as generation "
                         f"{current.generation}: give a new --main-pub (and --backup-pub to replace that too)")
    if main[0] == backup[0]:
        raise ValueError("the main and backup keys must differ")
    for what, key in (("main", main), ("backup", backup)):
        if key[0] in revoked:
            raise ValueError(f"the new {what} key {key[0]} was revoked; a revoked key never comes back")
    document = {"schema_version": KEYS_SCHEMA_VERSION, "generation": number,
                "main": {"id": main[0], "public_key": main[1]},
                "backup": {"id": backup[0], "public_key": backup[1]}, "revoked": revoked}
    keys_document(json.dumps(document), path.name)  # what the client will check
    path.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
    relative = f"{index.keys}/keys-{number}.json"
    comment = index.keys_comment(number)
    lines = [f"wrote {relative}: generation {number}, main {main[0]}, backup {backup[0]}"
             + (f", revoking {current.main[0]}" if revoke_main else ""), "",
             f"Sign it offline, with generation {current.generation}'s keys "
             f"(main {current.main[0]}, backup {current.backup[0]}):", ""]
    if not revoke_main:
        lines.append(f"  minisign -S -s main.key -m {relative} -x {relative}.main.minisig -t \"{comment}\"")
    lines += [f"  minisign -S -s backup.key -m {relative} -x {relative}.backup.minisig -t \"{comment}\"", "",
              f"Then: python3 .github/rab/scripts/release.py index check --name {index.name}",
              f"commit {relative} and its signature{'s' if not revoke_main else ''} together, and replace the "
              f"signing environment{' ' + repr(index.environment) if index.environment else ''}'s "
              f"{MINISIGN_KEY_ENV} and {MINISIGN_PASSWORD_ENV} secrets with the new main key's before the next "
              "signing run: a run with the old key fails its verification and changes nothing.",
              "Clients accept the new generation the next time they fetch the keys; the index re-signed by the new "
              "main key verifies only for clients that have it."]
    return path, lines


def index_deploy(index, base, deploy=None):
    """Deploy the sites an index names in `deploy:`, once it is signed,
    through SITE_DEPLOY. Returns a line per site."""
    deploy = deploy or SITE_DEPLOY
    lines = []
    for name in index.deploy:
        lines += deploy(name, base)
    return lines


def deploy_index_site(name, base):
    """SITE_DEPLOY: deploy rab.yml's site `name` with `deploy_site` (the
    `sites:` support), each target in turn, built, rendered, deployed and
    verified (its `verify:` files fetched back). A GitHub Pages target is not
    deployed here: Pages deploys only from a workflow, with an OIDC token
    (the deploy-site action), so its own Pages workflow publishes the signed
    commit once it lands on the branch. Returns a line per target."""
    base = Path(base)
    site = find_site(files_on_disk(base), name)
    lines = []
    for target in site.targets:
        label = f"site {site.name} ({target_name(target)})"
        if target["kind"] == "github-pages":
            lines.append(f"{label}: GitHub Pages deploys from its own workflow (the deploy-site action) when the "
                         "signed index reaches the branch; not deployed here")
            continue
        served = deploy_site(site, target, base)
        lines.append(f"{label}: deployed, served at {served}")
    return lines


# The site deploy an index's `deploy:` calls: a function (site name,
# repository root) -> lines to print; tests replace it.
SITE_DEPLOY = deploy_index_site


def index_fetch(url):
    """The bytes served at an https:// URL, asking caches for a fresh copy."""
    if not url.startswith("https://"):
        raise ValueError(f"{url}: only https:// URLs are fetched")
    request = Request(url, headers={"User-Agent": USER_AGENT, "Cache-Control": "no-cache"})
    with urlopen(request, timeout=60) as response:
        return response.read()


def live_state(index, base, fetch=index_fetch, now=None):
    """(state or None, problem or None) of the index the site serves."""
    if not index.url:
        raise ValueError(f"{index.name}: give the index a `url:` (where it is served) to check the live index")
    try:
        data, signature = fetch(index.url), fetch(index.signature_url)
    except (OSError, ValueError) as error:  # URLError and HTTPError are OSErrors
        return None, f"could not fetch {index.url} or its signature: {error}"
    try:
        state = index_state(index, base, data=data, signature=signature, now=now, where=index.url)
    except IndexProblem as error:
        return None, f"it does not verify: {error}"
    return state, (f"it expired {human(-state['left'])} ago" if state["expired"] else None)


class IndexGitHub(EstateGitHub):
    """The GitHub REST API, answering (status, JSON) for every call so that a
    refusal can be told apart. Tests replace it with recorded responses."""

    def call(self, method, path, body=None):
        status, _, out = self._request(method, path, body)
        try:
            data = json.loads(out) if out.strip() else {}
        except ValueError:
            data = {"message": out[:200].decode(errors="replace")}
        return status, data


def api_message(data):
    return (data.get("message") if isinstance(data, dict) else "") or ""


def cancel_stale(gh, repo, run_id):
    """Cancel the runs of this run's workflow that are older than it and have
    not started signing (waiting for the environment's approval, or queued),
    so one forgotten approval cannot block every later re-sign. Returns
    (cancelled, refused, lines): refused runs could not be cancelled with this
    token, and the lines say how to fix it."""
    status, run = gh.call("GET", f"repos/{repo}/actions/runs/{run_id}")
    if status != 200:
        raise RuntimeError(f"cannot read this run ({repo} run {run_id}): HTTP {status} {api_message(run)}".rstrip())
    workflow = run["workflow_id"]
    stale = {}
    for state in STALE_RUN_STATES:
        page = 1
        while True:
            status, found = gh.call("GET", f"repos/{repo}/actions/workflows/{workflow}/runs"
                                           f"?status={state}&per_page=100&page={page}")
            if status != 200:
                raise RuntimeError(f"cannot list {state} runs of workflow {workflow}: HTTP {status} "
                                   f"{api_message(found)}".rstrip())
            runs = found.get("workflow_runs") or []
            for other in runs:
                if other["id"] < run["id"]:
                    stale[other["id"]] = other
            if len(runs) < 100:
                break
            page += 1
    cancelled, refused, lines = [], [], []
    for other_id in sorted(stale):
        other = stale[other_id]
        label = (f"run {other_id} ({other.get('status')}, {other.get('event')}, started {other.get('created_at')}, "
                 f"{other.get('html_url', '')})")
        status, answer = gh.call("POST", f"repos/{repo}/actions/runs/{other_id}/cancel")
        if status in (200, 202):
            cancelled.append(other_id)
            lines.append(f"cancelled {label}")
        elif status == 409:
            lines.append(f"{label} finished meanwhile")
        elif status in (401, 403, 404):
            refused.append(other_id)
            lines.append(f"could not cancel {label}: HTTP {status} {api_message(answer)}".rstrip())
        else:
            raise RuntimeError(f"cancelling {label}: HTTP {status} {api_message(answer)}".rstrip())
    if refused:
        lines.append(f"{len(refused)} older run(s) still wait and will hold this one back: this job's token "
                     "cannot cancel runs. Give the job `permissions: actions: write`, or cancel them in the "
                     "Actions tab.")
    if not stale:
        lines.append(f"no older run of this workflow is waiting or queued (this is run {run['id']})")
    return cancelled, refused, lines


def alert_issue(gh, repo, index):
    """The open alert issue for an index (found by its marker), or None."""
    marker = ALERT_MARKER.format(name=index.name)
    page = 1
    while True:
        status, issues = gh.call("GET", f"repos/{repo}/issues?state=open&per_page=100&page={page}")
        if status != 200:
            raise RuntimeError(f"cannot list {repo}'s issues: HTTP {status} {api_message(issues)}".rstrip())
        for issue in issues:
            if "pull_request" not in issue and marker in (issue.get("body") or ""):
                return issue
        if len(issues) < 100:
            return None
        page += 1


def alert_text(index, state, problem, committed):
    """(title, body) of the alert issue."""
    if problem:
        short = ("it cannot be fetched" if problem.startswith("could not fetch") else
                 "it does not verify" if problem.startswith("it does not verify") else problem)
        title = f"Signed index {index.name}: {short}"
    else:
        title = f"Signed index {index.name} expires in {human(state['left'])}"
    lines = [ALERT_MARKER.format(name=index.name), "",
             f"The index served at {index.url} needs attention.", ""]
    if problem:
        lines.append(f"**Problem:** {problem}")
    if state:
        lines += [f"- serial: {state['serial']}" if index.serial else "- (no serial)",
                  f"- signed: {state['generated'].strftime(STAMP)} by {state['key_id']}",
                  f"- expires: {state['expires'].strftime(STAMP)} "
                  f"({'expired' if state['expired'] else 'in ' + human(state['left'])}; this alert opens "
                  f"{human(index.warn_before)} before)"]
    if committed:
        lines.append(f"- committed index: {committed}")
    lines += ["", "Clients refuse an expired index. To fix it:", "",
              f"1. Run the signing workflow (Actions, workflow_dispatch) and approve its run in the "
              f"`{index.environment or 'signing'}` environment; cancel older runs still waiting for approval.",
              "2. Check that the site serves the new index (the site's deploy ran).",
              "3. If the signature does not verify, see the threat model in rab's docs (indexes.md): a key "
              "rotation, a revoked key or a wrong secret.", "",
              "This issue is opened and updated by `release.py index alert` and closed by it once a fresh index "
              "is live."]
    return title, "\n".join(lines) + "\n"


def index_alert(index, base, gh, repo, fetch=index_fetch, now=None):
    """Open, update or close the index's one alert issue from the live
    index. Returns (action, problem): action is opened, updated, unchanged,
    closed or ok; problem says why the live index cannot be trusted (None
    when it can, though it may be within warn_before of expiring)."""
    now = now or utcnow()
    state, problem = live_state(index, base, fetch, now)
    committed = None
    try:
        mine = index_state(index, base, now=now)
        if index.serial and state and mine["serial"] > state["serial"]:
            committed = (f"serial {mine['serial']} is committed but the site serves {state['serial']}: "
                         "has the site deployed it?")
    except IndexProblem as error:
        committed = f"does not verify ({error})"
    attention = problem is not None or state["left"] <= index.warn_before
    issue = alert_issue(gh, repo, index)

    def refused(status, answer, what):
        hint = " (give the job `permissions: issues: write`)" if status in (401, 403, 404) else ""
        raise RuntimeError(f"cannot {what} {repo}'s alert issue: HTTP {status} {api_message(answer)}{hint}")

    if attention:
        title, body = alert_text(index, state, problem, committed)
        if issue is None:
            status, answer = gh.call("POST", f"repos/{repo}/issues", {"title": title, "body": body})
            if status != 201:
                refused(status, answer, "open")
            return "opened", problem
        if issue.get("title") == title and issue.get("body") == body:
            return "unchanged", problem
        status, answer = gh.call("PATCH", f"repos/{repo}/issues/{issue['number']}", {"title": title, "body": body})
        if status != 200:
            refused(status, answer, "update")
        return "updated", problem
    if issue is None:
        return "ok", None
    note = (f"A fresh index is live: {describe_state(index, state)}. Closing." + "\n\n_Closed by `release.py index "
            "alert`._")
    status, answer = gh.call("POST", f"repos/{repo}/issues/{issue['number']}/comments", {"body": note})
    if status != 201:
        refused(status, answer, "comment on")
    status, answer = gh.call("PATCH", f"repos/{repo}/issues/{issue['number']}",
                             {"state": "closed", "state_reason": "completed"})
    if status != 200:
        refused(status, answer, "close")
    return "closed", None


def index_check(index, base, now=None):
    """(errors, lines) for `index check`: the key chain and the committed
    index verify; expiry is reported, not refused."""
    lines, errors = [], []
    try:
        chain = key_chain(index, base)
    except IndexProblem as error:
        return [f"{index.name}: {error}"], lines
    for generation in chain:
        lines.append(f"{index.name}: keys generation {generation.generation} ({generation.accepted}): main "
                     f"{generation.main[0]}, backup {generation.backup[0]}"
                     + (f", revoked {', '.join(generation.revoked)}" if generation.revoked else ""))
    try:
        state = index_state(index, base, now=now, chain=chain)
        lines.append(describe_state(index, state))
        if state["expired"] or state["left"] <= index.warn_before:
            warn_once(f"{index.name}: the committed index "
                      + ("has expired" if state["expired"] else f"expires in {human(state['left'])}")
                      + ": sign it (the signing workflow, or release.py index sign)")
    except IndexProblem as error:
        errors.append(f"{index.name}: {error}")
    return errors, lines


def index_outputs(**values):
    target = os.environ.get("GITHUB_OUTPUT")
    if target:
        with open(target, "a", encoding="utf-8") as handle:
            for key, value in values.items():
                handle.write(f"{key}={value}\n")


def index_summary(title, lines):
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as handle:
            handle.write(f"### {title}\n\n```text\n" + "\n".join(lines) + "\n```\n")


def index_parser(commands):
    """The `index` subcommands, on main's parser."""
    index_cmd = commands.add_parser("index", help="signed indexes: rab.yml's `indexes:`")
    sub = index_cmd.add_subparsers(dest="index", required=True)
    named = argparse.ArgumentParser(add_help=False)
    named.add_argument("--name", help="the index (needed when rab.yml declares more than one)")
    sub.add_parser("check", parents=[named], help="the key chain and the committed index verify")
    sub.add_parser("sign", parents=[named], help="build, set the next serial and expiry, sign and verify")
    verifier = sub.add_parser("verify", parents=[named], help="verify the committed index, or the live one")
    verifier.add_argument("--live", action="store_true", help="the index served at its `url:`")
    sub.add_parser("status", parents=[named], help="serial, signer and time to expiry, committed and live")
    due = sub.add_parser("due", parents=[named], help="whether the index needs signing now (writes `due`)")
    due.add_argument("--force", action="store_true", help="due whatever its state (a dispatched run)")
    rotator = sub.add_parser("rotate", parents=[named], help="write the next keys-N.json and how to sign it")
    rotator.add_argument("--main-pub", required=True, help="the new main key: a minisign .pub file or its RW... line")
    rotator.add_argument("--backup-pub", help="a new backup key (default: keep the current one)")
    rotator.add_argument("--revoke-main", action="store_true",
                         help="the main key is lost or leaked: revoke it; the backup key alone signs")
    sub.add_parser("alert", parents=[named], help="open, update or close the expiry alert issue (live index)")
    canceller = sub.add_parser("cancel-stale", help="cancel this workflow's older runs waiting for approval")
    canceller.add_argument("--run-id", type=int, help="this run (default: GITHUB_RUN_ID)")
    sub.add_parser("deploy", parents=[named], help="deploy the sites the index names in `deploy:`")


def index_main(args, gh=None, fetch=index_fetch, now=None, base=None):
    """`release.py index ...`. Returns the exit status."""
    try:
        base = Path(base) if base else root()
        if args.index == "cancel-stale":
            repo, run_id = os.environ.get("GITHUB_REPOSITORY", ""), args.run_id or os.environ.get("GITHUB_RUN_ID")
            if not repo or not run_id:
                raise ValueError("cancel-stale runs in Actions (GITHUB_REPOSITORY and GITHUB_RUN_ID), or give "
                                 "--run-id with GITHUB_REPOSITORY set")
            cancelled, refused, lines = cancel_stale(gh or IndexGitHub(), repo, int(run_id))
            for line in lines:
                print(line, flush=True)
            if refused:
                warn_once(lines[-1])
            index_summary("Older runs of this workflow", lines)
            index_outputs(cancelled=len(cancelled), refused=len(refused))
            return 0
        data = parse_config(read_config(files_on_disk(base))[1])
        index = pick_index(indexes_of(data), getattr(args, "name", None))
        if args.index == "check":
            errors, lines = index_check(index, base, now)
            print("\n".join(lines))
            if errors:
                print("\n".join(errors), file=sys.stderr)
                return 1
        elif args.index == "sign":
            signer = SIGNERS[index.signer]()
            state = index_sign(index, base, signer, now=now)
            print(describe_state(index, state))
            index_outputs(serial=state["serial"] or "", file=index.file, signature=index.signature)
            index_summary(f"Signed {index.name}", [describe_state(index, state)])
        elif args.index in ("verify", "status"):
            lines, failed, live = [], False, getattr(args, "live", False)
            if args.index == "status" or not live:
                try:
                    state = index_state(index, base, now=now)
                    lines.append("committed: " + describe_state(index, state))
                    failed = state["expired"]
                except IndexProblem as error:
                    lines.append(f"committed: {index.name}: {error}")
                    failed = True
            if live or (args.index == "status" and index.url):
                state, problem = live_state(index, base, fetch, now)
                lines.append(f"live ({index.url}): " + (describe_state(index, state) if state else index.name)
                             + (f": {problem}" if problem else ""))
                failed = failed or problem is not None
            if args.index == "status":
                due, why = index_due(index, base, now, build=False)
                lines.append(f"due: {'yes' if due else 'no'}: {why}")
                print("\n".join(lines))
                return 0
            print("\n".join(lines))
            return 1 if failed else 0
        elif args.index == "due":
            due, why = (True, "forced") if args.force else index_due(index, base, now)
            print(f"{index.name}: {'due' if due else 'not due'}: {why}")
            index_outputs(due="true" if due else "false")
            index_summary(f"{index.name}: {'due' if due else 'not due'}", [why])
        elif args.index == "rotate":
            _, lines = index_rotate(index, base, args.main_pub, args.backup_pub, args.revoke_main)
            print("\n".join(lines))
        elif args.index == "alert":
            repo = os.environ.get("GITHUB_REPOSITORY", "")
            if not repo:
                raise ValueError("alert needs GITHUB_REPOSITORY (owner/name), set in Actions")
            action, problem = index_alert(index, base, gh or IndexGitHub(), repo, fetch, now)
            print(f"{index.name}: alert issue {action}" + (f": {problem}" if problem else ""))
            index_outputs(alert=action)
            if problem:
                print(f"error: the live index cannot be trusted: {problem}", file=sys.stderr)
                return 1
        elif args.index == "deploy":
            lines = index_deploy(index, base)
            print("\n".join(lines) if lines else f"{index.name} deploys no sites")
    except (RuntimeError, ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(prog="release.py", description=__doc__.split("\n\n")[0])
    parser.add_argument("--version", action="version", version=f"rab {VERSION}")
    commands = parser.add_subparsers(dest="command", required=True)
    checker = commands.add_parser("check")
    checker.add_argument("--offline", action="store_true",
                         help=f"skip the checks that ask crates.io (also {OFFLINE}=1)")
    checker.add_argument("--publish-dry-run", action="store_true",
                         help="also run `cargo publish --dry-run` over the crates.io packages (builds them; for CI)")
    commands.add_parser("sync")
    pinner = commands.add_parser("pin")
    pinner.add_argument("--run", required=True, type=int, help="the successful CI run whose artifacts to pin")
    pinner.add_argument("--package", help="pin only this package's ci-artifacts")
    pinner.add_argument("--dry-run", action="store_true", help="check and print, but leave rab.yml as it is")
    stater = commands.add_parser("status")
    stater.add_argument("--offline", action="store_true",
                        help=f"do not ask GitHub for rab's latest release (also {OFFLINE}=1)")
    tagger = commands.add_parser("tag")
    tagger.add_argument("--commit")
    tagger.add_argument("--release", dest="wanted")
    tagger.add_argument("--remote", default="origin")
    tagger.add_argument("--timeout", type=int, default=10800,
                        help="seconds to wait for the run (default 3 hours); tag again to keep waiting")
    tagger.add_argument("--dry-run", action="store_true")
    gater = commands.add_parser("gate")
    gater.add_argument("tag")
    gater.add_argument("--remote", default="origin")
    gater.add_argument("--verify-only", action="store_true",
                       help="select the release's published packages, to verify them again")
    planner = commands.add_parser("plan")
    planner.add_argument("--selection", required=True)
    preparer = commands.add_parser("prepare")
    preparer.add_argument("--job", required=True)
    shaper = commands.add_parser("github-release")
    shaper.add_argument("--name", required=True)
    shaper.add_argument("--stage", required=True, help="the directory holding the release's files")
    shaper.add_argument("--notes-out", required=True, help="where to write the notes, if the package has some")
    shaper.add_argument("--options-only", action="store_true", help="only print what rab.yml says")
    renderer = commands.add_parser("render")
    renderer.add_argument("--name", required=True)
    renderer.add_argument("--channel", required=True, choices=sorted(CHANNEL_KEYS))
    renderer.add_argument("--sums", required=True, help="the release's checksums, in sha256sum format")
    renderer.add_argument("--out", required=True)
    refused = commands.add_parser("chocolatey-refused")
    refused.add_argument("--name", required=True)
    refused.add_argument("--log", required=True, help="the output of the failed `choco push`")
    tapper = commands.add_parser("homebrew-tap")
    tapper.add_argument("--tap", required=True, help="a checkout of the tap")
    tapper.add_argument("--formula", required=True)
    tapper.add_argument("--repo", required=True, help="the tap, owner/name")
    tapper.add_argument("--version", required=True)
    tapper.add_argument("--release-url", required=True)
    builder = commands.add_parser("build")
    builder.add_argument("--job", required=True)
    builder.add_argument("--out", default="dist")
    installer = commands.add_parser("install")
    installer.add_argument("--into", help="repository to install into (default: the one you are in)")
    commands.add_parser("vendored")
    pre = commands.add_parser("preflight")
    pre.add_argument("--registry", required=True, choices=REGISTRIES)
    pre.add_argument("--selection", required=True)
    verifier = commands.add_parser("verify")
    verifier.add_argument("--registry", required=True, choices=REGISTRIES)
    verifier.add_argument("--selection", required=True)
    verifier.add_argument("--timeout", type=int, default=900)
    consumer = commands.add_parser("consume")
    consumer.add_argument("--registry", required=True, choices=REGISTRIES)
    consumer.add_argument("--selection", required=True)
    publisher = commands.add_parser("publish-crates")
    publisher.add_argument("--selection", required=True)
    publisher.add_argument("--new-crates", default="[]", help="preflight's new_crates output (JSON)")
    uploader = commands.add_parser("pypi-upload")
    uploader.add_argument("--dir", required=True, help="the wheels and sdists to upload")
    uploader.add_argument("--attestations", default="true", choices=["true", "false"],
                          help="sign and upload PEP 740 attestations (default true)")
    recorder = commands.add_parser("record")
    recorder.add_argument("--tag", help="the release tag the run was for")
    recorder.add_argument("--sha", default="", help="the gate's sha output (empty if the gate failed)")
    recorder.add_argument("--selection", default="", help="the gate's selection output")
    recorder.add_argument("--verify-only", default="", choices=["true", "false", ""],
                          help="the gate's verify-only output")
    recorder.add_argument("--needs", default="{}", help="the record job's toJSON(needs)")
    recorder.add_argument("--dist", default="dist", help="where the build artifacts were downloaded")
    recorder.add_argument("--out", default="release-record.json")
    recorder.add_argument("--schema", action="store_true", help="print the record's JSON Schema and stop")
    estate_parser(commands)
    index_parser(commands)
    site_parser(commands)
    args = parser.parse_args(argv)
    if args.command == "estate":
        return estate(args)
    if args.command == "index":
        return index_main(args)
    try:
        if args.command == "site":
            site_command(args)
        elif args.command == "check":
            for warning in dependabot_warnings(root()):
                warn_once(warning)
            if errors := check(files_on_disk()):
                print("\n".join(errors), file=sys.stderr)
                return 1
            sites = load_sites(files_on_disk())
            named = f"; sites: {', '.join(s.name for s in sites)}" if sites else ""
            if not parse_config(read_config(files_on_disk())[1]).get("packages"):
                print(f"{CONFIG} matches the repository (no packages{named}).")
                return 0
            release = load(files_on_disk())
            if any(p.registry == "crates.io" for p in release.packages) or (root() / "Cargo.toml").is_file():
                errors, warnings = crates_io_readiness(release, root(), offline_mode=args.offline or offline())
                for warning in warnings:
                    print(f"warning: {warning}", file=sys.stderr)
                if not errors and args.publish_dry_run:
                    errors = [e for e in [publish_dry_run(release, root())] if e]
                if errors:
                    print("\n".join(errors), file=sys.stderr)
                    return 1
            print(f"{CONFIG} matches the repository (release {release.name}{named}).")
        elif args.command == "sync":
            print("\n".join(sync()) or "Nothing to change.")
        elif args.command == "pin":
            lines = pin(args.run, args.package, args.dry_run)
            print("\n".join(lines))
            print("Nothing written (--dry-run)." if args.dry_run else
                  f"Wrote {CONFIG}. Commit it on its own (the pin is the only change rule 4 allows after the "
                  "build), then tag.")
        elif args.command == "status":
            print("\n".join(latest_lines(offline_mode=args.offline or offline())), flush=True)
            print("\n".join(status_lines()))
        elif args.command == "tag":
            tag(args.commit, args.remote, args.timeout, args.dry_run, args.wanted)
        elif args.command == "gate":
            gate(args.tag, args.remote, verify_only=args.verify_only)
        elif args.command == "plan":
            plan(args.selection)
        elif args.command == "prepare":
            prepare(args.job)
        elif args.command == "github-release":
            print(json.dumps(github_release(args.name, args.stage, args.notes_out,
                                            options_only=args.options_only)))
        elif args.command == "render":
            for path in render_channel(args.name, args.channel, Path(args.sums).read_text(encoding="utf-8"),
                                       args.out):
                print(path)
        elif args.command == "chocolatey-refused":
            chocolatey_refused(args.name, Path(args.log).read_text(encoding="utf-8", errors="replace"))
        elif args.command == "homebrew-tap":
            update_tap(args.tap, args.formula, args.repo, args.version, args.release_url)
        elif args.command == "build":
            build(args.job, Path(args.out))
        elif args.command == "install":
            install(args.into)
        elif args.command == "vendored":
            if problems := vendored():
                print("\n".join(problems), file=sys.stderr)
                return 1
            where = MANIFEST if (root() / MANIFEST).exists() else OLD_MANIFEST
            manifest = json.loads((root() / where).read_text(encoding="utf-8"))
            print(f"rab {manifest['version']}: the installed copy is unmodified.")
        elif args.command == "preflight":
            # Only whether an Open VSX token is set; the token stays in the environment.
            preflight(args.registry, args.selection, ovsx_token=bool(os.environ.get("OVSX_PAT")),
                      ready=lambda names: crates_io_readiness(load(files_on_disk()), root(), only=names))
        elif args.command == "verify":
            verify(args.registry, args.selection, timeout=args.timeout)
        elif args.command == "consume":
            consume(args.registry, args.selection)
        elif args.command == "publish-crates":
            # Tokens come from the environment, never the command line.
            publish_crates(args.selection, args.new_crates, os.environ.get("RELEASE_TRUSTED_TOKEN", ""),
                           os.environ.get("RELEASE_NEW_CRATE_TOKEN", ""))
        elif args.command == "pypi-upload":
            pypi_upload(args.dir, attestations=args.attestations == "true")
        elif args.command == "record":
            if args.schema:
                print(json.dumps(RECORD_SCHEMA, indent=2))
                return 0
            if not args.tag:
                parser.error("record needs --tag")
            document = record(args.tag, args.sha, args.selection, args.verify_only == "true", args.needs,
                              args.dist)
            Path(args.out).write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
            lines = record_lines(document)
            print("\n".join(lines + [f"wrote {args.out}"]))
            if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
                with open(summary, "a", encoding="utf-8") as handle:
                    handle.write("### Release record\n\n```text\n" + "\n".join(lines) + "\n```\n")
    except FileNotFoundError as error:
        # The commands that read rab.yml, in a repository that has none yet.
        if Path(error.filename or "").name in (CONFIG, OLD_CONFIG):
            print(f"error: no {CONFIG} in {Path(error.filename).parent}: write one (see Getting started, "
                  "https://buchochelliq-labs.github.io/release-asset-bundle/getting-started/)", file=sys.stderr)
            return 1
        raise
    except (RuntimeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
