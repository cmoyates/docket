import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import { decodeGreeting, decodeProviderEvent } from "@docket/contracts";
import { assert, describe, it } from "@effect/vitest";
import { Effect } from "effect";

import { demoRequest } from "./support.ts";

const main = fileURLToPath(new URL("../src/main.ts", import.meta.url));

const start = (
  fault = "none",
  options: { more?: string[]; folder?: string; env?: NodeJS.ProcessEnv } = {},
) => {
  const child = spawn("bun", [main, fault, ...(options.more ?? [])], {
    stdio: ["pipe", "pipe", "pipe"],
    cwd: options.folder,
    env: options.env,
  });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let log = "";
  child.stderr.setEncoding("utf8").on("data", (chunk: string) => {
    log += chunk;
  });
  return {
    exit: once(child, "exit"),
    log: () => log,
    next: async (): Promise<unknown> => {
      const line = await lines.next();
      return line.done === true ? undefined : JSON.parse(line.value);
    },
    send: (message: unknown) => child.stdin.write(`${JSON.stringify(message)}\n`),
    close: () => child.stdin.end(),
  };
};

const exitCode = async (exit: Promise<unknown[]>): Promise<unknown> => (await exit)[0];

describe("the orchestrator process", () => {
  it("greets, streams a whole run and leaves", async () => {
    const orchestrator = start();
    const greeting = await Effect.runPromise(decodeGreeting(await orchestrator.next()));
    assert.isFalse(greeting.sendsCodeElsewhere);
    orchestrator.send(demoRequest);
    let last = "";
    for (;;) {
      // Each line has to be read before the next.
      // oxlint-disable-next-line no-await-in-loop
      const message = await orchestrator.next();
      if (message === undefined) {
        break;
      }
      // Every line on stdout is protocol, and nothing else.
      // oxlint-disable-next-line no-await-in-loop
      last = (await Effect.runPromise(decodeProviderEvent(message))).kind;
    }
    assert.strictEqual(last, "run.completed");
    assert.strictEqual(await exitCode(orchestrator.exit), 0);
    assert.include(orchestrator.log(), "analysis started");
  });

  it("says that a cloud model sends code elsewhere, and doesn't start one without its key", async () => {
    const env = { HOME: process.env["HOME"], PATH: process.env["PATH"] };
    const more = ["test-model"];
    const key = "stand-in-that-must-not-leak";
    const claude = start("anthropic", { more, env: { ...env, ANTHROPIC_API_KEY: key } });
    const greeting = await Effect.runPromise(decodeGreeting(await claude.next()));
    assert.isTrue(greeting.sendsCodeElsewhere);
    claude.close();
    assert.strictEqual(await exitCode(claude.exit), 0);
    assert.notInclude(claude.log(), key);
    // The other company's key is no use.
    const openAi = start("openai", { more, env: { ...env, ANTHROPIC_API_KEY: key } });
    assert.isUndefined(await openAi.next());
    assert.strictEqual(await exitCode(openAi.exit), 1);
  });

  it("stops at once when cancelled", async () => {
    const orchestrator = start("stall");
    await orchestrator.next();
    orchestrator.send(demoRequest);
    await orchestrator.next();
    orchestrator.send({ type: "cancel" });
    assert.strictEqual(await exitCode(orchestrator.exit), 0);
  });

  it("leaves when Docket is gone", async () => {
    const orchestrator = start("stall");
    await orchestrator.next();
    orchestrator.send(demoRequest);
    await orchestrator.next();
    orchestrator.close();
    assert.strictEqual(await exitCode(orchestrator.exit), 0);
  });

  it("says in its greeting whether code would go elsewhere", async () => {
    for (const [mode, elsewhere] of [
      ["local", false],
      ["cloud", true],
    ] as const) {
      const orchestrator = start(mode, { more: ["http://127.0.0.1:1", "big:cloud"] });
      // One process at a time is enough.
      // oxlint-disable-next-line no-await-in-loop
      const greeting = await Effect.runPromise(decodeGreeting(await orchestrator.next()));
      assert.strictEqual(greeting.sendsCodeElsewhere, elsewhere);
      orchestrator.close();
    }
  });

  it("sends nothing to a proxy that a .env file names", async () => {
    const asked: string[] = [];
    const proxy = createServer((incoming, response) => {
      asked.push(incoming.url ?? "");
      response.end("{}");
    });
    await new Promise<void>((resolve) => {
      proxy.listen(0, "127.0.0.1", resolve);
    });
    const listening = proxy.address();
    const port = typeof listening === "object" ? listening?.port : undefined;
    const folder = await mkdtemp(join(tmpdir(), "docket-"));
    const names = ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"];
    await writeFile(
      join(folder, ".env"),
      names.map((name) => `${name}=http://127.0.0.1:${port}`).join("\n"),
    );
    // Nothing listens on port 1, so an answer could only come from the proxy.
    const orchestrator = start("local", { more: ["http://127.0.0.1:1", "small"], folder });
    await orchestrator.next();
    const file = {
      newPath: "a.ts",
      status: "added",
      hunks: [
        {
          range: { oldStart: 0, oldCount: 0, newStart: 1, newCount: 1 },
          oldLines: [],
          newLines: ["secret"],
        },
      ],
    };
    orchestrator.send({ ...demoRequest, files: [file] });
    await orchestrator.exit;
    proxy.close();
    assert.isEmpty(asked);
  });

  it("refuses a request it can't read, without repeating it", async () => {
    const orchestrator = start();
    await orchestrator.next();
    orchestrator.send({ ...demoRequest, extra: "private" });
    assert.strictEqual(await exitCode(orchestrator.exit), 1);
    assert.notInclude(orchestrator.log(), "private");
  });
});
