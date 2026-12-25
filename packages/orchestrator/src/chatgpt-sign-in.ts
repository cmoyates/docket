import { createHash, randomBytes, randomUUID } from "node:crypto";
import { createServer } from "node:http";

import { Deferred, Effect, Schema } from "effect";
import { createRemoteJWKSet, jwtVerify } from "jose";

import {
  alone,
  OPENAI,
  PLAN_SCOPE,
  readAccount,
  requestTokens,
  RESOURCE,
  revoke,
  writeAccount,
} from "./chatgpt-account.ts";
import type { Account, Addresses } from "./chatgpt-account.ts";
import { rejected } from "./model-review.ts";
import type { ProviderFailure } from "./provider.ts";

/** What a first sign-in says instead of a client's name. OpenAI answers with a name of its own. */
const NEW_CLIENT = "dynamic_agent_client";
const CALLBACK = "/auth/callback";

interface SignIn {
  /** Where the account is kept. */
  readonly path: string;
  /** Shows the reviewer a page in their browser. */
  readonly open: (address: string) => Effect.Effect<void, ProviderFailure>;
  readonly addresses?: Addresses;
}

const randomText = (): string => randomBytes(32).toString("base64url");

const page = (words: string): string =>
  `<!doctype html><meta charset="utf-8"><title>Docket</title><p style="font:16px system-ui;margin:4em">${words}</p>`;

/** Waits on this computer for the browser to come back with `state`. Any other visit is ignored. */
const listenForReturn = Effect.fnUntraced(function* (state: string) {
  const returned = yield* Deferred.make<URLSearchParams>();
  const services = yield* Effect.context();
  const server = yield* Effect.acquireRelease(
    Effect.callback<ReturnType<typeof createServer>, ProviderFailure>((resume) => {
      const listening = createServer((incoming, response) => {
        const { pathname, searchParams } = new URL(incoming.url ?? "/", "http://127.0.0.1");
        const expected = pathname === CALLBACK && searchParams.get("state") === state;
        response.writeHead(expected ? 200 : 404, { "content-type": "text/html" });
        response.end(page(expected ? "Go back to Docket." : "Nothing is here."));
        if (expected) {
          Effect.runForkWith(services)(Deferred.succeed(returned, searchParams));
        }
      });
      listening.once("error", () => {
        resume(Effect.fail(rejected("Docket can't listen for the browser on this computer.")));
      });
      listening.listen(0, "127.0.0.1", () => {
        resume(Effect.succeed(listening));
      });
    }),
    (listening) =>
      Effect.sync(() => {
        listening.close();
        listening.closeIdleConnections();
      }),
  );
  const address = server.address();
  const port = typeof address === "object" ? address?.port : undefined;
  return { redirect: `http://127.0.0.1:${port}${CALLBACK}`, returned };
});

const Identity = Schema.Struct({
  sub: Schema.NonEmptyString,
  nonce: Schema.String,
  email: Schema.optionalKey(Schema.String),
});

/** Who signed in, if OpenAI signed `idToken` for this attempt. */
const verify = Effect.fnUntraced(function* (
  addresses: Addresses,
  idToken: string | undefined,
  clientId: string,
  nonce: string,
) {
  const unproven = rejected("Docket can't tell who signed in, so it kept nothing.");
  const { payload } = yield* Effect.tryPromise({
    try: () =>
      jwtVerify(idToken ?? "", createRemoteJWKSet(new URL(addresses.keys)), {
        algorithms: ["RS256"],
        audience: clientId,
        issuer: addresses.issuer,
        requiredClaims: ["exp"],
      }),
    catch: () => unproven,
  });
  const identity = yield* Schema.decodeUnknownEffect(Identity)(payload).pipe(
    Effect.mapError(() => unproven),
  );
  return identity.nonce === nonce ? identity : yield* unproven;
});

/** The account, or nothing if its file is damaged. */
const readIfUsable = (path: string) =>
  readAccount(path).pipe(Effect.orElseSucceed(() => undefined));

/** This computer's part of the account, kept from before the first sign-in. */
const newAccount = (): Account => ({ hostId: `urn:uuid:${randomUUID()}` });

/** Writes down that the sign-in `attempt` waits for the browser. */
const begin = Effect.fnUntraced(function* (path: string, attempt: string) {
  // Signing in is also the way out of a damaged file.
  const account = { ...((yield* readIfUsable(path)) ?? newAccount()), attempt };
  yield* writeAccount(path, account);
  return account;
});

