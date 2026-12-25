import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readdir, readFile, stat, utimes, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { IncomingMessage, ServerResponse } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { decodeProviderEvent } from "@docket/contracts";
import { assert, describe, it } from "@effect/vitest";
import { Effect, Redacted, Schema, Stream } from "effect";
import { exportJWK, generateKeyPair, SignJWT } from "jose";

import { runAccount } from "../src/account.ts";
import type { AccountEvent } from "../src/account.ts";
import {
  accessToken,
  alone,
  PLAN_SCOPE,
  readAccount,
  writeAccount,
} from "../src/chatgpt-account.ts";
import type { Account, Addresses } from "../src/chatgpt-account.ts";
import { signIn, signOut } from "../src/chatgpt-sign-in.ts";
import { layerCloudProvider } from "../src/cloud-provider.ts";
import { runAnalysis } from "../src/run-analysis.ts";
import { demoRequest, file } from "./support.ts";

const CLIENT = "oaiapp_docket";
const SCOPES = `openid profile email offline_access resource.invoke ${PLAN_SCOPE}`;

/** How the pretend OpenAI misbehaves. */
interface Behavior {
  scope?: string;
  subject?: string;
  nonce?: string;
  audience?: string;
  /** Signs with a key that OpenAI doesn't publish. */
  forged?: boolean;
  denied?: boolean;
  models?: unknown;
  /** The answer to a renewal. */
  renewal?: { status: number; body: unknown };
}

const readForm = async (incoming: IncomingMessage) => {
  let body = "";
  for await (const chunk of incoming) {
    body += String(chunk);
  }
  return new URLSearchParams(body);
};

/** Stands in for the browser: asks for the page, and follows it back to Docket. */
const browse = (address: string) =>
  Effect.promise(async () => {
    await fetch(address);
  });

/** The same, after somebody else tried to finish the sign-in with a code of theirs. */
const browseAfterStranger = (address: string) =>
  Effect.gen(function* () {
    const back = new URL(address).searchParams.get("redirect_uri") ?? "";
    const visit = yield* Effect.promise(() => fetch(`${back}?state=guess&code=evil`));
    assert.strictEqual(visit.status, 404);
    yield* browse(address);
  });

const answerModels = (models: unknown, { headers }: IncomingMessage, response: ServerResponse) => {
  const secret = headers["x-api-key"] ?? headers.authorization?.replace("Bearer ", "");
  const allowed = typeof secret === "string" && /^(?:key|access-\d)$/u.test(secret);
  response.writeHead(allowed ? 200 : 401).end(JSON.stringify(models));
};

