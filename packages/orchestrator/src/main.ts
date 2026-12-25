import { Effect, Layer, Logger, Schema, Stream } from "effect";

import { noCache, openAnswerCache } from "./answer-cache.ts";
import { layerLocalProvider } from "./local-provider.ts";
import { layerMockProvider, MockFault } from "./mock-provider.ts";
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

const main = Effect.gen(function* () {
  const [mode = "none", server, model, cachePath] = process.argv.slice(2);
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
