import { Schema } from "effect";

import { Greeting, HostMessage, ProviderEvent, SurfaceDocument } from "./contract.generated.ts";

// As strict as the Rust side: a field nobody knows is an error, not something to drop.
const strict = { onExcessProperty: "error" } as const;

export const decodeGreeting = Schema.decodeUnknownEffect(Greeting, strict);
/** Decodes one line of what Docket sends. */
export const decodeHostMessage = Schema.decodeEffect(Schema.fromJsonString(HostMessage), strict);
export const decodeProviderEvent = Schema.decodeUnknownEffect(ProviderEvent, strict);
export const decodeSurfaceDocument = Schema.decodeUnknownEffect(SurfaceDocument, strict);
