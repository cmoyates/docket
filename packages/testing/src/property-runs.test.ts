import { describe, expect, it } from "@effect/vitest";
import { Effect } from "effect";

import { DEFAULT_PROPERTY_RUNS, propertyRuns } from "./property-runs.ts";

describe("propertyRuns", () => {
  it("defaults when the variable is unset", () => {
    expect(propertyRuns({})).toBe(DEFAULT_PROPERTY_RUNS);
  });

  it("uses a valid override", () => {
    expect(propertyRuns({ DOCKET_PROPERTY_RUNS: "500" })).toBe(500);
  });

  it.effect("runs inside the Effect test runtime", () =>
    Effect.gen(function* () {
      const runs = yield* Effect.sync(() => propertyRuns({ DOCKET_PROPERTY_RUNS: "7" }));
      expect(runs).toBe(7);
    }),
  );
});
