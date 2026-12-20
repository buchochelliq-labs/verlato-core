# Draft the notes

**Draft release notes** reads every commit between your latest tag and `HEAD`, groups related
commits into changes, and writes one line for each.

It works from what the code actually changed, not only from commit messages, so a commit
called `wip` that renames a public function is still described, and flagged.

To use a different range, change **Since** or **Up to** before drafting, or right-click a tag
or commit in the **Repository** view.
