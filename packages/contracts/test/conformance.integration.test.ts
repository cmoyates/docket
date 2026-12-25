import { assert, describe, it } from "@effect/vitest";
import { Effect, Exit } from "effect";

import providerEvents from "../../../fixtures/contract/provider-events.json";
import surfaceDocuments from "../../../fixtures/contract/surface-documents.json";
import { decodeProviderEvent, decodeSurfaceDocument } from "../src/index.ts";

interface Case {
  readonly name: string;
  readonly valid: boolean;
  /** Only Rust can see what is wrong with it; the schema accepts it. */
  readonly rustOnly?: boolean;
  readonly value: unknown;
}

const verdicts = (cases: readonly Case[]): readonly Case[] =>
  cases.map((entry) => ({ ...entry, valid: entry.valid || entry.rustOnly === true }));

// The same files are decoded by crates/surfaces/tests/contract.rs.
describe("the contract fixtures", () => {
  it.effect.each(verdicts(providerEvents))("provider event: $name", ({ valid, value }) =>
    Effect.gen(function* () {
      const result = yield* Effect.exit(decodeProviderEvent(value));
      assert.strictEqual(Exit.isSuccess(result), valid);
    }),
  );

  it.effect.each(verdicts(surfaceDocuments))("surface document: $name", ({ valid, value }) =>
    Effect.gen(function* () {
      const result = yield* Effect.exit(decodeSurfaceDocument(value));
      assert.strictEqual(Exit.isSuccess(result), valid);
    }),
  );
});