/** Stands in for OpenAI's sign-in. It checks what a real one checks. */
const signInServer = (behavior: Behavior = {}) =>
  Effect.acquireRelease(
    Effect.promise(async () => {
      const published = await generateKeyPair("RS256");
      const forger = await generateKeyPair("RS256");
      const key = { ...(await exportJWK(published.publicKey)), kid: "1", alg: "RS256" };
      const asked: URLSearchParams[] = [];
      const forms: URLSearchParams[] = [];
      let issued = 0;

      const tokens = async (form: URLSearchParams) => {
        issued += 1;
        const nonce = behavior.nonce ?? asked.at(-1)?.get("nonce") ?? "";
        const idToken = await new SignJWT({ nonce, email: "reviewer@example.com" })
          .setProtectedHeader({ alg: "RS256", kid: "1" })
          .setIssuer("https://issuer.example")
          .setAudience(behavior.audience ?? form.get("client_id") ?? "")
          .setSubject(behavior.subject ?? "user-1")
          .setExpirationTime("1h")
          .sign(behavior.forged === true ? forger.privateKey : published.privateKey);
        return {
          access_token: `access-${issued}`,
          refresh_token: `refresh-${issued}`,
          id_token: idToken,
          token_type: "Bearer",
          expires_in: 3600,
          scope: behavior.scope ?? SCOPES,
        };
      };
      const answerForm = async (form: URLSearchParams) => {
        forms.push(form);
        if (form.get("grant_type") === "refresh_token") {
          return behavior.renewal ?? { status: 200, body: await tokens(form) };
        }
        const verifier = form.get("code_verifier") ?? "";
        const challenge = createHash("sha256").update(verifier).digest("base64url");
        return challenge === asked.at(-1)?.get("code_challenge")
          ? { status: 200, body: await tokens(form) }
          : { status: 400, body: { error: "invalid_grant" } };
      };
      const authorize = (searchParams: URLSearchParams, response: ServerResponse) => {
        asked.push(searchParams);
        const back = new URL(searchParams.get("redirect_uri") ?? "");
        back.search = new URLSearchParams({
          state: searchParams.get("state") ?? "",
          ...(behavior.denied === true
            ? { error: "access_denied" }
            : { code: "a-code", client_id: CLIENT }),
        }).toString();
        response.writeHead(302, { location: back.href }).end();
      };
      const respond = async (incoming: IncomingMessage, response: ServerResponse) => {
        const { pathname, searchParams } = new URL(incoming.url ?? "/", "http://127.0.0.1");
        if (pathname === "/authorize") {
          authorize(searchParams, response);
        } else if (pathname === "/keys") {
          response.end(JSON.stringify({ keys: [key] }));
        } else if (pathname === "/models") {
          answerModels(behavior.models ?? {}, incoming, response);
        } else if (pathname === "/revoke") {
          forms.push(await readForm(incoming));
          response.end();
        } else {
          const { body, status } = await answerForm(await readForm(incoming));
          response.writeHead(status).end(JSON.stringify(body));
        }
      };
      const server = createServer((incoming, response) => {
        void respond(incoming, response);
      });
      await new Promise<void>((resolve) => {
        server.listen(0, "127.0.0.1", resolve);
      });
      const listening = server.address();
      const port = typeof listening === "object" ? listening?.port : undefined;
      const base = `http://127.0.0.1:${port}`;
      const addresses: Addresses = {
        issuer: "https://issuer.example",
        authorize: `${base}/authorize`,
        token: `${base}/token`,
        revoke: `${base}/revoke`,
        keys: `${base}/keys`,
      };
      const path = join(await mkdtemp(join(tmpdir(), "docket-")), "home", "chatgpt.json");
      const models = `${base}/models`;
      const catalogs = { anthropic: models, openai: models, chatgpt: models };
      return { addresses, asked, catalogs, forms, path, server };
    }),
    ({ server }) =>
      Effect.sync(() => {
        server.closeAllConnections();
        server.close();
      }),
  );

const registration = { clientId: CLIENT, subject: "user-1" };
/** An account whose token ends in `minutes`. */
const signedIn = (minutes: number): Account => ({
  hostId: "urn:uuid:1",
  registration,
  tokens: { access: "old", refresh: "old-refresh", expiresAt: Date.now() + minutes * 60_000 },
});

/** Whether the window would take the reviewer for signed in. */
const isThere = (path: string) =>
  Effect.promise(async () => (await readdir(join(path, ".."))).includes("chatgpt.json"));

