/**
 * Writes the demo change and its written review into Blood source files, so that the app needs no
 * files beside it. Run it after changing `fixtures/repositories` or `fixtures/analysis`; a Blood
 * test fails if it was forgotten.
 */
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const root = join(import.meta.dirname, "..");
const repositoryFolder = join(root, "fixtures/repositories/auth-regression");

const rawString = (text: string): string => {
  if (text.includes('"#')) throw new Error("The text would end the raw string");
  return `r#"${text}"#`;
};

const sourceFiles = readdirSync(repositoryFolder, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile() && entry.name.endsWith(".fixture"))
  .map((entry) => join(entry.parentPath, entry.name))
  .toSorted();

const entries = sourceFiles.map((file) => {
  const name = relative(repositoryFolder, file);
  return `    if path == ${JSON.stringify(name)} { return .Some(${rawString(readFileSync(file, "utf8"))}) }`;
});

writeFileSync(
  join(root, "blood/fixtures/embedded.blood"),
  `/// Written by \`scripts/embed-fixtures.ts\`. Don't edit it.
namespace fixtures.auth_regression

/// The text of a file under \`fixtures/repositories/auth-regression\`.
fn embedded(path: str) -> Option<str> {
${entries.join("\n")}
    .None
}
`,
);

const script = readFileSync(join(root, "fixtures/analysis/auth-regression.json"), "utf8");
writeFileSync(
  join(root, "blood/analysis/demo_script.blood"),
  `/// Written by \`scripts/embed-fixtures.ts\`. Don't edit it.
namespace analysis

/// The written review in \`fixtures/analysis/auth-regression.json\`.
const DEMO_SCRIPT: str = ${rawString(script)}
`,
);
