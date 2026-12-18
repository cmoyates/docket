import { Command, Component, UiSchema } from "@effect/ui";
import { Schema } from "effect";

export const PlaygroundMessage = UiSchema.TaggedEnum({
  ClickedIncrement: {},
  ToggledEnabled: {},
  ChangedName: { name: Schema.String },
  RequestedGreeting: {},
  ReceivedGreeting: { text: Schema.String },
  FailedGreeting: { reason: Schema.String },
});

const Greeting = Schema.Union([
  Schema.TaggedStruct("Idle", {}),
  Schema.TaggedStruct("Loading", {}),
  Schema.TaggedStruct("Loaded", { text: Schema.String }),
  Schema.TaggedStruct("Failed", { reason: Schema.String }),
]);

/** The playground's only I/O. Apps and tests provide its Layer. */
export class FetchGreeting extends Command.Service<FetchGreeting>()("playground/FetchGreeting", {
  args: { name: Schema.String },
  success: PlaygroundMessage,
}) {}

const PlaygroundDef = Component.define({
  name: "Playground",
  model: Schema.Struct({
    count: Schema.Finite,
    enabled: Schema.Boolean,
    name: Schema.String,
    greeting: Greeting,
  }),
  message: PlaygroundMessage,
});

export const PlaygroundLogic = PlaygroundDef.logic({
  init: () => ({ count: 0, enabled: false, name: "", greeting: { _tag: "Idle" } as const }),
  update: {
    ClickedIncrement: ($) => $.evolve({ count: $.model.count + 1 }),
    ToggledEnabled: ($) => $.evolve({ enabled: !$.model.enabled }),
    ChangedName: ($, { name }) => $.evolve({ name }),
    RequestedGreeting: ($) =>
      $.model.greeting._tag === "Loading"
        ? $.model
        : $.evolve({ greeting: { _tag: "Loading" } }).run(
            FetchGreeting.make({ name: $.model.name }),
          ),
    ReceivedGreeting: ($, { text }) => $.evolve({ greeting: { _tag: "Loaded", text } }),
    FailedGreeting: ($, { reason }) => $.evolve({ greeting: { _tag: "Failed", reason } }),
  },
});