describe("signing in with ChatGPT", () => {
  it.live("registers Docket once, and keeps the tokens for the reviewer only", () =>
    Effect.gen(function* () {
      const { addresses, asked, forms, path } = yield* signInServer();
      const name = yield* signIn({ addresses, open: browse, path });
      assert.strictEqual(name, "reviewer@example.com");
      const first = Object.fromEntries(asked[0] ?? []);
      assert.strictEqual(first["client_id"], "dynamic_agent_client");
      assert.strictEqual(first["agent_name_hint"], "Docket");
      assert.strictEqual(first["scope"], SCOPES);
      assert.strictEqual(first["resource"], "https://api.openai.com/v1");
      assert.match(first["redirect_uri"] ?? "", /^http:\/\/127\.0\.0\.1:\d+\/auth\/callback$/u);
      assert.strictEqual(forms[0]?.get("client_id"), CLIENT);
      const account = yield* readAccount(path);
      assert.deepStrictEqual(account?.registration, { clientId: CLIENT, subject: "user-1" });
      assert.strictEqual(account?.tokens?.access, "access-1");
      const { mode } = yield* Effect.promise(() => stat(path));
      assert.strictEqual(mode & 0o777, 0o600);
      const kept = yield* Effect.promise(() => readFile(path, "utf8"));
      assert.notInclude(kept, "reviewer@example.com");
      assert.deepStrictEqual(yield* Effect.promise(() => readdir(join(path, ".."))), [
        "chatgpt.json",
      ]);

      yield* signIn({ addresses, open: browse, path });
      const second = Object.fromEntries(asked[1] ?? []);
      assert.strictEqual(second["client_id"], CLIENT);
      assert.isUndefined(second["agent_name_hint"]);
      assert.strictEqual(second["ext_agent_host_id"], first["ext_agent_host_id"]);
      assert.notStrictEqual(second["state"], first["state"]);
    }),
  );

  it.live.each([
    ["a forged identity", { forged: true }, "who signed in"],
    ["an identity for another attempt", { nonce: "old" }, "who signed in"],
    ["an identity for another app", { audience: "other" }, "who signed in"],
    ["a refusal", { denied: true }, "not finished"],
    ["no use of the plan", { scope: "openid profile email" }, "may not use your ChatGPT plan"],
  ] satisfies [string, Behavior, string][])("keeps nothing after %s", ([, behavior, words]) =>
    Effect.gen(function* () {
      const { addresses, path } = yield* signInServer(behavior);
      const failure = yield* Effect.flip(signIn({ addresses, open: browse, path }));
      assert.include(failure.message, words);
      assert.isUndefined((yield* readAccount(path))?.tokens);
    }),
  );

  it.live("is called off by signing out while the browser is open", () =>
    Effect.gen(function* () {
      const { addresses, forms, path } = yield* signInServer();
      const open = (address: string) =>
        signOut({ addresses, path }, false).pipe(Effect.andThen(browse(address)));
      const failure = yield* Effect.flip(signIn({ addresses, open, path }));
      assert.include(failure.message, "called off");
      assert.isUndefined((yield* readAccount(path))?.tokens);
      // OpenAI had already given out the tokens.
      assert.strictEqual(forms.at(-1)?.get("token"), "refresh-1");
    }),
  );

  it.live("sends the reviewer back to Docket, wherever they came from", () =>
    Effect.gen(function* () {
      const { addresses, path } = yield* signInServer();
      let words = "";
      const open = (address: string) =>
        Effect.promise(async () => {
          words = await (await fetch(address)).text();
        });
      yield* signIn({ addresses, open, path });
      assert.include(words, "Go back to Docket.");
    }),
  );

  it.live("doesn't change to another account by accident", () =>
    Effect.gen(function* () {
      const { addresses, path } = yield* signInServer({ subject: "user-2" });
      yield* writeAccount(path, signedIn(60));
      const failure = yield* Effect.flip(signIn({ addresses, open: browse, path }));
      assert.include(failure.message, "another ChatGPT account");
      assert.strictEqual((yield* readAccount(path))?.tokens?.access, "old");
    }),
  );

  it.live("ignores visitors that don't know the attempt", () =>
    Effect.gen(function* () {
      const { addresses, path } = yield* signInServer();
      yield* signIn({ addresses, open: browseAfterStranger, path });
      assert.strictEqual((yield* readAccount(path))?.tokens?.access, "access-1");
    }),
  );

  it.live("signs out at OpenAI too, and can forget which account it was", () =>
    Effect.gen(function* () {
      const { addresses, forms, path } = yield* signInServer();
      yield* writeAccount(path, signedIn(60));
      assert.isTrue(yield* signOut({ addresses, path }, false));
      assert.strictEqual(forms[0]?.get("token"), "old-refresh");
      assert.deepStrictEqual(yield* readAccount(path), { hostId: "urn:uuid:1", registration });
      yield* signOut({ addresses, path }, true);
      assert.deepStrictEqual(yield* readAccount(path), { hostId: "urn:uuid:1" });
    }),
  );

  it.live("leaves the account's file only while somebody is signed in", () =>
    Effect.gen(function* () {
      const refused = yield* signInServer({ denied: true });
      yield* Effect.flip(signIn({ ...refused, open: browse }));
      assert.isFalse(yield* isThere(refused.path), "after a sign-in that wasn't finished");
      const server = yield* signInServer();
      yield* signIn({ ...server, open: browse });
      assert.isTrue(yield* isThere(server.path));
      yield* signOut(server, false);
      assert.isFalse(yield* isThere(server.path), "after signing out");
      const again = yield* signIn({ ...server, open: browse });
      assert.strictEqual(again, "reviewer@example.com");
      assert.strictEqual(server.asked[1]?.get("client_id"), CLIENT, "the registration is kept");
    }),
  );
});

