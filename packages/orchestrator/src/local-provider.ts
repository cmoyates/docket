import { Effect, Layer, Schema, Stream } from "effect";

import { noCache } from "./answer-cache.ts";
import type { AnswerCache } from "./answer-cache.ts";
import { INSTRUCTIONS, ModelAnswer, rejected, reviewWith } from "./model-review.ts";
import { AnalysisProvider, ProviderFailure } from "./provider.ts";
import type { AnalyzeRequest } from "./provider.ts";

/** Small enough for the context window that model servers start with. */
const PART_CHARACTERS = 8000;

const THIS_COMPUTER = new Set(["127.0.0.1", "[::1]", "localhost"]);

export interface LocalModel {
  /** A server with the OpenAI chat interface: Ollama, LM Studio or llama.cpp. */
  readonly server: string;
  readonly model: string;
  /**
   * Whether the reviewer agreed that this model runs in the server's cloud. Docket asks before it
   * starts this process (`workspace/consent.blood`), and hears of it again in the greeting.
   */
  readonly mayRunInCloud?: boolean;
  /** Where answers are remembered. Without it, every question is asked. */
  readonly cache?: AnswerCache;
}

const Chat = Schema.Struct({
  choices: Schema.NonEmptyArray(
    Schema.Struct({ message: Schema.Struct({ content: Schema.String }) }),
  ),
});

/** Why a server doesn't answer. */
const Refusal = Schema.Struct({ error: Schema.Struct({ message: Schema.NonEmptyString }) });

/** What Ollama says about its models. Those that run elsewhere have a `remote_host`. */
const Models = Schema.Struct({
  models: Schema.Array(
    Schema.Struct({ name: Schema.String, remote_host: Schema.optionalKey(Schema.String) }),
  ),
});

const answerFormat = {
  type: "json_schema",
  json_schema: {
    name: "review",
    strict: true,
    schema: Schema.toJsonSchemaDocument(ModelAnswer).schema,
  },
};

const noAnswer = new ProviderFailure({
  category: "unavailable",
  message:
    "No model server answered on this computer. Start Ollama, LM Studio or llama.cpp, and try again.",
  retryable: true,
});

/** The address, if it is this computer's. Everything else is refused: code stays here. */
const localServer = (server: string): URL | undefined => {
  if (!URL.canParse(server)) {
    return undefined;
  }
  const url = new URL(server);
  return url.protocol === "http:" && THIS_COMPUTER.has(url.hostname) ? url : undefined;
};

const ask = (url: URL, init: RequestInit = {}) =>
  Effect.tryPromise({
    // A redirect could lead to another computer.
    try: (signal) => fetch(url, { ...init, redirect: "error", signal }),
    catch: () => noAnswer,
  });

const readJson = (response: Response) =>
  Effect.tryPromise({ try: (): Promise<unknown> => response.json(), catch: () => noAnswer });

/** Refuses a model that only looks local: Ollama passes its cloud models' input on. */
const refuseCloudModel = Effect.fn("LocalProvider.refuseCloudModel")(function* (
  server: URL,
  model: string,
) {
  const cloud = rejected(
    "That model runs in Ollama's cloud and not on this computer. Docket didn't send it anything. Start Docket with the model's own name, which ends in cloud, to be asked first.",
  );
  if (/[:-]cloud$/iu.test(model)) {
    return yield* cloud;
  }
  const response = yield* ask(new URL("/api/tags", server));
  if (!response.ok) {
    // Not Ollama. The other servers have no such list, and no cloud models.
    return undefined;
  }
  const list = yield* readJson(response);
  if (typeof list !== "object" || list === null || !("models" in list)) {
    // LM Studio answers paths that it doesn't know, with an error and no models.
    return undefined;
  }
  // From here on it is Ollama, and what isn't known to be local is refused.
  const { models } = yield* Schema.decodeUnknownEffect(Models)(list).pipe(
    Effect.mapError(() => rejected("Docket can't tell whether that model runs on this computer.")),
  );
  // Ollama doesn't tell capital letters from small ones.
  const wanted = model.toLowerCase();
  const names = new Set([wanted, `${wanted}:latest`]);
  const matching = models.filter(({ name }) => names.has(name.toLowerCase()));
  if (matching.length === 0) {
    return yield* rejected("Ollama has no model of that name on this computer.");
  }
  if (matching.some(({ remote_host }) => remote_host !== undefined)) {
    return yield* cloud;
  }
  return undefined;
});

const questionAbout = (model: string, change: string): string =>
  JSON.stringify({
    model,
    temperature: 0,
    stream: false,
    response_format: answerFormat,
    messages: [
      { role: "system", content: INSTRUCTIONS },
      { role: "user", content: change },
    ],
  });

/** What the model answers, or nothing if it isn't a chat answer. */
const answerTo = Effect.fn("LocalProvider.answerTo")(function* (server: URL, question: string) {
  const response = yield* ask(new URL("/v1/chat/completions", server), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: question,
  });
  if (!response.ok) {
    const reason = yield* readJson(response).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Refusal)),
      Effect.map(({ error }) => ` It said: ${error.message.slice(0, 300)}`),
      Effect.orElseSucceed(() => " Check that the model's name is right and that it is installed."),
    );
    return yield* rejected(
      `The model server on this computer refused the request (HTTP ${response.status}).${reason}`,
    );
  }
  return yield* readJson(response).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Chat)),
    Effect.map((chat) => chat.choices[0].message.content),
    Effect.catchTag("SchemaError", () => Effect.succeed("")),
  );
});

/**
 * Reviews a change with a model behind a server on this computer. It connects to nothing else, and
 * a model that the server only passes questions on to is refused unless that was agreed to.
 */
export const layerLocalProvider = ({
  cache = noCache,
  mayRunInCloud = false,
  model,
  server,
}: LocalModel) => {
  const analyze = (request: AnalyzeRequest) =>
    Stream.unwrap(
      Effect.gen(function* () {
        const url = localServer(server);
        if (url === undefined) {
          return yield* rejected(
            "Docket only uses a model server on this computer, such as http://127.0.0.1:11434.",
          );
        }
        // Asked once, and only if there is something to send: a review that is all remembered
        // needs no server.
        const mayAsk = yield* Effect.cached(
          mayRunInCloud ? Effect.void : refuseCloudModel(url, model),
        );
        return reviewWith(
          request,
          {
            partCharacters: PART_CHARACTERS,
            identify: (change) => `${url.origin} ${questionAbout(model, change)}`,
            ask: (change) =>
              mayAsk.pipe(Effect.andThen(answerTo(url, questionAbout(model, change)))),
          },
          cache,
        );
      }),
    );
  return Layer.succeed(AnalysisProvider, {
    identity: {
      name: mayRunInCloud ? "Cloud model" : "Local model",
      version: model.slice(0, 100),
      promptVersion: "local-1",
    },
    sendsCodeElsewhere: mayRunInCloud,
    analyze,
  });
};
