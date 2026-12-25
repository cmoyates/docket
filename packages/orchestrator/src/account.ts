import { Effect, Redacted, Result } from "effect";

import { accessToken, OPENAI, readAccount } from "./chatgpt-account.ts";
import type { Addresses } from "./chatgpt-account.ts";
import { signIn, signOut } from "./chatgpt-sign-in.ts";
import type { Access } from "./cloud-provider.ts";
import { CATALOGS, listModels } from "./model-list.ts";
import { rejected } from "./model-review.ts";
import type { ProviderFailure } from "./provider.ts";

// The reviewer's accounts, for `just sign-in` and for the settings in Docket's window.

/** What happened. The window reads these as lines of JSON, so every event has every field. */
export interface AccountEvent {
  readonly kind: "open" | "signed-in" | "signed-out" | "models" | "failed";
  /** An address to open, who signed in, or what went wrong. */
  readonly text: string;
  readonly names: readonly string[];
}

const event = (
  kind: AccountEvent["kind"],
  text = "",
  names: readonly string[] = [],
): AccountEvent => ({ kind, text, names });

interface Surroundings {
  /** Where the ChatGPT account is kept. */
  readonly path: string;
  readonly report: (event: AccountEvent) => Effect.Effect<void>;
  /** The API key of a company, if there is one. */
  readonly keyFor: (access: "anthropic" | "openai") => string | undefined;
  readonly addresses?: Addresses;
  readonly catalogs?: Record<Access, string>;
}

const UNCONFIRMED =
  "OpenAI didn't confirm it. Disconnect Docket at https://chatgpt.com/settings/usage to be sure.";

const isSignedIn = (path: string) =>
  readAccount(path).pipe(
    Effect.map((account) => account?.tokens !== undefined),
    Effect.orElseSucceed(() => false),
  );

const planModels = Effect.fnUntraced(function* (surroundings: Surroundings) {
  const { addresses = OPENAI, catalogs = CATALOGS, path, report } = surroundings;
  if (!(yield* isSignedIn(path))) {
    return yield* report(event("signed-out"));
  }
  const renewed = yield* Effect.result(accessToken(path, addresses));
  if (Result.isFailure(renewed)) {
    // The sign-in may have ended just now.
    return (yield* isSignedIn(path))
      ? yield* renewed.failure
      : yield* report(event("signed-out", renewed.failure.message));
  }
  const token = renewed.success;
  return yield* report(event("models", "", yield* listModels("chatgpt", token, catalogs.chatgpt)));
});

const keyModels = Effect.fnUntraced(function* (
  access: "anthropic" | "openai",
  { catalogs = CATALOGS, keyFor, report }: Surroundings,
) {
  const key = keyFor(access);
  if (key === undefined) {
    return yield* rejected("There is no API key.");
  }
  const names = yield* listModels(access, Redacted.make(key), catalogs[access]);
  return yield* report(event("models", "", names));
});

const leave = Effect.fnUntraced(function* (forget: boolean, surroundings: Surroundings) {
  const { addresses = OPENAI, path, report } = surroundings;
  const confirmed = yield* signOut({ addresses, path }, forget);
  yield* report(event("signed-out", confirmed ? "" : UNCONFIRMED));
});

const enter = Effect.fnUntraced(function* (another: boolean, surroundings: Surroundings) {
  const { addresses = OPENAI, path, report } = surroundings;
  if (another) {
    yield* leave(true, surroundings);
  }
  const open = (address: string) => report(event("open", address));
  yield* report(event("signed-in", yield* signIn({ addresses, open, path })));
  // Without the list the reviewer is signed in all the same.
  yield* planModels(surroundings).pipe(
    Effect.catchTag("ProviderFailure", () => report(event("models"))),
  );
});

const COMMANDS = new Map<
  string,
  (surroundings: Surroundings) => Effect.Effect<void, ProviderFailure>
>([
  ["sign-in", (surroundings) => enter(false, surroundings)],
  ["sign-in --another", (surroundings) => enter(true, surroundings)],
  ["sign-out", (surroundings) => leave(false, surroundings)],
  ["models chatgpt", planModels],
  ["models anthropic", (surroundings) => keyModels("anthropic", surroundings)],
  ["models openai", (surroundings) => keyModels("openai", surroundings)],
]);

/** Does what `words` say, and reports it. Returns whether it worked. */
export const runAccount = (words: readonly string[], surroundings: Surroundings) => {
  const command = COMMANDS.get(words.join(" "));
  const work =
    command === undefined
      ? Effect.fail(rejected(`Use one of: ${[...COMMANDS.keys()].join(", ")}`))
      : command(surroundings);
  return work.pipe(
    Effect.as(true),
    Effect.catchTag("ProviderFailure", ({ message }) =>
      surroundings.report(event("failed", message)).pipe(Effect.as(false)),
    ),
  );
};

const IN_WORDS: Record<AccountEvent["kind"], (event: AccountEvent) => string> = {
  open: ({ text }) =>
    `Sign in with ChatGPT in your browser. If it doesn't open, go to:\n\n${text}\n`,
  "signed-in": ({ text }) =>
    `Signed in as ${text}. Docket can now use your ChatGPT plan.\nSee and limit what it uses at https://chatgpt.com/settings/usage`,
  "signed-out": ({ text }) => `Signed out. ${text}`.trim(),
  models: ({ names }) =>
    names.length > 0 ? `Models: ${names.join(", ")}` : "There is no list of models.",
  failed: ({ text }) => text,
};

/** What `happened`, for a terminal. */
export const inWords = (happened: AccountEvent): string => IN_WORDS[happened.kind](happened);