describe("the token for a ChatGPT plan", () => {
  it.live("is renewed before it ends, once for everybody who asks", () =>
    Effect.gen(function* () {
      const { addresses, forms, path } = yield* signInServer();
      yield* writeAccount(path, signedIn(60));
      assert.strictEqual(Redacted.value(yield* accessToken(path, addresses)), "old");
      assert.isEmpty(forms);
      yield* writeAccount(path, signedIn(5));
      const all = yield* Effect.all(
        Array.from({ length: 5 }, () => accessToken(path, addresses)),
        { concurrency: "unbounded" },
      );
      assert.deepStrictEqual(
        new Set(all.map((token) => Redacted.value(token))),
        new Set(["access-1"]),
      );
      assert.lengthOf(forms, 1);
      assert.strictEqual((yield* readAccount(path))?.tokens?.refresh, "refresh-1");
    }),
  );

  it.live("is changed by one process at a time, also after one that was killed", () =>
    Effect.gen(function* () {
      const { path } = yield* signInServer();
      const longAgo = new Date(Date.now() - 10 * 60_000);
      for (const left of [`${path}.lock`, `${path}.lock.breaking`]) {
        yield* Effect.promise(() => mkdir(left, { recursive: true }));
        yield* Effect.promise(() => utimes(left, longAgo, longAgo));
      }
      let inside = 0;
      let most = 0;
      const change = Effect.gen(function* () {
        inside += 1;
        most = Math.max(most, inside);
        yield* Effect.sleep("5 millis");
        inside -= 1;
      });
      yield* Effect.all(
        Array.from({ length: 8 }, () => alone(path, change)),
        { concurrency: "unbounded" },
      );
      assert.strictEqual(most, 1);
      assert.isEmpty(yield* Effect.promise(() => readdir(join(path, ".."))));
    }),
  );

  it.live("says what to do without one, or when OpenAI has ended the sign-in", () =>
    Effect.gen(function* () {
      const ended = { status: 400, body: { error: "invalid_grant", detail: "old-refresh" } };
      const { addresses, path } = yield* signInServer({ renewal: ended });
      const nobody = yield* Effect.flip(accessToken(path, addresses));
      assert.include(nobody.message, "just sign-in");
      yield* writeAccount(path, signedIn(5));
      const failure = yield* Effect.flip(accessToken(path, addresses));
      assert.include(failure.message, "invalid_grant");
      assert.notInclude(failure.message, "old-refresh");
      // What OpenAI has ended is of no more use.
      assert.deepStrictEqual(yield* readAccount(path), { hostId: "urn:uuid:1", registration });
    }),
  );

  it.live("is used to its end while OpenAI has trouble", () =>
    Effect.gen(function* () {
      const { addresses, path } = yield* signInServer({ renewal: { status: 503, body: {} } });
      yield* writeAccount(path, signedIn(5));
      assert.strictEqual(Redacted.value(yield* accessToken(path, addresses)), "old");
      yield* writeAccount(path, signedIn(-5));
      assert.isTrue((yield* Effect.flip(accessToken(path, addresses))).retryable);
    }),
  );
});