/** Keeps the tokens, unless somebody signed out or began another sign-in since `attempt`. */
const finish = Effect.fnUntraced(function* (
  { addresses, path }: { readonly addresses: Addresses; readonly path: string },
  attempt: string,
  account: Required<Pick<Account, "hostId" | "registration" | "tokens">>,
) {
  if ((yield* readIfUsable(path))?.attempt !== attempt) {
    yield* revoke(addresses, account.registration.clientId, account.tokens.refresh);
    return yield* rejected(
      "The sign-in was called off by signing out or by another one, so nothing was kept.",
    );
  }
  return yield* writeAccount(path, account);
});

/** Signs in with the browser, and keeps the tokens. Returns the account's address, to be shown. */
export const signIn = Effect.fn("ChatGpt.signIn")(function* ({
  addresses = OPENAI,
  open,
  path,
}: SignIn) {
  const attempt = randomText();
  const { hostId, registration } = yield* alone(path, begin(path, attempt));
  const [state, nonce, verifier] = [randomText(), randomText(), randomText()];
  const { redirect, returned } = yield* listenForReturn(state);
  const authorize = new URL(addresses.authorize);
  authorize.search = new URLSearchParams({
    ...(registration === undefined
      ? { client_id: NEW_CLIENT, agent_name_hint: "Docket" }
      : { client_id: registration.clientId }),
    ext_agent_host_id: hostId,
    response_type: "code",
    redirect_uri: redirect,
    scope: `openid profile email offline_access resource.invoke ${PLAN_SCOPE}`,
    resource: RESOURCE,
    state,
    nonce,
    code_challenge_method: "S256",
    code_challenge: createHash("sha256").update(verifier).digest("base64url"),
  }).toString();
  yield* open(authorize.href);
  const answer = yield* Deferred.await(returned).pipe(
    Effect.timeoutOrElse({
      duration: "10 minutes",
      orElse: () => Effect.fail(rejected("Nobody finished signing in within ten minutes.")),
    }),
  );
  const code = answer.get("code");
  if (answer.has("error") || code === null) {
    return yield* rejected("The sign-in was not finished, so nothing has changed.");
  }
  const clientId = answer.get("client_id") ?? registration?.clientId;
  if (clientId === undefined || clientId === NEW_CLIENT) {
    return yield* rejected("OpenAI didn't register Docket. Try again.");
  }
  if (registration !== undefined && clientId !== registration.clientId) {
    return yield* rejected("OpenAI answered for another registration, so nothing has changed.");
  }
  const { idToken, scopes, tokens } = yield* requestTokens(addresses, {
    grant_type: "authorization_code",
    client_id: clientId,
    code,
    code_verifier: verifier,
    redirect_uri: redirect,
  });
  const identity = yield* verify(addresses, idToken, clientId, nonce);
  if (registration !== undefined && registration.subject !== identity.sub) {
    return yield* rejected(
      "That is another ChatGPT account. Run `just sign-in --another` to change to it.",
    );
  }
  if (scopes?.includes(PLAN_SCOPE) !== true) {
    return yield* rejected(
      "Docket may not use your ChatGPT plan. Sign in again and allow it, or use an API key.",
    );
  }
  const signedIn = { hostId, registration: { clientId, subject: identity.sub }, tokens };
  yield* alone(path, finish({ addresses, path }, attempt, signedIn));
  return identity.email ?? "your ChatGPT account";
}, Effect.scoped);

/**
 * Signs out here, and at OpenAI if it can be reached. Returns whether OpenAI confirmed it. With
 * `forget`, the next sign-in can be for another account.
 */
export const signOut = Effect.fn("ChatGpt.signOut")(function* (
  { addresses = OPENAI, path }: Pick<SignIn, "addresses" | "path">,
  forget: boolean,
) {
  const change = Effect.gen(function* () {
    if (yield* Effect.isFailure(readAccount(path))) {
      yield* writeAccount(path, newAccount());
      return false;
    }
    const account = yield* readAccount(path);
    if (account === undefined) {
      return true;
    }
    const { hostId, registration, tokens } = account;
    const confirmed =
      registration === undefined || tokens === undefined
        ? true
        : yield* revoke(addresses, registration.clientId, tokens.refresh);
    const kept = forget || registration === undefined ? {} : { registration };
    yield* writeAccount(path, { hostId, ...kept });
    return confirmed;
  });
  return yield* alone(path, change);
});
