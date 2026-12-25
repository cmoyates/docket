import { Codegen, JsonSchema, SchemaRepresentation } from "effect";

const HEADER = `// Generated from schema/contract.schema.json by \`just update-contract\`. Don't edit.
/* oxlint-disable no-control-regex -- the patterns refuse control characters on purpose */`;

/** Prints the Effect Schemas for the contract's JSON Schema. */
export const generateSchemas = (contract: JsonSchema.JsonSchema): string => {
  const document = JsonSchema.fromSchemaDraft2020_12(contract);
  const schema = SchemaRepresentation.fromJsonSchemaDocument(document, {
    // The document comes from our own Rust types, so its patterns are trusted.
    patterns: "apply",
  });
  const { representation, references } = SchemaRepresentation.toRepresentation(schema.ast);
  const module = new Codegen.Module();
  module.addSchemas({ Contract: representation }, { references });
  return `${HEADER}\n${module.print()}`;
};