const answer = JSON.stringify({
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
const response = { id: "resp_1", object: "response", created_at: 1, model: "m", output: [] };
const item = {
  id: "item_1",
  type: "message",
  role: "assistant",
  status: "completed",
  content: [{ type: "output_text", text: answer, annotations: [], logprobs: [] }],
};
const completed = [
  { type: "response.something_new", sequence_number: 0 },
  { type: "response.output_item.done", output_index: 0, sequence_number: 1, item },
  {
    type: "response.completed",
    sequence_number: 2,
    response: { ...response, status: "completed" },
  },
];
const failedWith = (code: string) => [
  {
    type: "response.failed",
    sequence_number: 0,
    response: { ...response, status: "failed", error: { code, message: "no" } },
  },
];

/** Stands in for OpenAI's Responses API, as it is for ChatGPT plans. */
const planServer = (reply: { status?: number; events?: readonly unknown[]; body?: unknown }) =>
  Effect.acquireRelease(
    Effect.promise(async () => {
      const asked: { authorization: string | undefined; body: string }[] = [];
      const respond = async (incoming: IncomingMessage, outgoing: ServerResponse) => {
        let body = "";
        for await (const chunk of incoming) {
          body += String(chunk);
        }
        asked.push({ authorization: incoming.headers.authorization, body });
        if (reply.events === undefined) {
          outgoing.writeHead(reply.status ?? 200, { "content-type": "application/json" });
          outgoing.end(JSON.stringify(reply.body));
          return;
        }
        outgoing.writeHead(200, { "content-type": "text/event-stream" });
        outgoing.end(reply.events.map((event) => `data: ${JSON.stringify(event)}\n\n`).join(""));
      };
      const server = createServer((incoming, outgoing) => {
        void respond(incoming, outgoing);
      });
      await new Promise<void>((resolve) => {
        server.listen(0, "127.0.0.1", resolve);
      });
      const listening = server.address();
      const port = typeof listening === "object" ? listening?.port : undefined;
      return { apiUrl: `http://127.0.0.1:${port}`, asked, server };
    }),
    ({ server }) =>
      Effect.sync(() => {
        server.closeAllConnections();
        server.close();
      }),
  );

const review = (apiUrl: string) =>
  runAnalysis({ ...demoRequest, files: [file("src/a.ts", 4)] }).pipe(
    Stream.mapEffect((event) => decodeProviderEvent(event)),
    Stream.runCollect,
    Effect.map((events) => Array.from(events)),
    Effect.provide(
      layerCloudProvider({
        access: "chatgpt",
        apiUrl,
        model: "gpt-test",
        secret: Effect.succeed(Redacted.make("a-token")),
      }),
    ),
  );

const Question = Schema.fromJsonString(
  Schema.Struct({
    model: Schema.String,
    store: Schema.Boolean,
    stream: Schema.Boolean,
    input: Schema.Array(Schema.Struct({ role: Schema.String, content: Schema.Unknown })),
    text: Schema.Unknown,
  }),
);

describe("a review with a ChatGPT plan", () => {
  it.live("asks in the way that plans allow, and reads the stream", () =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* planServer({ events: completed });
      const events = yield* review(apiUrl);
      const kinds = events.map(({ kind }) => kind);
      assert.include(kinds, "finding.proposed");
      assert.strictEqual(kinds.at(-1), "run.completed");
      assert.strictEqual(asked[0]?.authorization, "Bearer a-token");
      const body = asked[0]?.body ?? "";
      const question = yield* Schema.decodeEffect(Question)(body);
      assert.isTrue(question.stream);
      assert.isFalse(question.store);
      assert.deepStrictEqual(
        question.input.map(({ role }) => role),
        ["developer", "user"],
      );
      // What OpenAI refuses for plans.
      for (const refused of ["max_output_tokens", "temperature", "metadata", "truncation"]) {
        assert.notInclude(body, `"${refused}":`);
      }
    }),
  );

  const limit = "subscription_sharing_usage_limit_exceeded";
  it.live.each([
    ["before the answer", { status: 429, body: { error: { code: limit, message: "no" } } }],
    ["during the answer", { events: failedWith(limit) }],
  ] as const)("stops when the plan is used up, %s", ([, reply]) =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* planServer(reply);
      const last = (yield* review(apiUrl)).at(-1);
      assert.strictEqual(last?.kind, "run.failed");
      assert.include(JSON.stringify(last), "chatgpt.com/settings/usage");
      assert.lengthOf(asked, 1);
    }),
  );

  it.live("says how to sign in again when the token is refused", () =>
    Effect.gen(function* () {
      const { apiUrl, asked } = yield* planServer({ status: 401, body: { detail: "a-token" } });
      const last = JSON.stringify((yield* review(apiUrl)).at(-1));
      assert.include(last, "just sign-in");
      assert.notInclude(last, "a-token");
      assert.lengthOf(asked, 1);
    }),
  );
});

