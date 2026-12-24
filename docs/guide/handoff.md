# Release handoff notes

`verlato handoff` prints a **release handoff note** for a range or a pull request: a short
Markdown note that says what the change is and what state the pull request is in. It is for a
repository's release-readiness check and for the person who merges.

The command only reads. It prints the note; **posting it is your workflow's job**
([below](#post-the-note-from-your-workflow)), because writing to the forge is not something
Verlato's open-source core does ([Open core](../open-core.md)).

```sh
verlato handoff --base origin/main --head HEAD            # the note, as Markdown
verlato handoff --base origin/main --head HEAD --format json
verlato handoff --pr 1234                                 # with the read-only GitHub lookup
verlato handoff --pr 1234 --check                         # fail when a required field is unknown
```

```markdown
<!-- verlato-handoff:9f3c2e1b6a7d4c0e8b5a1f2d3c4b5a69788796a5 -->
## Release handoff

- Summary: Empty boards export a header row. Exports keep the board's column order.
- Changesets: 2 (2 fixed)
- Packages touched: demo-cli
- Breaking changes: none
- Changelog fragments: changelog.d/2026-12-01-empty-board-export.md
- Selected publish tag: v1.4.0
- Publish target: crates
- Head SHA: 9f3c2e1b6a7d4c0e8b5a1f2d3c4b5a69788796a5
- Mergeable: MERGEABLE
- Merge state: CLEAN
- Review decision: APPROVED
- Unresolved review threads: 0
- Validation summary: 24 passed, 13 skipped, 0 failed
- Remaining visible blocker: none
```

The same inputs give the same note. No model is involved.

## Where each field comes from

There are two kinds of field, and Verlato keeps them apart.

**What the change is** comes from Verlato's own evidence, for the range `--base..--head`:

| Field | Value |
|---|---|
| `summary` | the first sentence of each of the first two visible entries of the [draft](cli.md#draft-release-notes) for the range, and how many more entries there are |
| `changesets` | how many visible draft items the range has, by section |
| `packages` | the release packages the changed files belong to: the `packages` of `rab.yml` whose `paths` match (a package with no `paths` ships its manifest's directory, as in rab), when the repository has one; otherwise the nearest `Cargo.toml`, `package.json` or `pyproject.toml` above each file |
| `breaking` | the breaking items' titles, or `none` |
| `fragments` | the [fragments](changelog.md#fragments) the range adds or changes. They are read as committed at `--head`, and only they shape the summary, the changesets and the breaking changes: a fragment that is only in the checkout, or that another range added, is not part of the note |
| `publish_tag`, `publish_target` | with a `rab.yml`: the tag (`tag`, with the package's `version`) and the `registry` of the touched packages. Without one they have no source: set them in [`handoff.values`](#configure-the-fields) or pass `--field` |

**The pull request's state** comes only from a source that read it:

| Field | Source |
|---|---|
| `head_sha` | the pull request's head on GitHub; for a plain range (no `--pr`), `--head` as git resolves it |
| `mergeable` | `MERGEABLE` or `CONFLICTING`, from GitHub |
| `merge_state` | GitHub's merge state: `CLEAN`, `BLOCKED`, `BEHIND`, `DIRTY`, `UNSTABLE`, `DRAFT`, ... |
| `review_decision` | `APPROVED`, `CHANGES_REQUESTED`, `REVIEW_REQUIRED`, or `NONE` when the base branch requires no review |
| `unresolved_review_threads` | how many review threads are not resolved |
| `validation_summary` | the head's check runs, counted (`24 passed, 13 skipped, 0 failed`, plus `N pending` while some still run), then `--validation "…"`: what the author ran locally, marked `author:`. A check that a newer run of the same workflow replaced (same event and branch) is not counted, and in GitHub Actions neither is the job that writes the note |
| `remaining_blocker` | what the fields above show: conflicts, a draft, a branch behind its base, failing or running checks, changes requested, a missing review, unresolved threads; `none` only when every one of them was read and shows nothing |

A state field gets its value, in this order, from:

1. `--field id=value` (repeatable);
2. `--state-file state.json`: a JSON object of field ids to values. The keys of
   `gh pr view --json headRefOid,mergeable,mergeStateStatus,reviewDecision` are understood
   too, and `checks` (or `check_runs`) may hold a list of check runs (`name`, `status`,
   `conclusion`) to count;
3. `handoff.values` in `verlato.json`;
4. with `--pr`, the **read-only GitHub lookup**: the same one that names pull requests
   ([PR mapping](concepts.md#pull-request-mapping)). It needs a repository on github.com
   (`origin`, or `VERLATO_GITHUB_REPO`), a token (`GITHUB_TOKEN`, `GH_TOKEN` or the GitHub
   CLI's) and `github_lookup` not `off`. It makes two REST requests (the pull request, the
   head's check runs) and one GraphQL *query* (the review decision and the threads' resolved
   flags, which the REST API does not have). When a check name appears more than once on the
   head, it also reads the head's workflow runs (`actions: read` in a private repository), to
   leave out the checks a newer run replaced; if it cannot, it counts them all and says so on
   stderr. GitHub starts computing an open pull request's mergeability when it is first
   asked, so while there is none Verlato asks again, up to three times over about six seconds.
   It changes nothing.

**A field with no source prints `unknown`.** Verlato does not guess: no token means every
state field is `unknown`; a mergeability GitHub has not computed yet is `unknown`, not
`MERGEABLE`, and so is that of a pull request already merged or closed, when GitHub reports
none; a check run Verlato did not read is never counted as passed. Why a field is
unknown is printed on stderr.

With `--pr` and no `--base`, the range starts at the pull request's base branch
(`origin/<base>`), which the lookup reports. Without the lookup, give `--base`.
The change fields describe the local range, so check out the pull request's head (as the
workflow below does); when `--head` is another commit than the pull request's head, Verlato
says so on stderr.

## Check the note

`--check` prints the note as usual and exits with status 1 when a **required** field is
`unknown`, naming the fields on stderr. By default the required fields are the nine a
release-readiness check usually asks for: `head_sha`, `mergeable`, `merge_state`,
`review_decision`, `publish_tag`, `publish_target`, `unresolved_review_threads`,
`validation_summary` and `remaining_blocker`.

`--check` checks the note, not the pull request: a note that says `CHANGES_REQUESTED` is
complete. Use the JSON document (`--format json`, see
[Output formats](../reference/output-formats.md#the-handoff-document)) to act on the values.

## Configure the fields

The field list, its order and the labels come from the `handoff` section of `verlato.json`,
so the note and the check that reads it agree by construction. The defaults print these
labels: `Summary:`, `Changesets:`, `Packages touched:`, `Breaking changes:`,
`Changelog fragments:`, `Selected publish tag`, `Publish target:`, `Head SHA:`, `Mergeable:`,
`Merge state:`, `Review decision:`, `Unresolved review threads:`, `Validation summary:` and
`Remaining visible blocker:`.

```json
{
  "handoff": {
    "title": "Release handoff",
    "fields": [
      "head_sha",
      "mergeable",
      {"field": "publish_tag", "label": "Selected publish tag", "required": true},
      {"field": "release_owner", "label": "Release owner:", "required": true}
    ],
    "labels": {"head_sha": "Head SHA:"},
    "values": {"publish_target": "crates.io"}
  }
}
```

- `fields` replaces the default list. An entry is a field id, or an object with `field` and
  optionally `label` and `required`. An id Verlato does not know (`release_owner`) is a field
  of your own: its value comes from `--field`, the state file or `values`.
- `labels` relabels fields without restating the list.
- `values` gives fields a fixed value.

See [verlato.json](../reference/configuration.md#handoff).

## The marker

The note's first line is `<!-- verlato-handoff:<head sha> -->` (`unknown` when the head SHA
has no source). It is invisible in a rendered comment. A workflow finds the comment it posted
by the prefix `<!-- verlato-handoff:`, and a readiness check can tell from the SHA whether the
note is for the current head.

## Post the note from your workflow

Verlato prints the note; a job of your own posts it. This example creates the comment on the
first run and updates it afterwards, so a pull request has one note, for its latest head:

```yaml
name: handoff
on:
  pull_request:
    types: [opened, synchronize, reopened, ready_for_review]
  pull_request_review:

permissions:
  contents: read
  checks: read
  actions: read             # to tell which checks a newer run replaced
  pull-requests: write      # for the comment step only

jobs:
  note:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7       # pin actions to a commit in your own workflow
        with:
          ref: ${{ github.event.pull_request.head.sha }}
          fetch-depth: 0                # the range needs the base branch's history
      - run: pip install --pre verlato-core
      - name: Draft the note (read-only)
        env:
          GITHUB_TOKEN: ${{ github.token }}
        run: verlato handoff --pr ${{ github.event.pull_request.number }} > handoff.md
      - name: Create or update the comment
        uses: actions/github-script@v8
        with:
          script: |
            const body = require('fs').readFileSync('handoff.md', 'utf8');
            const {owner, repo} = context.repo;
            const issue_number = context.payload.pull_request.number;
            const comments = await github.paginate(
              github.rest.issues.listComments, {owner, repo, issue_number, per_page: 100});
            const mine = comments.find(c => (c.body || '').startsWith('<!-- verlato-handoff:'));
            if (mine) {
              await github.rest.issues.updateComment({owner, repo, comment_id: mine.id, body});
            } else {
              await github.rest.issues.createComment({owner, repo, issue_number, body});
            }
```

The same step with the GitHub CLI instead of `actions/github-script`:

```yaml
      - name: Create or update the comment
        env:
          GH_TOKEN: ${{ github.token }}
          PR: ${{ github.event.pull_request.number }}
        run: |
          id=$(gh api "repos/$GITHUB_REPOSITORY/issues/$PR/comments?per_page=100" --paginate \
                 --jq '.[] | select(.body | startswith("<!-- verlato-handoff:")) | .id' | head -n 1)
          if [ -n "$id" ]; then
            gh api -X PATCH "repos/$GITHUB_REPOSITORY/issues/comments/$id" -F body=@handoff.md
          else
            gh api -X POST "repos/$GITHUB_REPOSITORY/issues/$PR/comments" -F body=@handoff.md
          fi
```

Things to know:

- **The job itself** is still running while it writes the note, so Verlato leaves it out of the
  checks. It finds it as the workflow run's only job in progress; if other jobs of the same
  workflow run at that moment, give this one no `name`, or it is counted too and stderr says so.
- **Timing.** Right after a push the checks have not finished, and GitHub may need longer than
  Verlato waits to compute mergeability: the first note says `N pending`, and may say `unknown`. Run the job again when that
  changes (the `pull_request_review` trigger above, a `workflow_run` trigger on your CI
  workflow, or a re-run), or add `--check` to a later job that must not pass on an incomplete
  note.
- **Forks.** A `pull_request` run from a fork has a read-only token: the note is drafted, the
  comment step fails. Skip that step for forks, or post from a `workflow_run` job.
- **A workflow that already has the state** can pass it instead of a token:
  `gh pr view "$PR" --json headRefOid,mergeable,mergeStateStatus,reviewDecision > state.json`,
  then `verlato handoff --base "origin/$BASE" --state-file state.json`.
- Posting and updating the comment automatically, across repositories, without a workflow of
  your own, is part of Verlato Enterprise's GitHub App ([Open core](../open-core.md)).
