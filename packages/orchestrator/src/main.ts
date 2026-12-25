import { Effect, Layer, Logger, Redacted, Schema, Stream } from "effect";

import { noCache, openAnswerCache } from "./answer-cache.ts";
import { layerCloudProvider } from "./cloud-provider.ts";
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

const main = Effect.gen(function* () {
  const [mode = "none", ...rest] = process.argv.slice(2);
  if (mode === "anthropic" || mode === "openai") {
    const [model, cachePath] = rest;
    const key = process.env[KEY_NAMES[mode]];
    if (model === undefined || key === undefined || key === "") {
      return yield* rejected(`${mode} needs a model and ${KEY_NAMES[mode]}`);
    }
    const cache = cachePath === undefined ? noCache : yield* openAnswerCache(cachePath);
    return yield* runSession(lines, write).pipe(
      Effect.provide(
        layerCloudProvider({ apiKey: Redacted.make(key), cache, company: mode, model }),
      ),
    );
  }
  const [server, model, cachePath] = rest;
  if ((mode === "local" || mode === "cloud") && server !== undefined && model !== undefined) {
    const cache = cachePath === undefined ? noCache : yield* openAnswerCache(cachePath);
    return yield* runSession(lines, write).pipe(
      Effect.provide(layerLocalProvider({ cache, server, model, mayRunInCloud: mode === "cloud" })),
    );
  }
  // The fault to act out, for tests of Docket's side.
  const fault = yield* Schema.decodeUnknownEffect(MockFault)(mode);
  return yield* runSession(lines, write).pipe(
    Effect.provide(layerMockProvider({ fault, pace: 40 })),
  );
}).pipe(Effect.scoped, Effect.provide(Layer.mergeAll(layerLogs)));

const exit = await Effect.runPromiseExit(main);
// Reading stdin would keep the process alive after its work is done.
process.exit(exit._tag === "Success" ? 0 : 1);
