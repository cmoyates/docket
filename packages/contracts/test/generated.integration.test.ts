import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { assert, it } from "@effect/vitest";

import contract from "../schema/contract.schema.json";
import { generateSchemas } from "../src/generate.ts";

const root = fileURLToPath(new URL("../../..", import.meta.url));

it("the generated schemas are current (otherwise run `just update-contract`)", () => {
  const formatted = execFileSync(
    `${root}/node_modules/.bin/oxfmt`,
    ["--stdin-filepath", "packages/contracts/src/contract.generated.ts"],
    { cwd: root, encoding: "utf8", input: generateSchemas(contract) },
  );
  const committed = readFileSync(`${root}/packages/contracts/src/contract.generated.ts`, "utf8");
  assert.strictEqual(formatted, committed);
});
