import { createServer } from "node:http";
import type { IncomingHttpHeaders, IncomingMessage, ServerResponse } from "node:http";

import { decodeProviderEvent } from "@docket/contracts";
import { assert, describe, it } from "@effect/vitest";
import { Effect, Redacted, Stream } from "effect";

import { noCache, openAnswerCache } from "../src/answer-cache.ts";
import { layerCloudProvider } from "../src/cloud-provider.ts";
import type { Company } from "../src/cloud-provider.ts";
import { runAnalysis } from "../src/run-analysis.ts";
import { demoRequest, file } from "./support.ts";

const KEY = "stand-in-that-must-not-leak";

const review = JSON.stringify({
  findings: [
    {
      title: "The owner check is gone",
      category: "security",
      severity: "high",
      confidence: 90,
      claim: "Anyone can change a project.",
      howToCheck: "Call it as someone else.",
      side: "new",
      startLine: 22,
      endLine: 23,
    },
  ],
});

const anthropicAnswer = (text: string) => ({
  id: "msg_1",
  type: "message",
  role: "assistant",
  model: "test-model",
  content: [{ type: "text", text, citations: null }],
  stop_reason: "end_turn",
  stop_sequence: null,
  stop_details: null,
  container: null,
  context_management: null,
  usage: {
    input_tokens: 1,
    output_tokens: 1,
    cache_creation: null,
    cache_creation_input_tokens: null,
    cache_read_input_tokens: null,
    inference_geo: null,
    iterations: null,
    output_tokens_details: null,
    server_tool_use: null,
    service_tier: null,
    speed: null,
  },
});

const openAiAnswer = (text: string) => ({
  id: "resp_1",
  object: "response",
  created_at: 1,
  model: "test-model",
  status: "completed",
  output: [
    {
      id: "item_1",
      type: "message",
      role: "assistant",
      status: "completed",
      content: [{ type: "output_text", text, annotations: [], logprobs: [] }],
    },
  ],
  usage: {
    input_tokens: 1,
    input_tokens_details: { cached_tokens: 0 },
    output_tokens: 1,
    output_tokens_details: { reasoning_tokens: 0 },
    total_tokens: 2,
  },
});

interface Reply {
  readonly status?: number;
  readonly headers?: Record<string, string>;
  readonly body: unknown;
}
interface Asked {
  readonly path: string;
  readonly headers: IncomingHttpHeaders;
  readonly body: string;
}

const readBody = async (incoming: IncomingMessage): Promise<string> => {
  let body = "";
  for await (const chunk of incoming) {
    body += String(chunk);
  }
  return body;
};

/** Stands in for a company: gives `replies` in turn, and the last one from then on. */
const standIn = (...replies: readonly Reply[]) =>
  Effect.acquireRelease(
    Effect.promise(async () => {
      const asked: Asked[] = [];
      const respond = async (incoming: IncomingMessage, response: ServerResponse) => {
        const reply = replies[Math.min(asked.length, replies.length - 1)];
        const body = await readBody(incoming);
        asked.push({ path: incoming.url ?? "", headers: incoming.headers, body });
        const headers = { "content-type": "application/json", ...reply?.headers };
        response.writeHead(reply?.status ?? 200, headers).end(JSON.stringify(reply?.body));
      };
      const server = createServer((incoming, response) => {
        void respond(incoming, response);
      });
      await new Promise<void>((resolve) => {
        server.listen(0, "127.0.0.1", resolve);
      });
      const listening = server.address();
      if (listening === null || typeof listening === "string") {
        throw new Error("the server has no port");
      }
      return { asked, server, apiUrl: `http://127.0.0.1:${listening.port}` };
    }),
    ({ server }) =>
      Effect.sync(() => {
        server.closeAllConnections();
        server.close();
      }),
  );

/** Everything one run sends, decoded as strictly as Docket decodes it. */
const run = (company: Company, apiUrl: string, cache = noCache) =>
  runAnalysis({ ...demoRequest, files: [file("src/a.ts", 4)] }).pipe(
    Stream.mapEffect((event) => decodeProviderEvent(event)),
    Stream.runCollect,
    Effect.map((events) => Array.from(events)),
    Effect.provide(
      layerCloudProvider({
        apiKey: Redacted.make(KEY),
        apiUrl,
        cache,
        company,
        model: "test-model",
      }),
    ),
  );

const failureOf = (events: Effect.Success<ReturnType<typeof run>>) => {
  const last = events.at(-1);
  return last?.kind === "run.failed" ? last.payload : undefined;
};

const refusal = (type: string, message: string) => ({
  type: "error",
  error: { type, message, code: type, param: null },
  request_id: "req_1",
});

const companies = [
  { company: "anthropic", answer: anthropicAnswer },
  { company: "openai", answer: openAiAnswer },
] as const;

