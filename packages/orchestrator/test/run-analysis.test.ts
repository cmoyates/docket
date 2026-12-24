import { decodeProviderEvent } from "@docket/contracts";
import type { ProviderEvent } from "@docket/contracts";
import { assert, describe, it } from "@effect/vitest";
import { Effect, Fiber, Stream } from "effect";
import { TestClock } from "effect/testing";

import { layerMockProvider } from "../src/mock-provider.ts";
import type { MockFault } from "../src/mock-provider.ts";
import { runAnalysis } from "../src/run-analysis.ts";
import { demoRequest } from "./support.ts";

/** Everything one run sends, decoded as strictly as Docket decodes it. */
const run = (fault: MockFault, request = demoRequest) =>
  Effect.gen(function* () {
    const running = yield* runAnalysis(request).pipe(
      Stream.mapEffect((event) => decodeProviderEvent(event)),
      Stream.runCollect,
      Effect.provide(layerMockProvider({ fault, pace: 40 })),
      Effect.forkChild,
    );
    yield* TestClock.adjust("2 minutes");
    return Array.from(yield* Fiber.join(running));
  });

const kinds = (events: readonly ProviderEvent[]): readonly string[] =>
  events.map((event) => event.kind);

const failure = (events: readonly ProviderEvent[]) => {
  const last = events.at(-1);
  return last?.kind === "run.failed" ? last.payload : undefined;
};

describe("runAnalysis", () => {
  it.effect("starts once, numbers every event, and ends once", () =>
    Effect.gen(function* () {
      const events = yield* run("none");
      assert.deepStrictEqual(
        events.map((event) => event.sequence),
        events.map((_, index) => index),
      );
      assert.strictEqual(kinds(events)[0], "run.started");
      assert.strictEqual(kinds(events).at(-1), "run.completed");
      assert.strictEqual(kinds(events).filter((kind) => kind === "finding.proposed").length, 4);
      assert.strictEqual(new Set(events.map((event) => event.eventId)).size, events.length);
    }),
  );

  it.effect("tries again when a failure passes before anything was sent", () =>
    Effect.gen(function* () {
      const events = yield* run("flaky");
      assert.strictEqual(kinds(events).at(-1), "run.completed");
      assert.strictEqual(kinds(events).filter((kind) => kind === "run.started").length, 1);
    }),
  );

  it.effect("doesn't try again once results were sent", () =>
    Effect.gen(function* () {
      const events = yield* run("fail");
      assert.deepStrictEqual(failure(events), {
        category: "unavailable",
        message: "The demo provider was asked to fail.",
        retryable: true,
      });
      assert.strictEqual(
        kinds(events).filter((kind) => kind === "evidence.proposed").length,
        new Set(
          events.flatMap((event) =>
            event.kind === "evidence.proposed" ? [event.payload.evidenceRef] : [],
          ),
        ).size,
      );
    }),
  );

  it.effect("reports a provider that goes silent", () =>
    Effect.gen(function* () {
      assert.strictEqual(failure(yield* run("stall"))?.category, "timeout");
    }),
  );

  it.effect("ends the run when an answer doesn't fit the protocol", () =>
    Effect.gen(function* () {
      const events = yield* run("nonsense");
      assert.strictEqual(failure(events)?.category, "protocol");
      assert.isFalse(kinds(events).includes("finding.proposed"));
    }),
  );

  it.effect("declines a change it knows nothing about", () =>
    Effect.gen(function* () {
      const snapshot = { ...demoRequest.snapshot, headSha: "0".repeat(40) };
      const events = yield* run("none", { ...demoRequest, snapshot });
      assert.deepStrictEqual(kinds(events), ["run.started", "run.failed"]);
      assert.strictEqual(failure(events)?.category, "rejected");
    }),
  );
});
