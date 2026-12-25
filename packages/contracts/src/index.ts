export {
  decodeGreeting,
  decodeHostMessage,
  decodeProviderEvent,
  decodeSurfaceDocument,
} from "./decode.ts";
export * from "./contract.generated.ts";

/** The protocol version this package writes. */
export const PROTOCOL_VERSION = "1.1";

/** The largest encoded message, in bytes, that Docket reads. */
export const MAX_MESSAGE_BYTES = 256 * 1024;
