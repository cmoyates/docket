import { chmod, mkdir, readFile, rename, rmdir, stat, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

import { Clock, Effect, Redacted, Schedule, Schema } from "effect";

import { rejected } from "./model-review.ts";
import { ProviderFailure } from "./provider.ts";

/** The addresses of OpenAI's "Sign in with ChatGPT". */
export const OPENAI = {
  issuer: "https://auth.openai.com",
  authorize: "https://auth.openai.com/api/accounts/authorize",
  token: "https://auth.openai.com/api/accounts/oauth/token",
  revoke: "https://auth.openai.com/api/accounts/oauth/revoke",
  keys: "https://auth.openai.com/.well-known/jwks.json",
  models: "https://api.openai.com/v1/models",
};
export type Addresses = typeof OPENAI;

/** What the tokens are for. */
export const RESOURCE = "https://api.openai.com/v1";
/** The permission to use the reviewer's ChatGPT plan. */
export const PLAN_SCOPE = "chatgpt.tokens.use.direct";

/** Longer than an analysis may take, so that a token doesn't end during one. */
const RENEW_BEFORE = 15 * 60 * 1000;
/** A lock that is older than this was left behind. */
const LOCK_LIFETIME = 60 * 1000;

const Tokens = Schema.Struct({
  access: Schema.NonEmptyString,
  refresh: Schema.NonEmptyString,
  expiresAt: Schema.Finite,
});
type Tokens = typeof Tokens.Type;

/** What is kept about the ChatGPT account, in one file that only its owner can read. */
const Account = Schema.Struct({
  /** Names this computer to OpenAI. It is random. */
  hostId: Schema.NonEmptyString,
  /** What OpenAI calls Docket for this account. It outlives signing out. */
  registration: Schema.optionalKey(
    Schema.Struct({ clientId: Schema.NonEmptyString, subject: Schema.NonEmptyString }),
  ),
  tokens: Schema.optionalKey(Tokens),
});
export type Account = typeof Account.Type;

/** Where the account is kept: it is the person's, whichever data folder Docket uses. */
export const accountPath = (): string => join(homedir(), ".docket", "chatgpt.json");

const TokenAnswer = Schema.Struct({
  access_token: Schema.NonEmptyString,
  refresh_token: Schema.NonEmptyString,
  expires_in: Schema.Finite,
  id_token: Schema.optionalKey(Schema.String),
  scope: Schema.optionalKey(Schema.String),
});

const Refusal = Schema.Struct({ error: Schema.String });

const unreachable = new ProviderFailure({
  category: "unavailable",
  message: "OpenAI can't be reached to sign in. Check the network, and try again.",
  retryable: true,
});
const unusableFile = rejected("Docket can't use ~/.docket/chatgpt.json, where your sign-in is.");
const signInFirst = rejected(
  "Docket isn't signed in to ChatGPT. Run `just sign-in`, and analyze again.",
);

const onFile = <A>(attempt: () => Promise<A>) =>
  Effect.tryPromise({ try: attempt, catch: () => unusableFile });

/** The account in `path`, if there is one. */
export const readAccount = (path: string) =>
  onFile(async () => {
    try {
      return await readFile(path, "utf8");
    } catch (error) {
      if (error instanceof Error && "code" in error && error.code === "ENOENT") {
        return undefined;
      }
      throw error;
    }
  }).pipe(
    Effect.flatMap((text) =>
      text === undefined
        ? Effect.undefined
        : Schema.decodeEffect(Schema.fromJsonString(Account))(text).pipe(
            Effect.mapError(() => unusableFile),
          ),
    ),
  );

/** Replaces the file at once, so that a crash leaves the old or the new one. */
export const writeAccount = (path: string, account: Account) =>
  onFile(async () => {
    const draft = `${path}.${process.pid}.new`;
    await mkdir(dirname(path), { recursive: true, mode: 0o700 });
    await writeFile(draft, JSON.stringify(account), { mode: 0o600 });
    await chmod(draft, 0o600);
    await rename(draft, path);
  });

/** Lets one process at a time change the account: each renewal replaces the one before. */
export const alone = <A, E, R>(path: string, change: Effect.Effect<A, E, R>) => {
  const lock = `${path}.lock`;
  const take = onFile(async () => {
    await mkdir(dirname(path), { recursive: true, mode: 0o700 });
    const { mtimeMs } = await stat(lock).catch(() => ({ mtimeMs: Number.POSITIVE_INFINITY }));
    if (Date.now() - mtimeMs > LOCK_LIFETIME) {
      await rmdir(lock);
    }
    await mkdir(lock);
  }).pipe(Effect.retry({ schedule: Schedule.spaced("200 millis"), times: 150 }));
  return Effect.acquireUseRelease(
    take,
    () => change,
    () => onFile(() => rmdir(lock)).pipe(Effect.ignore),
  );
};

/** Sends a form to OpenAI's sign-in. The answer is only read as JSON if it is one. */
export const postForm = (address: string, form: Record<string, string>) =>
  Effect.tryPromise({
    try: async (signal) => {
      const response = await fetch(address, {
        method: "POST",
        body: new URLSearchParams(form),
        // A redirect could take the tokens to somebody else.
        redirect: "error",
        signal,
      });
      const body: unknown = await response.json().catch(() => null);
      return { ok: response.ok, status: response.status, body };
    },
    catch: () => unreachable,
  }).pipe(Effect.timeoutOrElse({ duration: "30 seconds", orElse: () => Effect.fail(unreachable) }));

/** The tokens in an answer of the token address, with what else it says. */
export const requestTokens = Effect.fn("ChatGptAccount.requestTokens")(function* (
  addresses: Addresses,
  form: Record<string, string>,
) {
  const { body, ok, status } = yield* postForm(addresses.token, { ...form, resource: RESOURCE });
  if (status >= 500) {
    return yield* unreachable;
  }
  if (!ok) {
    const { error } = yield* Schema.decodeUnknownEffect(Refusal)(body).pipe(
      Effect.orElseSucceed(() => ({ error: "unknown" })),
    );
    // Its code is all that is passed on.
    const code = /^[a-z_]{1,60}$/u.test(error) ? error : "unknown";
    return yield* rejected(`OpenAI ended the sign-in (${code}). Run \`just sign-in\` again.`);
  }
  const answer = yield* Schema.decodeUnknownEffect(TokenAnswer)(body).pipe(
    Effect.mapError(() => rejected("OpenAI's answer to the sign-in can't be read.")),
  );
  const now = yield* Clock.currentTimeMillis;
  const tokens: Tokens = {
    access: answer.access_token,
    refresh: answer.refresh_token,
    expiresAt: now + answer.expires_in * 1000,
  };
  return { tokens, idToken: answer.id_token, scopes: answer.scope?.split(" ") };
});

const lastsUntil = (tokens: Tokens, time: number): boolean => tokens.expiresAt > time;

/** A token for the reviewer's ChatGPT plan, renewed in time. */
export const accessToken = Effect.fn("ChatGptAccount.accessToken")(function* (
  path: string,
  addresses: Addresses = OPENAI,
) {
  const now = yield* Clock.currentTimeMillis;
  const current = (yield* readAccount(path))?.tokens;
  if (current === undefined) {
    return yield* signInFirst;
  }
  if (lastsUntil(current, now + RENEW_BEFORE)) {
    return Redacted.make(current.access);
  }
  const renew = Effect.gen(function* () {
    // Another process may have renewed it meanwhile.
    const account = yield* readAccount(path);
    if (account?.registration === undefined || account.tokens === undefined) {
      return yield* signInFirst;
    }
    if (lastsUntil(account.tokens, now + RENEW_BEFORE)) {
      return account.tokens;
    }
    const { registration, tokens } = account;
    return yield* requestTokens(addresses, {
      grant_type: "refresh_token",
      client_id: registration.clientId,
      refresh_token: tokens.refresh,
    }).pipe(
      Effect.tap((renewed) => writeAccount(path, { ...account, tokens: renewed.tokens })),
      Effect.map((renewed) => renewed.tokens),
      Effect.catchTag("ProviderFailure", (failure) =>
        // A bad network is no reason to stop while the old token works.
        failure.retryable && lastsUntil(tokens, now)
          ? Effect.succeed(tokens)
          : Effect.fail(failure),
      ),
    );
  });
  return Redacted.make((yield* alone(path, renew)).access);
});

const Models = Schema.Struct({
  models: Schema.Array(Schema.Struct({ slug: Schema.String, visibility: Schema.String })),
});

/** The models that the reviewer's plan offers, in OpenAI's order. */
export const listModels = Effect.fn("ChatGptAccount.listModels")(function* (
  path: string,
  addresses: Addresses = OPENAI,
) {
  const token = yield* accessToken(path, addresses);
  const answer = yield* Effect.tryPromise({
    try: async (signal): Promise<unknown> => {
      const response = await fetch(addresses.models, {
        headers: { authorization: `Bearer ${Redacted.value(token)}` },
        redirect: "error",
        signal,
      });
      return response.json();
    },
    catch: () => unreachable,
  }).pipe(Effect.timeoutOrElse({ duration: "30 seconds", orElse: () => Effect.fail(unreachable) }));
  const { models } = yield* Schema.decodeUnknownEffect(Models)(answer).pipe(
    Effect.mapError(() => rejected("OpenAI's list of models can't be read.")),
  );
  return models
    .filter(({ slug, visibility }) => visibility === "list" && /^[\w.:-]{1,100}$/u.test(slug))
    .map(({ slug }) => slug);
});
