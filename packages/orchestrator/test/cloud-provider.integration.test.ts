import { createServer } from "node:http";
import type { IncomingHttpHeaders, IncomingMessage, ServerResponse } from "node:http";

import { decodeProviderEvent } from "@docket/contracts";
import { assert, describe, it } from "@effect/vitest";
import { Effect, Redacted, Stream } from "effect";

import { noCache, openAnswerCache } from "../src/answer-cache.ts";
import { partsOf } from "../src/change-parts.ts";
import { layerCloudProvider } from "../src/cloud-provider.ts";
import type { Access } from "../src/cloud-provider.ts";
import type { AnalyzeRequest } from "../src/provider.ts";
import { runAnalysis } from "../src/run-analysis.ts";
import { demoRequest, file } from "./support.ts";

const request: AnalyzeRequest = { ...demoRequest, files: [file("src/a.ts", 4)] };
const KEY = "stand-in-that-must-not-leak";

const finding = {
  title: "The owner check is gone",
  category: "security",
  severity: "high",
  confidence: 90,
  claim: "Anyone can change a project.",
  howToCheck: "Call it as someone else.",
  side: "new",
  startLine: 22,
  endLine: 23,
};
const reviewWith = (findings: readonly unknown[]) => JSON.stringify({ findings });
const review = reviewWith([finding]);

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
const run = (access: Access, apiUrl: string, cache = noCache, what = request) =>
  runAnalysis(what).pipe(
    Stream.mapEffect((event) => decodeProviderEvent(event)),
    Stream.runCollect,
    Effect.map((events) => Array.from(events)),
    Effect.provide(
      layerCloudProvider({
        access,
        apiUrl,
        cache,
        model: "test-model",
        secret: Effect.succeed(Redacted.make(KEY)),
      }),
    ),
  );

const failureOf = (events: Effect.Success<ReturnType<typeof run>>) => {
  const last = events.at(-1);
  return last?.kind === "run.failed" ? last.payload : undefined;
};

