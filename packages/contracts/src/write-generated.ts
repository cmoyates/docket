import contract from "../schema/contract.schema.json";
import { generateSchemas } from "./generate.ts";

await Bun.write(new URL("./contract.generated.ts", import.meta.url), generateSchemas(contract));
