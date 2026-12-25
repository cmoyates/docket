import { decodeProviderEvent, MAX_MESSAGE_BYTES, PROTOCOL_VERSION } from "@docket/contracts";
import type { ProviderEvent } from "@docket/contracts";
import { Effect, Schedule, Stream } from "effect";

import { MAX_PROSE, plainText } from "./plain-text.ts";
import { AnalysisProvider, ProviderFailure } from "./provider.ts";
import type { AnalysisProviderShape, AnalyzeRequest, Proposal } from "./provider.ts";

/** A little less than Docket's own limit, so that the provider's silence is reported as such. */
const SILENCE_LIMIT = "25 seconds";
const MAX_RETRIES = 2;

type EventBody = Pick<ProviderEvent, "kind" | "payload">;

const encodedBytes = (value: unknown): number =>
  new TextEncoder().encode(JSON.stringify(value)).byteLength;

const envelope = (request: AnalyzeRequest, sequence: number, body: EventBody): unknown => ({
  protocolVersion: PROTOCOL_VERSION,
  eventId: `${request.runId}:${sequence}`,
  reviewId: request.reviewId,
  runId: request.runId,
  sequence,
  snapshot: request.snapshot,
  kind: body.kind,
  payload: body.payload,
});

const unusable = new ProviderFailure({
  category: "protocol",
  message: "The provider's answer didn't fit the protocol.",
  retryable: false,
});

/**
 * Tries again after a passing failure, but only while nothing has been passed on: a second
 * attempt would repeat what Docket has already stored.
 */
const analyzeWithRetries = (
  provider: AnalysisProviderShape,
  request: AnalyzeRequest,
): Stream.Stream<Proposal, ProviderFailure> =>
  Stream.suspend(() => {
    let passedOn = false;
    return provider.analyze(request).pipe(
      Stream.timeoutOrElse({
        duration: SILENCE_LIMIT,
        orElse: () =>
          Stream.fail(
            new ProviderFailure({
              category: "timeout",
              message: "The provider stopped answering.",
              retryable: true,
            }),
          ),
      }),
      Stream.tap(() =>
        Effect.sync(() => {
          passedOn = true;
        }),
      ),
      Stream.retry(
        Schedule.exponential("500 millis").pipe(
          Schedule.setInputType<ProviderFailure>(),
          Schedule.while(
            ({ attempt, input }) => input.retryable && !passedOn && attempt <= MAX_RETRIES,
          ),
        ),
      ),
    );
  });

/** Checks each proposal as Docket will, so that a bad one ends the run with a reason. */
const checked = (
  request: AnalyzeRequest,
  proposals: Stream.Stream<Proposal, ProviderFailure>,
): Stream.Stream<Proposal, ProviderFailure> =>
  proposals.pipe(
    Stream.mapEffect((proposal) => {
      const event = envelope(request, 0, proposal);
      return encodedBytes(event) > MAX_MESSAGE_BYTES
        ? Effect.fail(unusable)
        : decodeProviderEvent(event).pipe(
            Effect.as(proposal),
            Effect.mapError(() => unusable),
          );
    }),
  );

/**
 * One run as Docket's protocol has it: a start, numbered proposals, and exactly one end. It
 * doesn't fail; a failure is its last event.
 */
export const runAnalysis = (
  request: AnalyzeRequest,
): Stream.Stream<unknown, never, AnalysisProvider> =>
  Stream.unwrap(
    Effect.gen(function* () {
      const provider = yield* AnalysisProvider;
      const started: EventBody = { kind: "run.started", payload: provider.identity };
      const completed: EventBody = { kind: "run.completed", payload: {} };
      const proposals = checked(request, analyzeWithRetries(provider, request)).pipe(
        Stream.map((proposal): EventBody => proposal),
        // A provider that knows its usage completes the run itself.
        Stream.concat(Stream.succeed(completed)),
        Stream.takeUntil((body) => body.kind === "run.completed"),
        Stream.catchTag("ProviderFailure", ({ category, message, retryable }) =>
          Stream.succeed<EventBody>({
            kind: "run.failed",
            payload: { category, message: plainText(message, MAX_PROSE), retryable },
          }),
        ),
      );
      return Stream.succeed(started).pipe(
        Stream.concat(proposals),
        Stream.mapAccum(
          () => 0,
          (sequence, body) => [sequence + 1, [envelope(request, sequence, body)]] as const,
        ),
      );
    }),
  );