/** What a finished run says that it left out. */
const gapsOf = (events: Effect.Success<ReturnType<typeof run>>) => {
  const last = events.at(-1);
  return last?.kind === "run.completed" ? (last.payload.gaps ?? undefined) : undefined;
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
  it.live("may cite lines that it was shown in two pieces", () =>
    Effect.gen(function* () {
      // Lines 21 to 170, shown up to 120 and from 121.
      const across = { ...finding, startLine: 119, endLine: 122 };
      const outside = { ...finding, title: "Elsewhere", startLine: 169, endLine: 171 };
      const { apiUrl } = yield* standIn({ body: anthropicAnswer(reviewWith([across, outside])) });
      const long = { ...demoRequest, files: [file("src/a.ts", 150)] };
      const events = yield* run("anthropic", apiUrl, noCache, long);
      const cited = events.flatMap((event) =>
        event.kind === "evidence.proposed" ? [event.payload.lines] : [],
      );
      assert.deepStrictEqual(cited, [{ startLine: 119, endLine: 122 }]);
    }),
  );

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

  it.live("cites the lines it was shown, and no others", () =>
    Effect.gen(function* () {
      const elsewhere = { ...finding, confidence: 250, startLine: 500, endLine: 501 };
      const { apiUrl, asked } = yield* standIn({
        body: anthropicAnswer(reviewWith([finding, elsewhere])),
      });
      const events = yield* run("anthropic", apiUrl);
      const evidence = events.filter((event) => event.kind === "evidence.proposed");
      assert.deepStrictEqual(
        evidence.map(({ payload }) => payload),
        [
          {
            evidenceRef: "evidence-0-0",
            path: "src/a.ts",
            side: "new",
            lines: { startLine: 22, endLine: 23 },
          },
        ],
      );
      const found = events.filter((event) => event.kind === "finding.proposed");
      assert.deepStrictEqual(
        found.map(({ payload }) => payload.evidenceRefs),
        [["evidence-0-0"], []],
      );
      assert.strictEqual(found[1]?.payload.confidence, 100);
      assert.include(asked[0]?.body, "22| new 1");
      assert.include(asked[0]?.body, "12| old 1");
    }),
  );

  it.live("asks only about what is new, also for another review", () =>
    Effect.gen(function* () {
      const cache = yield* openAnswerCache(":memory:");
      const { apiUrl, asked } = yield* standIn({ body: anthropicAnswer(review) });
      yield* run("anthropic", apiUrl, cache);
      const files = [...request.files, file("src/b.ts", 2)];
      yield* run("anthropic", apiUrl, cache, { ...request, reviewId: "review_2", files });
      assert.lengthOf(asked, 2);
      assert.include(asked[1]?.body, "src/b.ts");
      const broken = yield* openAnswerCache("/no/such/folder/answers.sqlite");
      yield* run("anthropic", apiUrl, broken);
      assert.lengthOf(asked, 3, "without a cache it asks");
    }),
  );

  it.live("takes in odd characters, and also does from the cache", () =>
    Effect.gen(function* () {
      const cache = yield* openAnswerCache(":memory:");
      const odd = {
        ...finding,
        title: `${"x".repeat(99)}\u{1F600}\u{1F600}`,
        claim: "One.\r\nTwo.\u001B[31m \uD83D",
        howToCheck: "\r\n",
      };
      const { apiUrl, asked } = yield* standIn({ body: anthropicAnswer(reviewWith([odd])) });
      for (const attempt of [1, 2]) {
        const events = yield* run("anthropic", apiUrl, cache);
        assert.strictEqual(events.at(-1)?.kind, "run.completed", `attempt ${attempt}`);
        const found = events.find((event) => event.kind === "finding.proposed");
        assert.strictEqual(found?.payload.title, `${"x".repeat(99)}\u{1F600}`);
        assert.strictEqual(found?.payload.claim, "One.\nTwo.\uFFFD[31m \uFFFD");
        assert.isNull(found?.payload.suggestedVerification);
      }
      assert.lengthOf(asked, 1);
    }),
  );

  it.live("passes on a refusal with odd characters", () =>
    Effect.gen(function* () {
      const body = refusal("invalid_request_error", "no\r\nsuch\u0007 model");
      const { apiUrl } = yield* standIn({ status: 400, body });
      assert.include(failureOf(yield* run("anthropic", apiUrl))?.message, "no\nsuch\uFFFD model");
    }),
  );

  it.live("names the files that were too large to send", () =>
    Effect.gen(function* () {
      const { apiUrl } = yield* standIn({ body: anthropicAnswer(review) });
      const large = {
        ...file("src/\u0007large.ts", 1),
        hunks: [],
        withheld: "over-limit" as const,
      };
      const kept = { ...file(".env", 1), hunks: [], withheld: "credentials" as const };
      const files = [...request.files, large, kept];
      const events = yield* run("anthropic", apiUrl, noCache, { ...request, files });
      assert.include(gapsOf(events), "src/\uFFFDlarge.ts");
      assert.notInclude(gapsOf(events), ".env");
      assert.include(
        events.map(({ kind }) => kind),
        "finding.proposed",
      );
    }),
  );

  it.live("finishes with a gap when only some answers are unreadable", () =>
    Effect.gen(function* () {
      const { apiUrl } = yield* standIn(
        { body: anthropicAnswer("It looks great!") },
        { body: anthropicAnswer(review) },
      );
      const files = [...request.files, file("src/b.ts", 4)];
      const events = yield* run("anthropic", apiUrl, noCache, { ...request, files });
      assert.include(gapsOf(events), "1 of 2 parts");
    }),
  );

  it.live("says which lines were too long to show whole", () =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* standIn({ body: anthropicAnswer(reviewWith([])) });
      const long = file("src/a.ts", 1);
      const newLines = [`${"x".repeat(5000)}evil()`];
      const hunks = long.hunks.map((hunk) => ({ ...hunk, newLines }));
      const files = [{ ...long, hunks }];
      const events = yield* run("anthropic", apiUrl, noCache, { ...request, files });
      assert.include(gapsOf(events), "src/a.ts:21");
      assert.include(asked[0]?.body, "[the rest of this line is not shown]");
    }),
  );

  it.live("never asks much at once, however long the lines are", () =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* standIn({ body: anthropicAnswer(reviewWith([])) });
      const wide = file("src/a.ts", 1);
      const newLines = Array.from({ length: 60 }, (_, index) => `line${index};${"x".repeat(1900)}`);
      const hunks = wide.hunks.map((hunk) => ({
        ...hunk,
        range: { ...hunk.range, newCount: newLines.length },
        newLines,
      }));
      const files = [{ ...wide, hunks }];
      yield* run("anthropic", apiUrl, noCache, { ...request, files });
      const bodies = asked.map(({ body }) => body);
      assert.isAbove(bodies.length, 1);
      assert.isBelow(Math.max(...bodies.map((body) => body.length)), 50_000);
      const everything = bodies.join("");
      for (const [index] of newLines.entries()) {
        assert.include(everything, `${21 + index}| line${index};`);
      }
    }),
  );

  it("reads a large change in parts that keep their line numbers", () => {
    const parts = partsOf([file("src/a.ts", 250), file("src/b.ts", 3)], 8000);
    const starts = parts.flatMap(({ hunks }) => hunks.map(({ range }) => range.newStart));
    assert.deepStrictEqual(starts, [21, 121, 221, 21]);
    assert.strictEqual(parts.at(-1)?.file.newPath, "src/b.ts");
  });
});
