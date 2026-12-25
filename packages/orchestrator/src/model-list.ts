import { Effect, Redacted, Schema } from "effect";

import type { Access } from "./cloud-provider.ts";
import { rejected } from "./model-review.ts";
import { ProviderFailure } from "./provider.ts";

/** Where each company says which models there are. */
export const CATALOGS: Record<Access, string> = {
  anthropic: "https://api.anthropic.com/v1/models?limit=100",
  openai: "https://api.openai.com/v1/models",
  chatgpt: "https://api.openai.com/v1/models",
};

const Catalog = Schema.Union([
  // For a ChatGPT plan.
  Schema.Struct({
    models: Schema.Array(Schema.Struct({ slug: Schema.String, visibility: Schema.String })),
  }),
  // For an API key.
  Schema.Struct({ data: Schema.Array(Schema.Struct({ id: Schema.String })) }),
]);

const NAME = /^[\w.:-]{1,100}$/u;
/** OpenAI's list for a key has models for sound, pictures and search among the others. */
const WRITES_TEXT = /^(?:claude-|gpt-|o\d)/u;
const DOES_SOMETHING_ELSE =
  /audio|embedding|image|instruct|moderation|realtime|search|transcribe|tts/u;

const headersFor = (access: Access, secret: string): Record<string, string> =>
  access === "anthropic"
    ? { "x-api-key": secret, "anthropic-version": "2023-06-01" }
    : { authorization: `Bearer ${secret}` };

const unreachable = new ProviderFailure({
  category: "unavailable",
  message: "The list of models can't be reached. Check the network, and try again.",
  retryable: true,
});

const ask = (address: string, headers: Record<string, string>) =>
  Effect.tryPromise({
    try: async (signal) => {
      // A redirect could take the secret to somebody else.
      const response = await fetch(address, { headers, redirect: "error", signal });
      const body: unknown = await response.json().catch(() => null);
      return { body, status: response.status };
    },
    catch: () => unreachable,
  }).pipe(Effect.timeoutOrElse({ duration: "30 seconds", orElse: () => Effect.fail(unreachable) }));

const namesIn = (catalog: typeof Catalog.Type): readonly string[] =>
  "models" in catalog
    ? catalog.models.filter(({ visibility }) => visibility === "list").map(({ slug }) => slug)
    : catalog.data
        .map(({ id }) => id)
        .filter((id) => WRITES_TEXT.test(id) && !DOES_SOMETHING_ELSE.test(id));

/** The models that `secret` may use, in the company's order. */
export const listModels = Effect.fn("ModelList.listModels")(function* (
  access: Access,
  secret: Redacted.Redacted,
  address: string,
) {
  const { body, status } = yield* ask(address, headersFor(access, Redacted.value(secret)));
  if (status === 401 || status === 403) {
    return yield* rejected(
      access === "chatgpt"
        ? "OpenAI didn't accept your sign-in, or your plan can't be used here."
        : "The key was not accepted.",
    );
  }
  const catalog = yield* Schema.decodeUnknownEffect(Catalog)(body).pipe(
    Effect.mapError(() => rejected("The list of models can't be read.")),
  );
  return namesIn(catalog).filter((name) => NAME.test(name));
});
