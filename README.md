# Docket

A native, local-first app for reviewing a change: what changed, what might be wrong with it, and the exact lines behind every claim.

![The demo review: what changed, with the findings about each change](docs/docket/images/demo-review.png)

**Status:** early, and not released. It is being rewritten from Rust to [Blood](https://github.com/anomalyco/blood); both versions are here, and new work goes into the Blood one. `just dev-desktop` opens the Rust one, which has no pull requests and no models. See `docs/docket/implementation-progress.md`.

## Get set up

You need a Mac with Apple Silicon. On Linux, only the tests and the headless tools work.

1. **Install the basics,** if you don't have them:
   - Apple's command line tools, which include Git: `xcode-select --install`
   - [Rust](https://rustup.rs), [Bun](https://bun.sh) 1.4.5 or newer, and [Node](https://nodejs.org) 24 or newer
   - [`gh`](https://cli.github.com), signed in with `gh auth login`, if you want to review pull requests from GitHub

2. **Get Docket and its tools.** They go into the project folder, not into your system.

   ```sh
   git clone https://github.com/cmoyates/docket.git
   cd docket
   scripts/bootstrap-tools.sh              # just, Blood and the other pinned tools, in .tools/bin
   export PATH="$PWD/.tools/bin:$PATH"     # for this terminal
   just setup                              # dependencies and Git hooks
   just doctor                             # says what is missing, if anything
   ```

3. **Open the demo,** a made-up pull request. It needs no account, key or network.

   ```sh
   just dev-blood --demo
   ```

   Press `s` to analyze it, `j` and `k` to move through the findings, `a` or `r` to accept or reject one, and `⌘K` for everything else. All keys are in [`docs/docket/keyboard.md`](docs/docket/keyboard.md).

## Review something of yours

```sh
just dev-blood --repository ~/code/project --head my-branch     # a branch, compared with main
just dev-blood --pull-request owner/repository#12               # a pull request from GitHub
just dev-blood                                                  # the reviews you have
```

Add `--target BRANCH` if the branch isn't meant for `main`. `target/blood/docket` is the built program, and takes the same options.

### With your ChatGPT plan

Without a model, Docket runs a few checks of its own. To have a model review the change, you can use a ChatGPT Plus or Pro plan. It needs no API key.

1. Sign in. Your browser opens, and OpenAI asks whether Docket may use your plan. The terminal then lists the models that your plan offers.

   ```sh
   just sign-in
   ```

2. Name one of those models:

   ```sh
   just dev-blood --demo --orchestrator packages/orchestrator/src/main.ts \
     --provider chatgpt --model gpt-6.1-sol
   ```

3. Press `s`. Docket shows what it would send and to whom, and sends it only if you agree.

Reviews count against your plan's limits. You can see and limit what Docket uses, or disconnect it, in [ChatGPT's settings](https://chatgpt.com/settings/usage). `just sign-out` signs you out, and `just sign-in --another` changes to another account. This is a preview of OpenAI's, [Sign in with ChatGPT](https://developers.openai.com/siwc/token-sharing-open-source), and can change.

### With an API key from Anthropic or OpenAI

Claude always needs an API key: Docket has no sign-in for Claude plans.

1. Create an API key at [Anthropic](https://platform.claude.com) or [OpenAI](https://platform.openai.com). Reviews are charged to that account, and Docket doesn't show the cost.
2. Put the key in the environment. This way it doesn't end up in your shell's history:

   ```sh
   read -rs ANTHROPIC_API_KEY && export ANTHROPIC_API_KEY     # or OPENAI_API_KEY; paste it, then Return
   ```

3. Name the company and the model:

   ```sh
   just dev-blood --demo --orchestrator packages/orchestrator/src/main.ts \
     --provider anthropic --model claude-sonnet-5-6           # or: --provider openai --model gpt-6-sol
   ```

4. Press `s`. Docket shows what it would send and to whom, and sends it only if you agree.

## What happens to your code

- It stays on this machine, unless you choose a model of Anthropic or OpenAI. Then Docket says which files and lines it would send, and to whom, and sends nothing until you agree. That counts for one repository and one model, and the command palette takes it back.
- Files named like credentials are never sent, and lines that look like secrets are replaced. That works by patterns, which can miss some.
- Docket reads your repository with Git and never writes to it, and it changes nothing on GitHub.
- Reviews, findings and decisions are kept in SQLite files in `~/.docket`, readable by you only and not encrypted. So are downloaded pull requests with their code, and a model's answers, so that both open without a network. Delete a review with `x` in the inbox, or everything by deleting the folder.
- If you signed in with ChatGPT, `~/.docket/chatgpt.json` holds the tokens, readable by you only and not encrypted. Treat it like a password. Docket doesn't see your ChatGPT password or conversations.
- The log holds identifiers and event names, and no code, paths or titles. `just dev-blood --diagnostics` prints a report to read before you share it.

## When something goes wrong

| Message                                                      | What to do                                                                            |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| "another Docket is using this data folder"                   | Close the other window, or pass `--data-folder`                                       |
| "the review database was made by a newer Docket"             | Update Docket. The database was not touched                                           |
| "The branch has new commits"                                 | Load the new version. Your decisions are kept                                         |
| "The repository or these commits can't be read"              | The findings and decisions are still there. The source comes back with the repository |
| "that model needs your API key in the environment"           | Set the key in the same terminal, as above                                            |
| "… didn't accept the API key"                                | Check the key, and that its account may use the model                                 |
| "Docket isn't signed in to ChatGPT"                          | Run `just sign-in`                                                                    |
| "… your ChatGPT plan, or Docket's share of it, is used up"   | Wait for the limit to reset, raise Docket's share in ChatGPT's settings, or use a key |
| "The provider stopped answering", or another failed analysis | Analyze again, or go on by hand                                                       |

## Licence

[MIT](LICENSE). Third-party code in this repository keeps its own licence.

## Development

Start with `CLAUDE.md`. Decisions are in `docs/decisions/`, and the plan is `docs/docket/master-plan.md`.
