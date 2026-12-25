import { decodeProviderEvent } from "@docket/contracts";
import { Effect, Layer, Schema, Stream } from "effect";

import script from "../../../fixtures/analysis/auth-regression.json" with { type: "json" };
import { AnalysisProvider, ProviderFailure } from "./provider.ts";
import type { AnalyzeRequest, Proposal } from "./provider.ts";

/** How the mock misbehaves, if it does. The same faults as the Rust mock's. */
export const MockFault = Schema.Literals(["none", "fail", "flaky", "stall", "crash", "nonsense"]);
export type MockFault = typeof MockFault.Type;

const FAULT_POSITION = 8;

const Script = Schema.Struct({
  heads: Schema.Record(Schema.String, Schema.Record(Schema.String, Schema.Int)),
  events: Schema.Array(Schema.Struct({ kind: Schema.String, payload: Schema.Json })),
});

const damaged = new ProviderFailure({
  category: "internal",
  message: "The demo script is damaged.",
  retryable: false,
});

/** Moves the cited lines of the new side to where they are in this head. */
const moved = (proposal: Proposal, shifts: Readonly<Record<string, number>>): Proposal => {
  if (proposal.kind !== "evidence.proposed" || proposal.payload.side !== "new") {
    return proposal;
  }
  const { endLine, startLine } = proposal.payload.lines;
  const shift = shifts[proposal.payload.path] ?? 0;
  const lines = { startLine: startLine + shift, endLine: endLine + shift };
  return { kind: proposal.kind, payload: { ...proposal.payload, lines } };
};

const proposalsFor = Effect.fn("MockProvider.proposalsFor")(
  function* (request: AnalyzeRequest) {
    const { events, heads } = yield* Schema.decodeEffect(Script)(script);
    const shifts = heads[request.snapshot.headSha];
    if (shifts === undefined) {
      return yield* new ProviderFailure({
        category: "rejected",
        message: "The demo provider only knows the demo change. You can still review by hand.",
        retryable: false,
      });
    }
    const { reviewId, runId, snapshot } = request;
    const checked = yield* Effect.forEach(events, ({ kind, payload }) =>
      decodeProviderEvent({
        protocolVersion: "1.0",
        eventId: "script",
        reviewId,
        runId,
        sequence: 0,
        snapshot,
        kind,
        payload,
      }),
    );
    return checked.flatMap((event) =>
      event.kind === "run.started" || event.kind === "run.failed" || event.kind === "run.cancelled"
        ? []
        : [moved(event, shifts)],
    );
  },
  Effect.catchTag("SchemaError", () => Effect.fail(damaged)),
);

const passing = new ProviderFailure({
  category: "unavailable",
  message: "The demo provider was asked to fail.",
  retryable: true,
});

/** The review with a fault in place of its ninth event. */
const withFault = (
  review: Stream.Stream<Proposal, ProviderFailure>,
  fault: Exclude<MockFault, "none" | "flaky">,
): Stream.Stream<Proposal, ProviderFailure> => {
  const faults: Record<typeof fault, Stream.Stream<Proposal, ProviderFailure>> = {
    fail: Stream.fail(passing),
    stall: Stream.never,
    crash: Stream.fromEffect(Effect.die("asked to crash")),
    nonsense: Stream.succeed({
      kind: "run.progress",
      payload: { stage: "reviewing", completed: -1, total: 0 },
    }),
  };
  return review.pipe(Stream.take(FAULT_POSITION), Stream.concat(faults[fault]));
};

/** Replays the written review of the demo change. */
export const layerMockProvider = (options: { readonly fault: MockFault; readonly pace: number }) =>
  Layer.sync(AnalysisProvider, () => {
    let attempts = 0;
    const analyze = (request: AnalyzeRequest) =>
      Stream.suspend(() => {
        attempts += 1;
        const review = Stream.unwrap(
          proposalsFor(request).pipe(Effect.map((proposals) => Stream.fromIterable(proposals))),
        ).pipe(Stream.tap(() => Effect.sleep(options.pace)));
        if (options.fault === "none") {
          return review;
        }
        if (options.fault === "flaky") {
          return attempts === 1 ? Stream.fail(passing) : review;
        }
        return withFault(review, options.fault);
      });
    return {
      identity: { name: "Docket mock (sidecar)", version: "1", promptVersion: "fixture-1" },
      sendsCodeElsewhere: false,
      analyze,
    };
  });
