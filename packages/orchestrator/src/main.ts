import { Effect, Layer, Logger, Redacted, Schema, Stream } from "effect";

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

const write = (message: unknown) =>
  Effect.callback<void, Error>((resume) => {
    process.stdout.write(`${JSON.stringify(message)}\n`, (error) => {
      resume(error ? Effect.fail(error) : Effect.void);
    });
  });

/** Where each company's key is. Docket passes on the chosen one's only. */
const KEY_NAMES = { anthropic: "ANTHROPIC_API_KEY", openai: "OPENAI_API_KEY" } as const;

/** The secret to ask with: the environment's key, or the token of `just sign-in`. */
const secretFor = (access: Access) => {
  if (access === "chatgpt") {
    return Effect.succeed(accessToken(accountPath()));
  }
  const key = process.env[KEY_NAMES[access]] ?? "";
  return key === ""
    ? Effect.fail(rejected(`${access} needs ${KEY_NAMES[access]}`))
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

const main = Effect.gen(function* () {
  const provider = yield* chosenProvider(process.argv.slice(2));
  return yield* runSession(lines, write).pipe(Effect.provide(provider));
}).pipe(Effect.scoped, Effect.provide(Layer.mergeAll(layerLogs)));

const exit = await Effect.runPromiseExit(main);
// Reading stdin would keep the process alive after its work is done.
process.exit(exit._tag === "Success" ? 0 : 1);
