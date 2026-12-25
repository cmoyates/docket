# Docket

A native, local-first app for reviewing a change: what changed, what might be wrong with it, and the exact lines behind every claim.

![The demo review: what changed, with the findings about each change](docs/docket/images/demo-review.png)

**Status:** early. The offline review works. There is no GitHub access and no live AI provider yet. See `docs/docket/implementation-progress.md`.

## Run it

You need macOS on Apple Silicon, Rust through rustup, Bun, Node 24, `just` and Git. Linux builds and runs the tests and the headless tools.

```sh
just setup
just dev-desktop                                                    # the inbox
just dev-desktop --demo                                             # a synthetic pull request
just dev-desktop --repository ~/code/project --head my-branch       # a change of yours, against main
```

Keys are listed in `docs/docket/keyboard.md`.

## What happens to your code

- Everything stays on this machine. This version makes no network requests.
- Docket reads your repository with Git and never writes to it.
- Reviews, findings and decisions are kept in `~/.docket`, readable by you only. Source text is not stored there. Delete a review with `x` in the inbox, or everything by deleting the folder.
- The log holds identifiers and event names, and no code, paths or titles. `just dev-desktop --diagnostics` prints a report to read before you share it.

## When something goes wrong

| Message                                                      | What to do                                                                            |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| "another Docket is using this data folder"                   | Close the other window, or pass `--data-folder`                                       |
| "the review database was made by a newer Docket"             | Update Docket. The database was not touched                                           |
| "The branch has new commits"                                 | Load the new version. Your decisions are kept                                         |
| "The repository or these commits can't be read"              | The findings and decisions are still there. The source comes back with the repository |
| "The provider stopped answering", or another failed analysis | Analyze again, or go on by hand                                                       |

## Development

Start with `CLAUDE.md`. Decisions are in `docs/decisions/`, and the plan is `docs/docket/master-plan.md`.
