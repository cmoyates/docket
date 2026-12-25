import { AnthropicClient, AnthropicLanguageModel } from "@effect/ai-anthropic";
import { OpenAiClient, OpenAiLanguageModel } from "@effect/ai-openai";
import { Duration, Effect, Layer, Schema } from "effect";
import type { Redacted } from "effect";
import { LanguageModel } from "effect/ai";
import type { AiError } from "effect/ai";
import { FetchHttpClient } from "effect/http";

import { noCache } from "./answer-cache.ts";
import type { AnswerCache } from "./answer-cache.ts";
import { layerChatGptPlan } from "./chatgpt-plan.ts";
import { INSTRUCTIONS, ModelAnswer, rejected, reviewWith } from "./model-review.ts";
import { AnalysisProvider, ProviderFailure } from "./provider.ts";

/** About how much of a change is one question. */
const PART_CHARACTERS = 40_000;
/** Room for the model's thoughts and its answer. Without a limit, some may use far more. */
const MAX_ANSWER_TOKENS = 16_000;
const MAX_ATTEMPTS = 3;
const LONGEST_WAIT = Duration.seconds(30);
/** How long one part of a change may take, with every attempt. */
const PART_TIME = "3 minutes";

/** Who is asked, and who pays: `chatgpt` is OpenAI, paid with the reviewer's ChatGPT plan. */
export type Access = "anthropic" | "openai" | "chatgpt";

const COMPANY_NAMES = { anthropic: "Anthropic", openai: "OpenAI", chatgpt: "OpenAI" } as const;

interface CloudModel {
  readonly access: Access;
  readonly model: string;
  /** The key or token to ask with. It is only looked up if there is something to ask. */
  readonly secret: Effect.Effect<Redacted.Redacted, ProviderFailure>;
  /** Where answers are remembered. Without it, every question is asked. */
  readonly cache?: AnswerCache;
  /** Another address than the company's own, for tests. */
  readonly apiUrl?: string;
}

const languageModel = ({ access, apiUrl, model }: CloudModel, apiKey: Redacted.Redacted) => {
  const address = apiUrl === undefined ? {} : { apiUrl };
  if (access === "anthropic") {
    return AnthropicLanguageModel.layer({ model, config: { max_tokens: MAX_ANSWER_TOKENS } }).pipe(
      Layer.provide(AnthropicClient.layer({ apiKey, ...address })),
    );
  }
  const client = OpenAiClient.layer({ apiKey, ...address });
  // Unless told otherwise, OpenAI keeps what it was asked.
  return access === "openai"
    ? OpenAiLanguageModel.layer({
        model,
        config: { max_output_tokens: MAX_ANSWER_TOKENS, store: false },
      }).pipe(Layer.provide(client))
    : // A plan refuses a limit, and instructions in a message from the "system".
      OpenAiLanguageModel.layer({ model, config: { reasoningModel: true, store: false } }).pipe(
        Layer.provide(layerChatGptPlan),
        Layer.provide(client),
      );
};

const Refusal = Schema.fromJsonString(
  Schema.Struct({ error: Schema.Struct({ message: Schema.NonEmptyString }) }),
);

type Reason = AiError.AiError["reason"];

/** The model answered, but not with findings. Asking again would cost the same for little hope. */
const UNREADABLE: ReadonlySet<Reason["_tag"]> = new Set([
  "ContentPolicyError",
  "InvalidOutputError",
  "StructuredOutputError",
] as const);

/** What a failure means, after the company's name. Its own words can hold parts of the key. */
const MEANINGS: Partial<Record<Reason["_tag"], string>> = {
  AuthenticationError: "didn't accept the API key, or the key may not use this model.",
  QuotaExhaustedError: "says that the credit of your account is used up.",
  RateLimitError: "got too many requests from your account. Try again in a while.",
  NetworkError: "can't be reached. Check the network, and try again.",
};

