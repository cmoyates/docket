import { describe, expect, it } from "@effect/vitest";
import * as fc from "fast-check";

import { DEFAULT_PROPERTY_RUNS, propertyRuns } from "./property-runs.ts";

const numRuns = propertyRuns(process.env);

describe("propertyRuns properties", () => {
  it("always returns a positive safe integer", async () => {
    await fc.assert(
      fc.property(fc.option(fc.string(), { nil: undefined }), (value) => {
        const runs = propertyRuns({ DOCKET_PROPERTY_RUNS: value });
        expect(Number.isSafeInteger(runs) && runs > 0).toBe(true);
      }),
      { numRuns },
    );
  });

  it("round-trips any positive safe integer", async () => {
    await fc.assert(
      fc.property(fc.integer({ min: 1, max: Number.MAX_SAFE_INTEGER }), (requested) => {
        expect(propertyRuns({ DOCKET_PROPERTY_RUNS: String(requested) })).toBe(requested);
      }),
      { numRuns },
    );
  });

  it("falls back for non-positive integers", async () => {
    await fc.assert(
      fc.property(fc.integer({ max: 0 }), (requested) => {
        expect(propertyRuns({ DOCKET_PROPERTY_RUNS: String(requested) })).toBe(
          DEFAULT_PROPERTY_RUNS,
        );
      }),
      { numRuns },
    );
  });
});
