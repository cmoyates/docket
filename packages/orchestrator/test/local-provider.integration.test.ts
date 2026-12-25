import { createServer } from "node:http";
import type { IncomingMessage, ServerResponse } from "node:http";

import { decodeProviderEvent } from "@docket/contracts";
import { assert, describe, it } from "@effect/vitest";
import { Effect, Stream } from "effect";

import { noCache, openAnswerCache } from "../src/answer-cache.ts";
import { partsOf } from "../src/change-parts.ts";
import { layerLocalProvider } from "../src/local-provider.ts";
import type { AnalyzeRequest } from "../src/provider.ts";
import { runAnalysis } from "../src/run-analysis.ts";
import { demoRequest } from "./support.ts";

const file = (path: string, lines: number): AnalyzeRequest["files"][number] => ({
  oldPath: path,
  newPath: path,
  status: "modified",
  hunks: [
    {
      range: { oldStart: 11, oldCount: lines, newStart: 21, newCount: lines },
      oldLines: Array.from({ length: lines }, (_, index) => `old ${index}`),
      newLines: Array.from({ length: lines }, (_, index) => `new ${index}`),
    },
  ],
});

const request: AnalyzeRequest = { ...demoRequest, files: [file("src/a.ts", 4)] };

const finding = {
  title: "The owner check is gone",
  category: "security",
  severity: "high",
  confidence: 250,
  claim: "Anyone can change a project.",
  howToCheck: "Call it as someone else.",
  side: "new",
  startLine: 22,
  endLine: 23,
};

interface Asked {
  readonly path: string;
  readonly body: string;
}

const readBody = async (incoming: IncomingMessage): Promise<string> => {
  let body = "";
  for await (const chunk of incoming) {
    body += String(chunk);
  }
  return body;
};

