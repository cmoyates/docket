import { createHash } from "node:crypto";
import { DatabaseSync } from "node:sqlite";

import { Effect } from "effect";

/**
 * The models' answers, in an SQLite file on this computer, so that the same question isn't asked
 * twice. Docket deletes a review's answers with the review, by `review_id` (`store/answers.blood`).
 */
const SCHEMA = `CREATE TABLE IF NOT EXISTS answers (
  question TEXT NOT NULL,
  review_id TEXT NOT NULL,
  answer TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (question, review_id)
) STRICT`;

export interface AnswerCache {
  readonly find: (question: string) => Effect.Effect<string | undefined>;
  readonly keep: (question: string, reviewId: string, answer: string) => Effect.Effect<void>;
}

/** Remembers nothing. */
export const noCache: AnswerCache = {
  find: () => Effect.undefined,
  keep: () => Effect.void,
};

/** A question by its digest: the text of it holds source code, which is not kept. */
export const digestOf = (question: string): string =>
  createHash("sha256").update(question).digest("hex");

/** A cache that fails only costs time, so its failures are logged and go no further. */
const harmless = <A>(name: string, attempt: () => A) =>
  Effect.try({ try: attempt, catch: () => name }).pipe(
    Effect.catch((failed) => Effect.logWarning(`the answer cache failed: ${failed}`)),
  );

const using = (database: DatabaseSync): AnswerCache => ({
  find: (question) =>
    harmless("find", () => {
      const row = database
        .prepare("SELECT answer FROM answers WHERE question = ? LIMIT 1")
        .get(question);
      return typeof row?.["answer"] === "string" ? row["answer"] : undefined;
    }).pipe(Effect.map((answer) => answer ?? undefined)),
  keep: (question, reviewId, answer) =>
    harmless("keep", () => {
      database
        .prepare(
          "INSERT OR REPLACE INTO answers (question, review_id, answer, created_at) VALUES (?, ?, ?, ?)",
        )
        .run(question, reviewId, answer, Date.now());
    }).pipe(Effect.asVoid),
});

/** The cache in `path`, or one that remembers nothing if that can't be opened. */
export const openAnswerCache = (path: string) =>
  Effect.acquireRelease(
    harmless("open", () => {
      const database = new DatabaseSync(path);
      database.exec(`PRAGMA busy_timeout = 1000; ${SCHEMA}`);
      return database;
    }),
    (database) =>
      Effect.sync(() => {
        database?.close();
      }),
  ).pipe(Effect.map((database) => (database ? using(database) : noCache)));