describe("the accounts, for the window's settings", () => {
  const plan = {
    models: [
      { slug: "gpt-new", visibility: "list", display_name: "New" },
      { slug: "gpt-internal", visibility: "hide" },
      { slug: "\u001B[31mred", visibility: "list" },
      { slug: "gpt-old", visibility: "list" },
    ],
  };

  /** What `words` lead to. A page to open is visited, as by a browser. */
  const eventsOf = Effect.fnUntraced(function* (
    words: string,
    { addresses, catalogs, path }: Effect.Success<ReturnType<typeof signInServer>>,
    key?: string,
  ) {
    const events: AccountEvent[] = [];
    const worked = yield* runAccount(words.split(" "), {
      addresses,
      catalogs,
      keyFor: () => key,
      path,
      report: (event) => {
        events.push(event);
        return event.kind === "open" ? browse(event.text) : Effect.void;
      },
    });
    return { events, kinds: events.map(({ kind }) => kind), worked };
  });

  it.live("signs in, lists the plan's models, and signs out", () =>
    Effect.gen(function* () {
      const server = yield* signInServer({ models: plan });
      assert.deepStrictEqual((yield* eventsOf("models chatgpt", server)).kinds, ["signed-out"]);
      const { events, kinds } = yield* eventsOf("sign-in", server);
      assert.deepStrictEqual(kinds, ["open", "signed-in", "models"]);
      assert.strictEqual(events[1]?.text, "reviewer@example.com");
      assert.deepStrictEqual(events[2]?.names, ["gpt-new", "gpt-old"]);
      const again = yield* eventsOf("models chatgpt", server);
      assert.deepStrictEqual(again.events[0]?.names, ["gpt-new", "gpt-old"]);
      assert.deepStrictEqual((yield* eventsOf("sign-out", server)).kinds, ["signed-out"]);
      assert.deepStrictEqual((yield* eventsOf("sign-in --another", server)).kinds, [
        "signed-out",
        "open",
        "signed-in",
        "models",
      ]);
    }),
  );

  it.live("is signed in also when the models can't be listed", () =>
    Effect.gen(function* () {
      const { events, worked } = yield* eventsOf("sign-in", yield* signInServer());
      assert.isTrue(worked);
      assert.deepStrictEqual(events.at(-1), { kind: "models", text: "", names: [] });
    }),
  );

  it.live("asks to sign in again when OpenAI ended it, or the file is damaged", () =>
    Effect.gen(function* () {
      const ended = { status: 400, body: { error: "invalid_grant" } };
      const server = yield* signInServer({ renewal: ended });
      yield* writeAccount(server.path, signedIn(5));
      const { events } = yield* eventsOf("models chatgpt", server);
      assert.strictEqual(events[0]?.kind, "signed-out");
      assert.include(events[0]?.text, "invalid_grant");
      yield* Effect.promise(() => writeFile(server.path, "{"));
      assert.deepStrictEqual((yield* eventsOf("models chatgpt", server)).kinds, ["signed-out"]);
      assert.include((yield* eventsOf("sign-in", server)).kinds, "signed-in");
    }),
  );

  it.live("lists what an API key may use, without what doesn't write text", () =>
    Effect.gen(function* () {
      const data = ["gpt-6-sol", "gpt-image-2", "text-embedding-4", "claude-opus-5-6"];
      const server = yield* signInServer({ models: { data: data.map((id) => ({ id })) } });
      for (const company of ["anthropic", "openai"]) {
        const { events } = yield* eventsOf(`models ${company}`, server, "key");
        assert.deepStrictEqual(events[0]?.names, ["gpt-6-sol", "claude-opus-5-6"]);
        const refused = yield* eventsOf(`models ${company}`, server, "wrong");
        assert.isFalse(refused.worked);
        assert.include(refused.events[0]?.text, "not accepted");
        assert.notInclude(JSON.stringify(refused.events), "wrong");
      }
      assert.deepStrictEqual((yield* eventsOf("models openai", server)).kinds, ["failed"]);
      assert.deepStrictEqual((yield* eventsOf("nonsense", server)).kinds, ["failed"]);
    }),
  );
});
