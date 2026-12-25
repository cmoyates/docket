# 14. Everything is kept on this computer, and a model is the reviewer's choice

Status: accepted (2026-12-25). Replaces the model half of [ADR 0009](0009-model-privacy-and-blood-isolation.md). [ADR 0015](0015-sign-in-with-chatgpt.md) adds a sign-in as another way to reach OpenAI.

## Context

A review should open in an instant and without a network, also when it is about a pull request on GitHub or was made with a model in the cloud. ADR 0009 refused every provider that sends code elsewhere until there was a consent question.

## Decision: storage

- Everything is kept in SQLite files in the data folder. `reviews.sqlite` holds the reviews, `pull-requests.sqlite` what GitHub said about a pull request, `answers.sqlite` what a model answered, `consents.sqlite` what may be sent to whom. Consent is for one repository, and not for its folder: another repository put in the same place needs its own. A pull request's commits are in a Git repository beside them.
- Blood's own `bsqlite` reads and writes Docket's files. They stay ordinary SQLite files. The orchestrator writes `answers.sqlite` with the SQLite that comes with Bun.
- The network is used for two things only: downloading a pull request when the reviewer asks, through their own `gh` and `git`, and models: asking one, listing them, and signing in.
- An answer is found again by everything that decides it: the model, the instructions and the code. The same code is not sent or paid for twice. Deleting a review deletes the answers that were kept for it.

## Decision: models

- Until the reviewer chooses a model, in the settings or with `--provider` and `--model`, no code leaves this computer. The settings are kept in `settings.json` in the data folder. The command line overrides them for one start.
- A model is one of Anthropic's or OpenAI's. Models on this computer, through Ollama and the like, were built first and taken out again: two companies are enough for now, and that code needed its own checks that a model which looks local is.
- Anthropic and OpenAI are reached through `@effect/ai-anthropic` and `@effect/ai-openai`. They match the Effect version that the orchestrator is written in, so there is no second way to handle failures, time limits and schemas, as Vercel's AI SDK would bring.
- Before code leaves this computer, Docket names the model, its company, the files, the number of lines and what is kept back. The answer counts for one repository and one model, and can be taken back.
- The API key comes from the environment, or from the macOS keychain, where the settings put it. Only the chosen company's reaches the orchestrator, in its environment. It is never an argument, never logged, and never in a file of Docket's.
- OpenAI is asked not to store the request. What a company keeps by its own terms is outside Docket's control.

## Considered: LiveStore

[LiveStore](https://livestore.dev) keeps an append-only log of events in SQLite and syncs it between clients. It is for apps written in TypeScript. Docket's window and storage are Blood, so it would be a second source of truth beside `bsqlite`, in a process that only lives for one analysis. Its log is also hard to square with deleting a review for good. It is worth another look if reviews are to follow a person between computers, or if Docket gets a web version.

## Consequences

- Source text is now stored: a downloaded pull request's commits, and the parts of code that a model quotes. The data folder is private to the user's account, and not encrypted.
- Deleting the review of a pull request leaves its commits in the shared copy of the repository while another pull request of that repository is kept.
- Effect marks its AI packages as unstable, so an upgrade can break them. Their versions are exact, and tests run them against pretend servers of both companies.
- Costs are not shown or limited beyond the length of an answer.
