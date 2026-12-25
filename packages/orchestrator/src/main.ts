import { execFile } from "node:child_process";

import { Effect, Layer, Logger, Redacted, Schema, Stream } from "effect";

import { inWords, runAccount } from "./account.ts";
import type { AccountEvent } from "./account.ts";
import { noCache, openAnswerCache } from "./answer-cache.ts";
import { accessToken, accountPath } from "./chatgpt-account.ts";
import { layerCloudProvider } from "./cloud-provider.ts";
import type { Access } from "./cloud-provider.ts";
import { layerMockProvider, MockFault } from "./mock-provider.ts";
import { rejected } from "./model-review.ts";
import { runSession } from "./session.ts";

// stdout belongs to the protocol. Logs go to stderr, and hold identifiers and counts only.
const layerLogs = Logger.layer([Logger.withConsoleError(Logger.formatJson)]);

const lines = Stream.fromAsyncIterable<Uint8Array, Error>(
  process.stdin,
  () => new Error("stdin failed"),
).pipe(Stream.decodeText, Stream.splitLines);

/** Done once the line is on its way: the program could end before. */
const writeLine = (line: string) =>
  Effect.callback<void, Error>((resume) => {
    process.stdout.write(`${line}\n`, (error) => {
      resume(error ? Effect.fail(error) : Effect.void);
    });
  });

const write = (message: unknown) => writeLine(JSON.stringify(message));

/** Where each company's key is. Docket passes on the chosen one's only. */
const KEY_NAMES = { anthropic: "ANTHROPIC_API_KEY", openai: "OPENAI_API_KEY" } as const;

const keyFor = (access: keyof typeof KEY_NAMES) => {
  const key = process.env[KEY_NAMES[access]] ?? "";
  return key === "" ? undefined : key;
};

/** The secret to ask with: the environment's key, or the token of the ChatGPT account. */
const secretFor = (access: Access) => {
  if (access === "chatgpt") {
    return Effect.succeed(accessToken(accountPath()));
  }
  const key = keyFor(access);
  return key === undefined
    ? Effect.fail(
        rejected(
          `Docket has no API key for this. Add it in its settings, or as ${KEY_NAMES[access]}.`,
        ),
      )
    : Effect.succeed(Effect.succeed(Redacted.make(key)));
};

const cloudProvider = Effect.fnUntraced(function* (
  access: Access,
  [model, cachePath]: readonly string[],
) {
  if (model === undefined) {
    return yield* rejected(`${access} needs a model`);
  }
  const secret = yield* secretFor(access);
  const cache = cachePath === undefined ? noCache : yield* openAnswerCache(cachePath);
  return layerCloudProvider({ access, cache, model, secret });
});

const mockProvider = (fault: string) =>
  // The fault to act out, for tests of Docket's side.
  Schema.decodeUnknownEffect(MockFault)(fault).pipe(
    Effect.map((known) => layerMockProvider({ fault: known, pace: 40 })),
  );

const chosenProvider = ([mode = "none", ...rest]: readonly string[]) => {
  switch (mode) {
    case "anthropic":
    case "openai":
    case "chatgpt": {
      return cloudProvider(mode, rest);
    }
    default: {
      return mockProvider(mode);
    }
  }
};

const openInBrowser = (address: string) =>
  Effect.sync(() => {
    const opener = process.platform === "darwin" ? "/usr/bin/open" : "xdg-open";
    // The address is on screen as well, so a browser that doesn't open is no failure.
    execFile(opener, [address], () => undefined);
  });

const reportAccount = (words: (happened: AccountEvent) => string) => (happened: AccountEvent) =>
  // Nobody may be listening any more, and the work goes on.
  writeLine(words(happened)).pipe(
    Effect.ignore,
    Effect.andThen(happened.kind === "open" ? openInBrowser(happened.text) : Effect.void),
  );

/** `account` is for a terminal, and `account-events` for Docket's window. */
const ACCOUNT_REPORTS: Record<string, ReturnType<typeof reportAccount>> = {
  account: reportAccount(inWords),
  "account-events": reportAccount((happened) => JSON.stringify(happened)),
};

const [mode = "", ...words] = process.argv.slice(2);

const review = Effect.gen(function* () {
  const provider = yield* chosenProvider(process.argv.slice(2));
  return yield* runSession(lines, write).pipe(Effect.provide(provider));
}).pipe(Effect.scoped, Effect.provide(Layer.mergeAll(layerLogs)));

const report = ACCOUNT_REPORTS[mode];
const main =
  report === undefined
    ? review
    : runAccount(words, { keyFor, path: accountPath(), report }).pipe(
        Effect.filterOrFail((worked) => worked),
      );

const exit = await Effect.runPromiseExit(main);
// Reading stdin would keep the process alive after its work is done.
process.exit(exit._tag === "Success" ? 0 : 1);
