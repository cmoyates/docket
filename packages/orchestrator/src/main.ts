import { Effect, Layer, Logger, Schema, Stream } from "effect";

import { layerMockProvider, MockFault } from "./mock-provider.ts";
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

const main = Effect.gen(function* () {
  // The fault to act out, for tests of Docket's side.
  const fault = yield* Schema.decodeUnknownEffect(MockFault)(process.argv[2] ?? "none");
  yield* runSession(lines, write).pipe(Effect.provide(layerMockProvider({ fault, pace: 40 })));
}).pipe(Effect.provide(Layer.mergeAll(layerLogs)));

const exit = await Effect.runPromiseExit(main);
// Reading stdin would keep the process alive after its work is done.
process.exit(exit._tag === "Success" ? 0 : 1);
