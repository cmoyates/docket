# Docket

A native, local-first app for reviewing a change: what changed, what might be wrong with it, and the exact lines behind every claim.

![The demo review: what changed, with the findings about each change](docs/docket/images/demo-review.png)

**Status:** early, and not released. It is being rewritten from Rust to [Blood](https://github.com/anomalyco/blood); both versions are here, and new work goes into the Blood one. See `docs/docket/implementation-progress.md`.

## Run it

You need macOS on Apple Silicon, Blood, Rust through rustup, Bun, Node 24, `just` and Git. Linux builds and runs the tests and the headless tools.

```sh
just setup
just dev-blood                                                      # the inbox
just dev-blood --demo                                               # a synthetic pull request
just dev-blood --repository ~/code/project --head my-branch         # a change of yours, against main
just dev-blood --pull-request owner/repository#12                   # from GitHub, with your own `gh`
```

`just dev-desktop` opens the Rust version, which has no pull requests and no models.

### With a model

Docket finds some problems without a model. To ask one, add `--orchestrator packages/orchestrator/src/main.ts` and one of these:

```sh
--model claude-sonnet-5-6 --provider anthropic      # needs ANTHROPIC_API_KEY in the environment
--model gpt-6-sol --provider openai                 # needs OPENAI_API_KEY in the environment
--model qwen3                                       # on this computer, in Ollama, LM Studio or llama.cpp
```

The first two cost money, and Docket doesn't show how much.

Keys are listed in `docs/docket/keyboard.md`.

## What happens to your code

- It stays on this machine, unless you choose a model that runs elsewhere. Then Docket says which files and lines it would send, and to whom, and sends nothing until you agree. That counts for one repository and one model, and the command palette takes it back.
- Files named like credentials are never sent, and lines that look like secrets are replaced. That works by patterns, which can miss some.
- Docket reads your repository with Git and never writes to it, and it changes nothing on GitHub.
- Reviews, findings and decisions are kept in SQLite files in `~/.docket`, readable by you only and not encrypted. So are downloaded pull requests with their code, and a model's answers, so that both open without a network. Delete a review with `x` in the inbox, or everything by deleting the folder.
- The log holds identifiers and event names, and no code, paths or titles. `just dev-blood --diagnostics` prints a report to read before you share it.

## When something goes wrong

| Message                                                      | What to do                                                                            |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| "another Docket is using this data folder"                   | Close the other window, or pass `--data-folder`                                       |
| "the review database was made by a newer Docket"             | Update Docket. The database was not touched                                           |
| "The branch has new commits"                                 | Load the new version. Your decisions are kept                                         |
| "The repository or these commits can't be read"              | The findings and decisions are still there. The source comes back with the repository |
| "The provider stopped answering", or another failed analysis | Analyze again, or go on by hand                                                       |

## Licence

[MIT](LICENSE). Third-party code in this repository keeps its own licence.

## Development

Start with `CLAUDE.md`. Decisions are in `docs/decisions/`, and the plan is `docs/docket/master-plan.md`.
