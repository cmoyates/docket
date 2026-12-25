import { chmod, mkdir, readFile, rename, rm, rmdir, stat, writeFile } from "node:fs/promises";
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

/** What is kept about the ChatGPT account, in a file that only its owner can read. */
const Account = Schema.Struct({
  /** Names this computer to OpenAI. It is random. */
  hostId: Schema.NonEmptyString,
  /** What OpenAI calls Docket for this account. It outlives signing out. */
  registration: Schema.optionalKey(
    Schema.Struct({ clientId: Schema.NonEmptyString, subject: Schema.NonEmptyString }),
  ),
  tokens: Schema.optionalKey(Tokens),
  /** Names the sign-in that waits for the browser. Without it, nobody waits for that one any more. */
  attempt: Schema.optionalKey(Schema.NonEmptyString),
});
export type Account = typeof Account.Type;

/**
 * Where the account is kept while somebody is signed in: it is the person's, whichever data folder
 * Docket uses. Docket's window only looks whether this file exists.
 */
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
  "Docket isn't signed in to ChatGPT. Sign in in its settings, or with `just sign-in`.",
);

const refusedWith = (code: string) =>
  rejected(
    `OpenAI ended the sign-in (${code}). Sign in again in Docket's settings, or with \`just sign-in\`.`,
  );
/** The reviewer or OpenAI has taken back what the tokens allowed. */
const GRANT_ENDED = refusedWith("invalid_grant");

const onFile = <A>(attempt: () => Promise<A>) =>
  Effect.tryPromise({ try: attempt, catch: () => unusableFile });

/** What outlives signing out is kept beside the account, without tokens. */
const signedOutPath = (path: string): string => path.replace(/(?:\.json)?$/u, "-signed-out.json");

const readFrom = (path: string) =>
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

/** The account that belongs to `path`, if there is one, signed in or not. */
export const readAccount = (path: string) =>
  readFrom(path).pipe(
    Effect.flatMap((account) =>
      account === undefined ? readFrom(signedOutPath(path)) : Effect.succeed(account),
    ),
  );

/** Replaces the account at once, so that a crash leaves the old or the new one. */
export const writeAccount = (path: string, account: Account) =>
  onFile(async () => {
    const isSignedIn = account.tokens !== undefined;
    const target = isSignedIn ? path : signedOutPath(path);
    const draft = `${target}.${process.pid}.new`;
    await mkdir(dirname(path), { recursive: true, mode: 0o700 });
    await writeFile(draft, JSON.stringify(account), { mode: 0o600 });
    await chmod(draft, 0o600);
    await rename(draft, target);
    // Last, because the account with the tokens is the one that counts.
    await rm(isSignedIn ? signedOutPath(path) : path, { force: true });
  });

const isLeftBehind = async (folder: string): Promise<boolean> => {
  const { mtimeMs } = await stat(folder).catch(() => ({ mtimeMs: Number.POSITIVE_INFINITY }));
  return Date.now() - mtimeMs > LOCK_LIFETIME;
};

/** Takes away a lock that was left behind. Fails while somebody else is doing that. */
const breakLock = async (lock: string): Promise<void> => {
  if (!(await isLeftBehind(lock))) {
    return;
  }
  const breaking = `${lock}.breaking`;
  if (await isLeftBehind(breaking)) {
    await rmdir(breaking);
  }
  await mkdir(breaking);
  // Somebody else may have broken it since, and hold a new one.
  if (await isLeftBehind(lock)) {
    await rmdir(lock);
  }
  await rmdir(breaking);
};

/** Lets one process at a time change the account: each renewal replaces the one before. */
export const alone = <A, E, R>(path: string, change: Effect.Effect<A, E, R>) => {
  const lock = `${path}.lock`;
  const take = onFile(async () => {
    await mkdir(dirname(path), { recursive: true, mode: 0o700 });
    await breakLock(lock);
    await mkdir(lock);
  }).pipe(Effect.retry({ schedule: Schedule.spaced("200 millis"), times: 150 }));
  return Effect.acquireUseRelease(
    take,
    () => change,
    () => onFile(() => rmdir(lock)).pipe(Effect.ignore),
  );
};

/** Sends a form to OpenAI's sign-in. The answer is only read as JSON if it is one. */
const postForm = (address: string, form: Record<string, string>) =>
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

/** Has OpenAI end what the refresh token `token` allows. Returns whether it confirmed that. */
export const revoke = (addresses: Addresses, clientId: string, token: string) =>
  postForm(addresses.revoke, {
    token,
    token_type_hint: "refresh_token",
    client_id: clientId,
  }).pipe(
    Effect.map(({ ok }) => ok),
    Effect.orElseSucceed(() => false),
  );

/** The tokens in an answer of the token address, with what else it says. */
export const requestTokens = Effect.fn("ChatGptAccount.requestTokens")(function* (
  addresses: Addresses,
  form: Record<string, string>,
) {
  const { body, ok, status } = yield* postForm(addresses.token, { ...form, resource: RESOURCE });
  if (status >= 500 || status === 429) {
    return yield* unreachable;
  }
  if (!ok) {
    const { error } = yield* Schema.decodeUnknownEffect(Refusal)(body).pipe(
      Effect.orElseSucceed(() => ({ error: "unknown" })),
    );
    // Its code is all that is passed on.
    return yield* refusedWith(/^[a-z_]{1,60}$/u.test(error) ? error : "unknown");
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
    const { tokens, ...left } = account;
    const { registration } = account;
    return yield* requestTokens(addresses, {
      grant_type: "refresh_token",
      client_id: registration.clientId,
      refresh_token: tokens.refresh,
    }).pipe(
      Effect.tap((renewed) => writeAccount(path, { ...account, tokens: renewed.tokens })),
      Effect.map((renewed) => renewed.tokens),
      Effect.catchTag("ProviderFailure", (failure) => {
        if (failure.message === GRANT_ENDED.message) {
          // Docket must not look signed in. Any other refusal may pass, and keeps the tokens.
          return writeAccount(path, left).pipe(Effect.andThen(Effect.fail(failure)));
        }
        // A bad network is no reason to stop while the old token works.
        return lastsUntil(tokens, now) ? Effect.succeed(tokens) : Effect.fail(failure);
      }),
    );
  });
  return Redacted.make((yield* alone(path, renew)).access);
});