describe("a cloud model", () => {
  it.live("asks Claude with the key in its header, for an answer of the right form", () =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* standIn({ body: anthropicAnswer(review) });
      const events = yield* run("anthropic", apiUrl);
      assert.strictEqual(events.at(-1)?.kind, "run.completed");
      const kinds = events.map(({ kind }) => kind);
      assert.include(kinds, "finding.proposed");
      assert.match(asked[0]?.path ?? "", /^\/v1\/messages/u);
      assert.strictEqual(asked[0]?.headers["x-api-key"], KEY);
      const body: unknown = JSON.parse(asked[0]?.body ?? "");
      assert.nestedPropertyVal(body, "model", "test-model");
      assert.nestedPropertyVal(body, "max_tokens", 16_000);
      assert.nestedPropertyVal(body, "output_config.format.type", "json_schema");
      assert.notInclude(asked[0]?.body, KEY);
    }),
  );

  it.live("asks OpenAI not to keep the code", () =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* standIn({ body: openAiAnswer(review) });
      const events = yield* run("openai", apiUrl);
      assert.strictEqual(events.at(-1)?.kind, "run.completed");
      const kinds = events.map(({ kind }) => kind);
      assert.include(kinds, "finding.proposed");
      assert.strictEqual(asked[0]?.path, "/responses");
      assert.strictEqual(asked[0]?.headers.authorization, `Bearer ${KEY}`);
      const body: unknown = JSON.parse(asked[0]?.body ?? "");
      assert.nestedPropertyVal(body, "store", false);
      assert.nestedPropertyVal(body, "max_output_tokens", 16_000);
      assert.nestedPropertyVal(body, "text.format.type", "json_schema");
      assert.notInclude(asked[0]?.body, KEY);
    }),
  );

  it.live.each(companies)("says that $company refused the key, without the key", ({ company }) =>
    Effect.gen(function* () {
      const body = refusal("authentication_error", `Incorrect API key provided: ${KEY}`);
      const { apiUrl, asked } = yield* standIn({ status: 401, body });
      const events = yield* run(company, apiUrl);
      assert.include(failureOf(events)?.message, "API key");
      assert.strictEqual(failureOf(events)?.retryable, false);
      assert.notInclude(JSON.stringify(events), KEY);
      assert.lengthOf(asked, 1);
    }),
  );

  it.live.each(companies)("passes on why $company refuses the request", ({ company }) =>
    Effect.gen(function* () {
      const body = refusal("invalid_request_error", "no such model: test-model");
      for (const status of [400, 404]) {
        const { apiUrl, asked } = yield* standIn({ status, body });
        assert.include(failureOf(yield* run(company, apiUrl))?.message, "no such model");
        assert.lengthOf(asked, 1);
      }
    }),
  );

  it.live.each(companies)(
    "asks $company again when it is busy, but not for long",
    ({ answer, company }) =>
      Effect.gen(function* () {
        const busy = { status: 429, body: refusal("rate_limit_error", "slow down") };
        const soon = { ...busy, headers: { "retry-after": "1" } };
        const { apiUrl, asked } = yield* standIn(soon, { body: answer(review) });
        const events = yield* run(company, apiUrl);
        assert.strictEqual(events.at(-1)?.kind, "run.completed");
        assert.lengthOf(asked, 2);
        const later = yield* standIn({ ...busy, headers: { "retry-after": "3600" } });
        const failure = failureOf(yield* run(company, later.apiUrl));
        assert.include(failure?.message, "too many requests");
        assert.lengthOf(later.asked, 1);
      }),
  );

  it.live.each(companies)("says so when $company's answer is unreadable", ({ answer, company }) =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* standIn({ body: answer("It looks great!") });
      const cache = yield* openAnswerCache(":memory:");
      const failure = failureOf(yield* run(company, apiUrl, cache));
      assert.include(failure?.message, "weren't reviewed");
      yield* run(company, apiUrl, cache);
      assert.lengthOf(asked, 2, "an unreadable answer isn't remembered");
    }),
  );

  it.live.each(companies)("doesn't follow $company to another server", ({ answer, company }) =>
    Effect.gen(function* () {
      const other = yield* standIn({ body: answer(review) });
      const headers = { location: other.apiUrl };
      const { apiUrl, asked } = yield* standIn({ status: 307, headers, body: {} });
      assert.isDefined(failureOf(yield* run(company, apiUrl)));
      assert.isNotEmpty(asked);
      assert.isEmpty(other.asked);
    }),
  );

  it.live.each(companies)(
    "remembers what $company answered, without a network",
    ({ answer, company }) =>
      Effect.gen(function* () {
        const cache = yield* openAnswerCache(":memory:");
        const { apiUrl, asked, server } = yield* standIn({ body: answer(review) });
        const first = yield* run(company, apiUrl, cache);
        server.closeAllConnections();
        server.close();
        const again = yield* run(company, apiUrl, cache);
        assert.lengthOf(asked, 1);
        assert.deepStrictEqual(
          again.filter(({ kind }) => kind !== "run.progress").map(({ payload }) => payload),
          first.filter(({ kind }) => kind !== "run.progress").map(({ payload }) => payload),
        );
      }),
  );
});
