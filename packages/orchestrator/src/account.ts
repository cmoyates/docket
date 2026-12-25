import { execFile } from "node:child_process";

import { Effect } from "effect";

import { accountPath, listModels } from "./chatgpt-account.ts";
import { signIn, signOut } from "./chatgpt-sign-in.ts";
import { rejected } from "./model-review.ts";

// `just sign-in` and `just sign-out`: the reviewer's ChatGPT account, for `--provider chatgpt`.

const USAGE = "Usage: sign-in [--another] | sign-out";

const say = (words: string) =>
  Effect.sync(() => {
    process.stdout.write(`${words}\n`);
  });

const openInBrowser = (address: string) =>
  Effect.gen(function* () {
    yield* say(`Sign in with ChatGPT in your browser. If it doesn't open, go to:\n\n${address}\n`);
    yield* Effect.sync(() => {
      const opener = process.platform === "darwin" ? "/usr/bin/open" : "xdg-open";
      // The address is on screen as well, so a browser that doesn't open is no failure.
      execFile(opener, [address], () => undefined);
    });
  });

const path = accountPath();

const leave = Effect.fnUntraced(function* (forget: boolean) {
  const confirmed = yield* signOut({ path }, forget);
  if (!confirmed) {
    yield* say(
      "OpenAI didn't confirm it. Disconnect Docket at https://chatgpt.com/settings/usage to be sure.",
    );
  }
});

const enter = Effect.fnUntraced(function* (another: boolean) {
  if (another) {
    yield* leave(true);
  }
  const name = yield* signIn({ path, open: openInBrowser });
  yield* say(
    `Signed in as ${name}. Reviews with \`--provider chatgpt\` now use your ChatGPT plan.\nSee and limit what Docket uses at https://chatgpt.com/settings/usage`,
  );
  // Without the list the reviewer is signed in all the same.
  const models = yield* listModels(path).pipe(Effect.orElseSucceed(() => []));
  yield* say(
    models.length > 0
      ? `Models for \`--model\`: ${models.join(", ")}`
      : "OpenAI didn't say which models your plan offers.",
  );
});

const commands = new Map([
  ["sign-in", enter(false)],
  ["sign-in --another", enter(true)],
  ["sign-out", leave(false).pipe(Effect.andThen(say("Signed out.")))],
]);

const main = commands.get(process.argv.slice(2).join(" ")) ?? Effect.fail(rejected(USAGE));

const exit = await Effect.runPromiseExit(main.pipe(Effect.tapError(({ message }) => say(message))));
process.exit(exit._tag === "Success" ? 0 : 1);
