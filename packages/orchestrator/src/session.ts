import { decodeHostMessage, PROTOCOL_VERSION } from "@docket/contracts";
import { Data, Effect, Option, Sink, Stream } from "effect";

import { AnalysisProvider } from "./provider.ts";
import { runAnalysis } from "./run-analysis.ts";

/** Docket sent something that isn't the protocol. The text of it is not kept. */
class InvalidRequest extends Data.TaggedError("InvalidRequest") {}

const decode = (line: string) =>
  decodeHostMessage(line).pipe(Effect.mapError(() => new InvalidRequest()));

/**
 * One conversation with Docket: greet, take one request, stream the run. A second line, which
 * can only be a cancellation, or the end of the input stops the run at once.
 */
export const runSession = <E, E2, R2>(
  lines: Stream.Stream<string, E>,
  write: (message: unknown) => Effect.Effect<void, E2, R2>,
) =>
  Effect.gen(function* () {
    const provider = yield* AnalysisProvider;
    yield* write({
      protocolVersion: PROTOCOL_VERSION,
      provider: provider.identity.name,
      sendsCodeElsewhere: provider.sendsCodeElsewhere,
    });
    const [first, rest] = yield* Stream.peel(lines, Sink.head<string>());
    if (Option.isNone(first)) {
      return;
    }
    const request = yield* decode(first.value);
    if (request.type !== "analyze") {
      return;
    }
    yield* Effect.logInfo("analysis started").pipe(
      Effect.annotateLogs({ runId: request.runId, files: request.files.length }),
    );
    yield* Effect.raceFirst(
      Stream.runForEach(runAnalysis(request), write),
      Stream.runHead(rest).pipe(Effect.andThen(Effect.logInfo("analysis stopped by Docket"))),
    );
  }).pipe(Effect.scoped);
