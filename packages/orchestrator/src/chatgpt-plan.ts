import { OpenAiClient } from "@effect/ai-openai";
import type { OpenAiSchema } from "@effect/ai-openai";
import { Effect, Layer, Stream } from "effect";
import { AiError } from "effect/ai";

const METHOD = "createResponse";
const LIMIT_REACHED = "subscription_sharing_usage_limit_exceeded";

const failed = (reason: AiError.AiErrorReason) =>
  AiError.make({ module: "ChatGptPlan", method: METHOD, reason });

/** Waiting a moment doesn't help against a used up plan, unlike against too many requests. */
const limitReached = failed(new AiError.QuotaExhaustedError({}));

/** What a failure in the middle of an answer means. */
const failureOf = (code: string | null | undefined) =>
  code === LIMIT_REACHED
    ? limitReached
    : failed(new AiError.InternalProviderError({ description: "the answer failed" }));

const codeOf = ({ reason }: AiError.AiError): unknown => {
  const openai = "metadata" in reason ? reason.metadata["openai"] : undefined;
  return typeof openai === "object" && openai !== null && "errorCode" in openai
    ? openai.errorCode
    : undefined;
};

type Event = OpenAiSchema.ResponseStreamEvent;

/** Whether `event` is one of `types`. OpenAI may add others at any time. */
const isOneOf = <Type extends string>(
  event: Event,
  ...types: readonly Type[]
): event is Extract<Event, { readonly type: Type }> => types.some((type) => type === event.type);

/** Reads a stream to its end, for the answer that it adds up to. */
const collect = Effect.fnUntraced(function* (stream: Stream.Stream<Event, AiError.AiError>) {
  const items: OpenAiSchema.Response["output"][number][] = [];
  let answer: OpenAiSchema.Response | undefined;
  yield* Stream.runForEach(stream, (event) => {
    if (isOneOf(event, "response.failed")) {
      return Effect.fail(failureOf(event.response.error?.code));
    }
    if (isOneOf(event, "error")) {
      return Effect.fail(failureOf(event.code));
    }
    if (isOneOf(event, "response.output_item.done")) {
      items.push(event.item);
    } else if (isOneOf(event, "response.completed", "response.incomplete")) {
      answer = event.response;
    }
    return Effect.void;
  });
  if (answer === undefined) {
    return yield* failureOf(undefined);
  }
  // The last event doesn't have to repeat what the earlier ones said.
  return answer.output.length > 0 ? answer : { ...answer, output: items };
});

/**
 * OpenAI's client for a ChatGPT plan, which only takes requests for a stream. Whoever asks for a
 * whole answer gets one all the same.
 */
export const layerChatGptPlan = Layer.effect(
  OpenAiClient.OpenAiClient,
  Effect.map(OpenAiClient.OpenAiClient, (client) =>
    OpenAiClient.OpenAiClient.of({
      ...client,
      createResponse: ({ stream: _, ...question }) =>
        Effect.gen(function* () {
          const [response, stream] = yield* client.createResponseStream(question);
          return [yield* collect(stream), response] as const;
        }).pipe(
          Effect.mapError((error) => (codeOf(error) === LIMIT_REACHED ? limitReached : error)),
        ),
    }),
  ),
);