/** The same for a ChatGPT plan, where they differ. */
const PLAN_MEANINGS: typeof MEANINGS = {
  AuthenticationError:
    "didn't accept your ChatGPT sign-in, or your plan can't be used here. Sign in again in Docket's settings, or with `just sign-in`.",
  QuotaExhaustedError:
    "says that your ChatGPT plan, or Docket's share of it, is used up. See https://chatgpt.com/settings/usage.",
};

/** The failure that the reviewer sees. */
const failureFrom = Effect.fn("CloudProvider.failureFrom")(function* (
  access: Access,
  { isRetryable, reason }: AiError.AiError,
) {
  const company = COMPANY_NAMES[access];
  const meaning =
    (access === "chatgpt" ? PLAN_MEANINGS[reason._tag] : undefined) ?? MEANINGS[reason._tag];
  if (reason._tag === "InvalidRequestError") {
    const words = yield* Schema.decodeUnknownEffect(Refusal)(reason.http?.body).pipe(
      Effect.map(({ error }) => `It said: ${error.message.slice(0, 300)}`),
      Effect.orElseSucceed(() => "Check the model's name."),
    );
    return yield* rejected(`${company} refused the request. ${words}`);
  }
  return yield* new ProviderFailure({
    category: isRetryable ? "unavailable" : "rejected",
    message: `${company} ${meaning ?? "couldn't answer. Try again in a while."}`,
    retryable: isRetryable,
  });
});

/** Tries again if that can help, after as long as the company asks for. */
const persistently = <Answer, Needs>(
  question: Effect.Effect<Answer, AiError.AiError, Needs>,
  attempt = 1,
): Effect.Effect<Answer, AiError.AiError, Needs> =>
  question.pipe(
    Effect.catchTag("AiError", (error) => {
      const wait = Duration.max(Duration.seconds(attempt), error.retryAfter ?? Duration.zero);
      return !error.isRetryable ||
        UNREADABLE.has(error.reason._tag) ||
        attempt === MAX_ATTEMPTS ||
        Duration.isGreaterThan(wait, LONGEST_WAIT)
        ? Effect.fail(error)
        : Effect.sleep(wait).pipe(Effect.andThen(persistently(question, attempt + 1)));
    }),
  );

/**
 * Reviews a change with a model of Anthropic or OpenAI. The code leaves this computer, so Docket
 * asks before it starts this process, and hears of it again in the greeting.
 */
export const layerCloudProvider = (options: CloudModel) => {
  const { access, cache = noCache, model, secret } = options;
  const name = COMPANY_NAMES[access];
  const ask = Effect.fn("CloudProvider.ask")(function* (change: string) {
    const key = yield* secret;
    return yield* persistently(
      LanguageModel.generateObject({
        objectName: "review",
        schema: ModelAnswer,
        prompt: [
          { role: "system", content: INSTRUCTIONS },
          { role: "user", content: [{ type: "text", text: change }] },
        ],
      }),
    ).pipe(
      Effect.map(({ value }) => JSON.stringify(value)),
      Effect.provide(languageModel(options, key).pipe(Layer.provide(FetchHttpClient.layer))),
      // A redirect could lead to somebody else.
      Effect.provideService(FetchHttpClient.RequestInit, { redirect: "error" }),
      Effect.catchTag("AiError", (error) =>
        // No answer: that part counts as not reviewed.
        UNREADABLE.has(error.reason._tag) ? Effect.succeed("") : failureFrom(access, error),
      ),
      Effect.timeoutOrElse({
        duration: PART_TIME,
        orElse: () =>
          Effect.fail(
            new ProviderFailure({
              category: "timeout",
              message: `${name} took too long to answer.`,
              retryable: true,
            }),
          ),
      }),
    );
  });
  return Layer.succeed(AnalysisProvider, {
    identity: { name, version: model.slice(0, 100), promptVersion: "cloud-1" },
    sendsCodeElsewhere: true,
    analyze: (request) =>
      reviewWith(
        request,
        {
          partCharacters: PART_CHARACTERS,
          identify: (change) => JSON.stringify([access, model, INSTRUCTIONS, change]),
          ask,
        },
        cache,
      ),
  });
};
