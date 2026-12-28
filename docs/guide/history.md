# Release notes without git

Verlato reads release ranges from git by default. A project whose history lives somewhere else
(Mercurial, a tool with its own snapshots, or plain folders) can supply the history instead, with
`--revisions`:

```sh
verlato draft json --revisions revisions.json --from-latest-tag --version 1.2.0
```

`revisions.json` lists the revisions oldest first: each one's id, author, date, message, changed
files and tags. The content of a file at a revision comes from a **folder per revision** or from a
**read command** such as `hg cat`. Everything else works as it does on git: the
[IntentumDiff](concepts.md#engines) semantic review and the `git` diff engine, grouping,
classification, the SemVer bump, fragments, review state and model suggestions. A history
supplied this way gives the same release notes as git gives for the same changes: a renamed
column since `v0.1.0` is a major release in both.

No git repository is needed, and nothing is written next to the history: there is no hidden git
mirror to replay or rebuild.

## Commands that take `--revisions`

`--revisions FILE`, `--revision-dirs DIR` and `--read-cmd COMMAND` go with every range command:
`scan`, `generate`, `reconcile`, `draft json`, `draft preview`, `draft apply`, `draft review`,
`draft suggest`, `draft prompt` and `commit conventional`. The editor service takes them as
request parameters (see [below](#the-editor-service)).

`verlato handoff` reads git (commits, manifests, fragments and `rab.yml` at the head) and has no
`--revisions`. The MCP server reads git too.

## Ranges

With `--revisions`, `--base` and `--head` name supplied revisions:

| Name | Revision |
|---|---|
| `HEAD` | the last revision listed (the default `--head`) |
| a revision id | that revision |
| a tag | the revision it names |
| the start of an id (4 characters or more) | the one revision whose id starts with it |
| `(root)` | before the first revision listed (`--base` only, as with `--from-root`) |

The range is the revisions after the base, up to and including the head. `--from-latest-tag`
takes the newest tag at or before `--head`; `--from-root` and `--or-root` start before the first
revision; `--from-latest-published` takes the version recorded with `verlato state
mark-published`, which must be a tag or revision id of the supplied history.

Each revision is compared with the revision listed before it, and the first revision with an
empty tree, so its files are additions. The history is linear: if it has branches and merges,
list the line you release from (in Mercurial, the first parents). To draft a range that doesn't
start at the beginning of history, list at least the base revision, since the first revision of
the range is compared with it.

## The revisions file

```json
{
  "schema": "verlato.revisions.v1",
  "read": {"dirs": "snapshots"},
  "tags": {"v0.1.0": "r1"},
  "revisions": [
    {
      "id": "r1",
      "author": "Ada",
      "date": "2026-01-05T10:00:00+00:00",
      "message": "Initial schema",
      "files": [
        {"path": "schema.hcl", "status": "added"}
      ]
    },
    {
      "id": "r2",
      "author": "Ada",
      "date": "2026-01-12T10:00:00+00:00",
      "message": "refactor(schema)!: rename users.display_name to users.full_name",
      "files": [
        {"path": "schema.hcl", "status": "modified"},
        {"path": "docs/users.md", "status": "renamed", "old_path": "docs/people.md"}
      ],
      "tags": ["v0.2.0"]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `schema` | optional; `verlato.revisions.v1` when given |
| `read` | optional; where file content comes from: `{"dirs": "<folder>"}` or `{"command": [...]}` (see [File content](#file-content)). `--revision-dirs` and `--read-cmd` override it |
| `tags` | optional; tag name to revision id |
| `revisions` | the revisions, **oldest first** (required, at least one). The file can also be just this array |

Each revision:

| Field | Meaning |
|---|---|
| `id` | required and unique. It names the revision in `--base`, `--head`, items' `commit_shas` and `{rev}`. It can't be `HEAD` or `(root)`, start with `-`, or hold control characters |
| `author` | optional; the author's name |
| `date` | optional; an ISO 8601 timestamp, for your records (release notes don't show commit dates) |
| `message` | optional; the full message. The first line is the subject (where Conventional Commits are read), the rest the body |
| `files` | the files the revision changed. Optional with folders (Verlato compares each folder with the previous one); required with a read command |
| `tags` | optional; tag names on this revision (merged with the top-level `tags`) |
| `dir` | optional; this revision's folder, instead of `<dirs>/<id>` |

Each file:

| Field | Meaning |
|---|---|
| `path` | required; relative to the project root, with `/` separators. Absolute paths and `.` or `..` components are refused |
| `status` | `added`, `modified` (the default), `removed` (or `deleted`), `renamed` or `copied`. `A`, `M`, `D`, `R` and `C` work too |
| `old_path` | the path before a rename or copy; required for `renamed` and `copied`, refused otherwise |

A tag may name only one revision; a tag or file that names a revision that isn't listed is an
error. Relative folders in the file are relative to the file's own folder.

Write ids that name fixed content: Mercurial node hashes rather than local revision numbers, which
change after `hg strip`. Verlato doesn't cache semantic reviews of supplied revisions, so a
rewritten history is never reviewed from stale results.

## File content

### A folder per revision

Each revision's files are in `<dirs>/<revision id>/`: the whole tree as it is at that revision,
not only the changed files.

```text
snapshots/
  r1/schema.hcl
  r2/schema.hcl
  r2/docs/users.md
revisions.json
```

Give the folder with `--revision-dirs snapshots` (relative to the working directory) or with
`"read": {"dirs": "snapshots"}` in the file (relative to the file). Without either, the folders are
next to the revisions file. A revision with a `dir` uses that folder instead. In this mode
`files` can be left out: Verlato compares each revision's folder with the previous one's (files
added, removed and changed; `.git`, `.hg` and `.svn` folders are skipped; a rename shows as a
removal and an addition).

A file the revision lists as added, modified, renamed or copied must exist in its folder, and the
old side of a change must exist in the previous revision's folder.

### A read command

`--read-cmd` names a command that prints a file at a revision on stdout:

```sh
verlato draft json --revisions revisions.json --read-cmd 'hg cat -r {rev} -- {path}' --from-latest-tag
```

Verlato runs it once for each side of each changed file (and caches the result for the run), in
the working directory, with no stdin. It must exit with status 0; a failure stops the run with
the command's stderr. The rules that keep it safe:

- **No shell runs it.** The command line is split into arguments once, before anything is
  substituted, with POSIX shell quoting: whitespace separates arguments, `'...'` is literal,
  `"..."` keeps whitespace (with `\"`, `\\`, `\$` and `` \` `` escapes), and a backslash escapes
  the next character. Nothing else of the shell applies: `$VAR`, `*`, `;`, `|`, `>` and backquotes
  are passed on as they are. To use shell features, write a script and name it as the command.
- **Placeholders stay in their argument.** `{rev}` (the revision id) and `{path}` (the file path)
  are replaced inside the argument they are written in, in one pass, so a value with spaces,
  quotes or `$(...)` stays one argument and is never interpreted, and a value that holds
  `{path}` is not substituted again. `-r{rev}` and `{rev}:{path}` work as single arguments.
- Both placeholders are required, and the program (the first argument) can't be one.
- Revision ids can't start with `-`, and paths can't be absolute or contain `..`. A path can
  still start with `-`, so put `--` before `{path}` when the tool supports it.

In the revisions file, `"read": {"command": ["hg", "cat", "-r", "{rev}", "--", "{path}"]}` gives
the arguments directly, with no splitting (a string is split as `--read-cmd` is).

## Example: Mercurial

This script writes `revisions.json` for the Mercurial repository it runs in, from `hg log`. It
lists file statuses (with renames and copies), keeps tags, and leaves out Mercurial's tagging
commits, which only change `.hgtags`:

```python
#!/usr/bin/env python3
"""Write revisions.json for the Mercurial repository in the current directory."""
import json
import subprocess

TEMPLATE = (
    "{dict(node, author, desc, tags, file_adds, file_mods, file_dels, file_copies,"
    " date=date|rfc3339date)|json}\n"
)
log = subprocess.run(
    ["hg", "log", "-r", "0:.", "-T", TEMPLATE], check=True, capture_output=True, text=True
).stdout

revisions = []
for line in log.splitlines():
    rev = json.loads(line)
    copies = rev["file_copies"]  # {new path: old path}
    renamed = {old for old in copies.values() if old in rev["file_dels"]}
    files = [{"path": path, "status": "modified"} for path in rev["file_mods"]]
    files += [{"path": path, "status": "removed"} for path in rev["file_dels"] if path not in renamed]
    for path in rev["file_adds"]:
        old = copies.get(path)
        if old is None:
            files.append({"path": path, "status": "added"})
        else:
            status = "renamed" if old in renamed else "copied"
            files.append({"path": path, "status": status, "old_path": old})
    files = [f for f in files if f["path"] != ".hgtags"]  # Mercurial's bookkeeping
    tags = [tag for tag in rev["tags"] if tag != "tip"]
    if not files and not tags:
        continue  # a tagging commit: nothing to release, and no file changes
    revisions.append({
        "id": rev["node"],
        "author": rev["author"],
        "date": rev["date"],
        "message": rev["desc"],
        "files": files,
        "tags": tags,
    })

with open("revisions.json", "w") as out:
    json.dump({"schema": "verlato.revisions.v1", "revisions": revisions}, out, indent=2)
```

Then draft from the latest tag, reading files with `hg cat`:

```sh
python3 hg-revisions.py
verlato draft json --revisions revisions.json --read-cmd 'hg cat -r {rev} -- {path}' \
  --from-latest-tag --version 1.0.0
```

`-r 0:.` lists every revision up to the working directory's parent, oldest first. For a
repository with branches and merges, change the revset to the line you release from. To list
only part of the history, start the revset at the base revision: the first revision listed is
compared with an empty tree, so draft from it (`--base <its node>` or a tag on it), not from
before it.

## Example: plain folders

A tool that keeps a snapshot of the project per version needs no file list at all. With the
snapshots in folders named after the versions:

```text
versions/
  revisions.json
  1/schema.hcl
  2/schema.hcl
  3/schema.hcl
```

```json
{
  "schema": "verlato.revisions.v1",
  "revisions": [
    {"id": "1", "message": "Initial model", "tags": ["v0.1.0"]},
    {"id": "2", "message": "feat: add the orders table"},
    {"id": "3", "message": "Rename users.display_name to users.full_name"}
  ]
}
```

```sh
verlato draft json --revisions versions/revisions.json --from-latest-tag --version 0.2.0
```

The folders are next to the revisions file, so no `read` setting is needed. Verlato compares
`2/` with `1/` and `3/` with `2/`, and with the IntentumDiff engine the renamed column makes it a
major release even though the message doesn't say so (HCL follows the `declarative`
[`semver_rules`](concepts.md#schemas-and-data-models) by default). For the first release, before any tag,
use `--from-root`: the first snapshot's files are additions.

## The editor service

The editor service's range methods (`draft.get`, `draft.preview`, `draft.apply`, `draft.review`,
`commit.conventional`, `commit.conventional_many` and the `suggestion.*` methods) take the same
options as parameters, in `params.request` or `params`:

| Parameter | Meaning |
|---|---|
| `revisions` | the revisions file (relative to the service's working directory) |
| `revision_dirs` | as `--revision-dirs` |
| `read_command` | an array of arguments (no splitting), or a command line split as `--read-cmd` is |

```text
→ {"id": 1, "method": "draft.get", "params": {"request": {"base": "v0.1.0", "version": "0.2.0", "revisions": "revisions.json", "read_command": ["hg", "cat", "-r", "{rev}", "--", "{path}"]}}}
```
