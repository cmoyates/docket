import { Story } from "@effect/ui/testing";
import { assert, describe, it } from "@effect/vitest";
import { Effect } from "effect";

import { FetchGreeting, PlaygroundLogic, PlaygroundMessage } from "./Playground.ts";

describe("Playground logic", () => {
  it.effect("counts clicks on the increment button", () =>
    Effect.gen(function* () {
      const story = yield* Story.make(PlaygroundLogic, {});
      assert.strictEqual(story.model.count, 0);
      story.send(PlaygroundMessage.ClickedIncrement());
      story.send(PlaygroundMessage.ClickedIncrement());
      assert.strictEqual(story.model.count, 2);
    }),
  );

  it.effect("flips the toggle on and back off", () =>
    Effect.gen(function* () {
      const story = yield* Story.make(PlaygroundLogic, {});
      assert.isFalse(story.model.enabled);
      story.send(PlaygroundMessage.ToggledEnabled());
      assert.isTrue(story.model.enabled);
      story.send(PlaygroundMessage.ToggledEnabled());
      assert.isFalse(story.model.enabled);
    }),
  );

  it.effect("keeps the latest text the user typed, including Unicode", () =>
    Effect.gen(function* () {
      const story = yield* Story.make(PlaygroundLogic, {});
      assert.strictEqual(story.model.name, "");
      story.send(PlaygroundMessage.ChangedName({ name: "Zoë 👋" }));
      assert.strictEqual(story.model.name, "Zoë 👋");
    }),
  );

  it.effect("shows loading until the greeting arrives, then shows it", () =>
    Effect.gen(function* () {
      const story = yield* Story.make(PlaygroundLogic, {});
      story.send(PlaygroundMessage.ChangedName({ name: "Ada" }));
      story
        .send(PlaygroundMessage.RequestedGreeting())
        .expectExact(FetchGreeting.make({ name: "Ada" }));
      assert.deepStrictEqual(story.model.greeting, { _tag: "Loading" });
      story.resolve(FetchGreeting, PlaygroundMessage.ReceivedGreeting({ text: "Hello, Ada" }));
      assert.deepStrictEqual(story.model.greeting, { _tag: "Loaded", text: "Hello, Ada" });
    }),
  );

  it.effect("records the failure reason when the greeting fails", () =>
    Effect.gen(function* () {
      const story = yield* Story.make(PlaygroundLogic, {});
      story.send(PlaygroundMessage.RequestedGreeting()).expectExact(FetchGreeting);
      story.resolve(FetchGreeting, PlaygroundMessage.FailedGreeting({ reason: "offline" }));
      assert.deepStrictEqual(story.model.greeting, { _tag: "Failed", reason: "offline" });
    }),
  );

  it.effect("ignores a second request while one is in flight", () =>
    Effect.gen(function* () {
      const story = yield* Story.make(PlaygroundLogic, {});
      story
        .send(PlaygroundMessage.RequestedGreeting())
        .expectExact(FetchGreeting)
        .keepPending(FetchGreeting);
      story.send(PlaygroundMessage.RequestedGreeting());
      assert.strictEqual(story.pending.length, 1);
      story.resolve(FetchGreeting, PlaygroundMessage.ReceivedGreeting({ text: "Hello" }));
    }),
  );
});
