import { describe, expect, it } from "@effect/vitest";

describe("@docket/testing package exports", () => {
  it("resolves the public entry point through the workspace", async () => {
    const entry = await import("@docket/testing");
    expect(entry.propertyRuns({})).toBe(entry.DEFAULT_PROPERTY_RUNS);
  });
});
