# 15. A ChatGPT plan can pay for a review

Status: accepted (2026-12-25). Adds to [ADR 0014](0014-local-first-with-models-of-choice.md).

## Context

An API key needs an account with credit of its own. Many reviewers already pay for ChatGPT. OpenAI has a preview for open-source apps, [Sign in with ChatGPT](https://developers.openai.com/siwc/token-sharing-open-source), with which Plus and Pro users let an app use their plan.

## Decision

- The reviewer signs in from the settings, with the browser, and chooses a model of the plan's. `just sign-in`, `just sign-out` and `--provider chatgpt` do the same from a terminal. API keys work as before.
- Docket registers itself for each account through OpenAI's public flow, with PKCE. There is no client secret in the code, and no server of ours.
- The sign-in is in the orchestrator's package. The window starts it as a helper and reads what happened as lines of JSON. It never sees a token, and only checks that the file with the account exists.
- The account is kept in `~/.docket/chatgpt.json`, whichever data folder is used, with mode 0600. It holds the tokens, what OpenAI calls Docket, and a random name for this computer. It exists only while the reviewer is signed in. Without tokens, the rest is in `chatgpt-signed-out.json` beside it. When OpenAI says that the sign-in has ended, the tokens are deleted. The email address is shown once and not kept.
- The question before code is sent names the plan. Consent for an API key doesn't count for the plan, or the other way round.
- A plan only takes streamed requests. Docket reads the stream to its end and takes the answer as a whole, so what follows is the same for every provider.
- `jose` checks the signature of OpenAI's identity token. It has no dependencies, and checking signatures is not something to write ourselves.

## Considered: the sign-in of the Codex command line

It is on many computers already, but its tokens were given to Codex. Docket would act under another app's name, and break whenever Codex changes its file. OpenAI offers the route above for apps like this one.

## Consequences

- Whoever can read the reviewer's files can use their plan until they sign out or disconnect Docket. The macOS keychain would be better, and is worth doing with a signed app.
- The preview can change or end. API keys remain.
- Claude has no such route here, and needs an API key.
- A plan takes no limit on the length of an answer, so only Docket's limit on time ends a long one.