/** A model server on this computer that gives `answer`, and remembers what it was asked. */
const modelServer = (
  answer: string,
  options: { tags?: unknown; redirect?: string; status?: number } = {},
) =>
  Effect.acquireRelease(
    Effect.promise(async () => {
      const asked: Asked[] = [];
      const respond = async (incoming: IncomingMessage, response: ServerResponse) => {
        const path = incoming.url ?? "";
        asked.push({ path, body: await readBody(incoming) });
        if (path === "/api/tags") {
          response.statusCode = options.tags === undefined ? 404 : 200;
          response.end(JSON.stringify(options.tags ?? {}));
        } else if (options.status !== undefined) {
          response.writeHead(options.status).end(answer);
        } else if (options.redirect === undefined) {
          response.end(JSON.stringify({ choices: [{ message: { content: answer } }] }));
        } else {
          response.writeHead(307, { location: options.redirect }).end();
        }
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
      return { asked, server, address: `http://127.0.0.1:${listening.port}` };
    }),
    ({ server }) =>
      Effect.sync(() => {
        server.closeAllConnections();
        server.close();
      }),
  );

/** Everything one run sends, decoded as strictly as Docket decodes it. */
const run = (server: string, model = "small", cache = noCache, what = request) =>
  runAnalysis(what).pipe(
    Stream.mapEffect((event) => decodeProviderEvent(event)),
    Stream.runCollect,
    Effect.map((events) => Array.from(events)),
    Effect.provide(layerLocalProvider({ cache, server, model })),
  );

/** How the last run ended, if it failed. */
const failureOf = (events: Effect.Success<ReturnType<typeof run>>) => {
  const last = events.at(-1);
  return last?.kind === "run.failed" ? last.payload : undefined;
};

const chats = (asked: readonly Asked[]) =>
  asked.filter(({ path }) => path === "/v1/chat/completions");

describe("the local model", () => {
  it.live("reviews the change, and cites the lines it was shown", () =>
    Effect.gen(function* () {
      const { address, asked } = yield* modelServer(JSON.stringify({ findings: [finding] }));
      const events = yield* run(address);
      const evidence = events.find((event) => event.kind === "evidence.proposed");
      assert.deepStrictEqual(evidence?.payload, {
        evidenceRef: "evidence-0-0",
        path: "src/a.ts",
        side: "new",
        lines: { startLine: 22, endLine: 23 },
      });
      const found = events.find((event) => event.kind === "finding.proposed");
      assert.deepStrictEqual(found?.payload.evidenceRefs, ["evidence-0-0"]);
      assert.strictEqual(found?.payload.confidence, 100);
      assert.strictEqual(events.at(-1)?.kind, "run.completed");
      assert.include(chats(asked)[0]?.body, "22| new 1");
      assert.include(chats(asked)[0]?.body, "12| old 1");
    }),
  );

  it.live("doesn't let the model cite lines it was not shown", () =>
    Effect.gen(function* () {
      const elsewhere = { ...finding, startLine: 500, endLine: 501 };
      const { address } = yield* modelServer(JSON.stringify({ findings: [elsewhere] }));
      const events = yield* run(address);
      assert.isUndefined(events.find((event) => event.kind === "evidence.proposed"));
      const found = events.find((event) => event.kind === "finding.proposed");
      assert.deepStrictEqual(found?.payload.evidenceRefs, []);
    }),
  );

  it.live("says so when an answer can't be read", () =>
    Effect.gen(function* () {
      const { address } = yield* modelServer("I think it looks great!");
      assert.include(failureOf(yield* run(address))?.message, "1 of 1 parts");
    }),
  );

  it.live.each([
    "https://models.example",
    "http://192.168.1.20:11434",
    "http://127.0.0.1.example.com",
    "http://127.0.0.1@models.example",
    "nonsense",
  ])("refuses %s, which isn't this computer", (server) =>
    Effect.gen(function* () {
      assert.strictEqual(failureOf(yield* run(server))?.category, "rejected");
    }),
  );

  it.live("refuses a cloud model by its name or by what Ollama says, and sends it nothing", () =>
    Effect.gen(function* () {
      const tags = { models: [{ name: "mine:latest", remote_host: "https://ollama.com:443" }] };
      const { address, asked } = yield* modelServer("{}", { tags });
      for (const model of [
        "kimi:cloud",
        "Kimi:Cloud",
        "gpt-oss:120b-cloud",
        "mine",
        "Mine:LATEST",
      ]) {
        assert.include(failureOf(yield* run(address, model))?.message, "cloud");
      }
      assert.isEmpty(chats(asked));
    }),
  );

  it.live("asks a model in the cloud once that was agreed to, and reads JSON in a fence", () =>
    Effect.gen(function* () {
      const answer = `Here it is:\n\`\`\`json\n${JSON.stringify({ findings: [finding] })}\n\`\`\``;
      const { address, asked } = yield* modelServer(answer);
      const events = yield* runAnalysis(request).pipe(
        Stream.mapEffect((event) => decodeProviderEvent(event)),
        Stream.runCollect,
        Effect.provide(
          layerLocalProvider({ server: address, model: "big:cloud", mayRunInCloud: true }),
        ),
      );
      assert.include(
        Array.from(events, ({ kind }) => kind),
        "finding.proposed",
      );
      assert.lengthOf(chats(asked), 1);
    }),
  );

  it.live("asks about the same code once, also for another review and without the server", () =>
    Effect.gen(function* () {
      const cache = yield* openAnswerCache(":memory:");
      const { address, asked, server } = yield* modelServer(
        JSON.stringify({ findings: [finding] }),
      );
      const first = yield* run(address, "small", cache);
      const longer = { ...request, files: [...request.files, file("src/b.ts", 2)] };
      yield* run(address, "small", cache, longer);
      assert.lengthOf(chats(asked), 2, "only the added file was a new question");
      yield* run(address, "other", cache);
      assert.lengthOf(chats(asked), 3, "another model is asked itself");
      server.closeAllConnections();
      server.close();
      const again = yield* run(address, "small", cache, { ...request, reviewId: "review_2" });
      assert.deepStrictEqual(
        again.filter(({ kind }) => kind !== "run.progress").map(({ payload }) => payload),
        first.filter(({ kind }) => kind !== "run.progress").map(({ payload }) => payload),
      );
    }),
  );

  it.live("doesn't remember an answer it can't read, and works if the cache can't be opened", () =>
    Effect.gen(function* () {
      const cache = yield* openAnswerCache(":memory:");
      const { address, asked } = yield* modelServer("nonsense");
      yield* run(address, "small", cache);
      yield* run(address, "small", cache);
      assert.lengthOf(chats(asked), 2);
      const broken = yield* openAnswerCache("/no/such/folder/answers.sqlite");
      yield* run(address, "small", broken);
      assert.lengthOf(chats(asked), 3);
    }),
  );

  it.live("refuses a model that Ollama doesn't list, or a list it can't read", () =>
    Effect.gen(function* () {
      for (const tags of [{ models: [] }, { models: [{ title: "small" }] }]) {
        const { address, asked } = yield* modelServer("{}", { tags });
        assert.strictEqual(failureOf(yield* run(address))?.category, "rejected");
        assert.isEmpty(chats(asked));
      }
    }),
  );

  it.live("says which lines were too long to show whole", () =>
    Effect.gen(function* () {
      const { address, asked } = yield* modelServer(JSON.stringify({ findings: [] }));
      const long = file("src/a.ts", 1);
      const hunks = long.hunks.map((hunk) => ({
        ...hunk,
        newLines: [`${"x".repeat(5000)}evil()`],
      }));
      const events = yield* run(address, "small", noCache, {
        ...request,
        files: [{ ...long, hunks }],
      });
      assert.include(failureOf(events)?.message, "src/a.ts:21");
      assert.include(chats(asked)[0]?.body, "[the rest of this line is not shown]");
    }),
  );

  it.live("never asks more at once than the model can read, however long the lines are", () =>
    Effect.gen(function* () {
      const { address, asked } = yield* modelServer(JSON.stringify({ findings: [] }));
      const wide = file("src/a.ts", 1);
      const newLines = Array.from({ length: 60 }, (_, index) => `line${index};${"x".repeat(1900)}`);
      const hunks = wide.hunks.map((hunk) => ({
        ...hunk,
        range: { ...hunk.range, newCount: newLines.length },
        newLines,
      }));
      yield* run(address, "small", noCache, { ...request, files: [{ ...wide, hunks }] });
      const bodies = chats(asked).map(({ body }) => body);
      assert.isBelow(Math.max(...bodies.map((body) => body.length)), 12_000);
      const everything = bodies.join("");
      for (const [index] of newLines.entries()) {
        assert.include(everything, `${21 + index}| line${index};`);
      }
    }),
  );

  it.live("passes on why the server refuses", () =>
    Effect.gen(function* () {
      const reason = JSON.stringify({ error: { message: "small was retired" } });
      const told = yield* modelServer(reason, { status: 410 });
      assert.include(failureOf(yield* run(told.address))?.message, "small was retired");
      const silent = yield* modelServer("", { status: 404 });
      assert.include(failureOf(yield* run(silent.address))?.message, "is installed");
    }),
  );

  it.live("doesn't follow a redirect", () =>
    Effect.gen(function* () {
      const other = yield* modelServer(JSON.stringify({ findings: [] }));
      const { address } = yield* modelServer("", { redirect: `${other.address}/elsewhere` });
      assert.isDefined(failureOf(yield* run(address)));
      assert.isEmpty(other.asked);
    }),
  );

  it("reads a large change in parts that keep their line numbers", () => {
    const parts = partsOf([file("src/a.ts", 250), file("src/b.ts", 3)], 8000);
    const starts = parts.flatMap(({ hunks }) => hunks.map(({ range }) => range.newStart));
    assert.deepStrictEqual(starts, [21, 121, 221, 21]);
    assert.strictEqual(parts.at(-1)?.file.newPath, "src/b.ts");
  });
});
