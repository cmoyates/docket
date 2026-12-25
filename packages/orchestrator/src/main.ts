import { Effect, Layer, Logger, Redacted, Schema, Stream } from "effect";

import { noCache, openAnswerCache } from "./answer-cache.ts";
import { layerCloudProvider } from "./cloud-provider.ts";
import type { Company } from "./cloud-provider.ts";
import { layerLocalProvider } from "./local-provider.ts";
import { layerMockProvider, MockFault } from "./mock-provider.ts";
import { rejected } from "./model-review.ts";
import { runSession } from "./session.ts";

// stdout belongs to the protocol. Logs go to stderr, and hold identifiers and counts only.
const layerLogs = Logger.layer([Logger.withConsoleError(Logger.formatJson)]);

// Bun reads a .env file in the folder it starts in, and `fetch` obeys a proxy named there. Then a
// file could send what is meant for this computer to another one.
for (const name of ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]) {
  delete process.env[name];
  delete process.env[name.toLowerCase()];
}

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

const cacheAt = (path: string | undefined) =>
  path === undefined ? Effect.succeed(noCache) : openAnswerCache(path);

const cloudProvider = Effect.fnUntraced(function* (
  company: Company,
  [model, cachePath]: readonly string[],
) {
  const key = process.env[KEY_NAMES[company]] ?? "";
  if (model === undefined || key === "") {
    return yield* rejected(`${company} needs a model and ${KEY_NAMES[company]}`);
  }
  const cache = yield* cacheAt(cachePath);
  return layerCloudProvider({ apiKey: Redacted.make(key), cache, company, model });
});

const serverProvider = Effect.fnUntraced(function* (
  mayRunInCloud: boolean,
  [server, model, cachePath]: readonly string[],
) {
  if (server === undefined || model === undefined) {
    return yield* rejected("a model server needs an address and a model");
  }
  const cache = yield* cacheAt(cachePath);
  return layerLocalProvider({ cache, server, model, mayRunInCloud });
});

const mockProvider = (fault: string) =>
  // The fault to act out, for tests of Docket's side.
  Schema.decodeUnknownEffect(MockFault)(fault).pipe(
    Effect.map((known) => layerMockProvider({ fault: known, pace: 40 })),
  );

const chosenProvider = ([mode = "none", ...rest]: readonly string[]) => {
  switch (mode) {
    case "anthropic":
    case "openai": {
      return cloudProvider(mode, rest);
    }
    case "local":
    case "cloud": {
      return serverProvider(mode === "cloud", rest);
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
