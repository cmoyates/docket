# Research: Rune, Effect UI and Bark

Date: 2026-12-18. I only read source; nothing upstream was executed during research.

## Revisions investigated

| Project             | Revision                                   | Commit date       | License |
| ------------------- | ------------------------------------------ | ----------------- | ------- |
| anomalyco/rune      | `5ddf09951a2c828fb33f9e4dab145f8a708a73ad` | 2026-12-18        | MIT     |
| Effect-TS/ui        | `9a74c8278e18ceea2ef0aa153d1b78fb69a8694a` | 2026-12-01        | MIT     |
| Makisuo/bark        | `69514f4964c521986692f7ec4c0b995470d55028` | 2026-12-18        | MIT     |
| Rune pinned by Bark | `c8578e3f16e349cd54a076b5abefe1b01ea81c6e` | (older than HEAD) | MIT     |

## Effect UI (`@effect/ui`)

- **Not on npm.** Consumers install a pkg.pr.new snapshot by commit: `https://pkg.pr.new/Effect-TS/ui/@effect/ui@9a74c82`. Bark pins this same commit. The snapshot ships built ESM (`dist/*.js` + `.d.ts`) and source.
- **Peer:** `effect ^4.1.4`. It doesn't bundle Effect, so our 4.2.1 is used and there's one Effect runtime in the tree.
- **Model:** Elm-style MVU per component.
  - Defined with `Component.define({ name, props, model, message, events })` and finished with `.make({ init, update, view, subscriptions })`.
  - Host-agnostic logic: `.logic({ init, update })`, then a host adds only a view. This is how Docket keeps logic portable.
- **Effects:**
  - `Command.make` / `Command.Service` (I/O behind a Layer, modes `concurrent | switch | queue`).
  - `Subscription.make`, `Query`, `Mount`.
- **No JSX.** Views use a builder: `h.el(tag).attr().on().children()`, `.key()`.
- **Custom hosts:** implement `Renderer.Host<Node>` (`packages/ui/src/Renderer.ts`).
  - The renderer sends **incremental mutations**: `createElement`, `createText`, `setText`, `setAttr`, `setProp`, `insertBefore`, `remove`, `setEvents`.
  - It calls `commit()` once per flush, which gives a natural batch boundary.
  - Identity: keyed components (`Name[key]`) and keyed elements. A changed prop never rebuilds a node.
  - Controlled props (e.g. `value`) are re-applied after each patch, so `update` can reject an edit.
  - References: `testing/TestHost.ts` (about 120-line plain-object host), `ui-opentui` (a non-DOM terminal host).
- **Testing** (`@effect/ui/testing`):
  - `Story`: pure, drives `update`. Commands stay pending as data, and the test resolves or fails them, so async work is fully deterministic. `Story.explore` model-checks orderings.
  - `Scene`: one view, no runtime.
  - `Play` / `TestHost`: integration. Real children and Layers, a test scheduler, `TestClock`, flush-order permutation.
  - Locators are host-neutral (`text`, `tag`, `attr`, `testId`, …). Custom hosts get their own Play via `Play.custom`.
  - None of these needs a DOM. They run in plain Vitest.
- **Strictness:** upstream builds with TS 7 + `@effect/tsgo`, `exactOptionalPropertyTypes`, `verbatimModuleSyntax`, which matches our config. Every API is tagged `@stability experimental`.

## Rune

- A pre-1.0 Rust native UI framework that moves fast: about 50 large commits in 25 days.
  - At HEAD it has its own GPU, windowing, accessibility, text and SVG stack. wgpu and winit were removed, and there are no `[patch.crates-io]` requirements.
  - The toolchain is stable 1.99.1 with no nightly features. Our 1.100.1 is newer.
- **App model:** `rune::run(AppSpec { title, size, init, view, scenes, setup, poll, .. })`.
  - `view(&State, &mut Cx) -> El` rebuilds a declarative tree each commit. It's folded into a retained node array, and `.key()` keeps identity.
  - Layout is Rune's own flex/grid engine. Resizing triggers a re-layout automatically.
  - Everything runs on one UI thread. Other threads push work through `AppHandle::update(f)` / `wake()` / `quit()`.
- **Motion:** analytic springs (`rune-motion`), `El::motion(..)`, enter/exit transitions. Reduce Motion is respected.
- **Text editing:** `rune-edit` `TextEdit`, with caret/selection/IME/undo. It's native IME via `NSTextInputClient`. Focus and selection survive while a key stays stable.
- **Rune Kit:** a broad component set (buttons, switch, inputs, select, menus, dialogs, split view, sidebar, virtualized tables and trees, markdown/mermaid, and a `DiffView` with review annotations). Themes are `Kit::neutral(dark)` / palette seeds.
- **Headless:**
  - `Runtime` / `App::headless_runtime` drive layout, hit testing (`find`, `element_at`, `presented`) and input without a window or GPU. They produce no pixels.
  - The `tooling` feature (in debug builds by default) adds `--snap PNG`, `--tree JSON` (elements, rects, styles, a11y, overflow warnings) and `--script` (tap, type, key, wheel on a virtual clock).
  - Without a GPU adapter it falls back to a CPU painter, so `--snap` works on CI machines.
  - `--inspect-socket` / `--inspect-background` offer live inspection without stealing focus. These are experimental.
- **`rune-embed` (new, 2026-12-09, not at Bark's pin):** Rune's own bridge for an outside runtime.
  - A flat numeric `NodeId` tree store, with incremental ops: `Create`, `SetProps`, `PatchProps`, `SetText`, `SetValue{ack_seq}`, `SetChildren`, `InsertChild`, `RemoveChild`, `MoveChild`, `Remove`, `Focus`, `ScrollTo`.
  - Events: `Press`, `Input{seq}`, `Submit`, `Focus`, `Hover`, `LayoutRect`, `Error`, `Unmounted`.
  - An NDJSON stdio dispatcher (`dispatch_ndjson_line`).
  - `HeadlessEmbed`, a GPU-free runtime with `click_node` / `node_rect`.
  - Limits: six node kinds (Box, Row, Col, Spacer, Text, TextInput). No Rune Kit components, motion props, images or shadows. No example uses it, and it's not a default workspace member. Experimental.

## Bark: how it connects them

- **Processes:** a Bun parent (`bark-shell`) runs all Effect UI trees. A Rust child (`bark-rune`) runs the Rune window and links a Swift dylib in-process for AppKit surfaces.
  - The channel is newline-delimited text over stdin/stdout: no sockets, no FFI between Bun and Rust.
  - Lifecycle: the parent closes stdin, and the Rust side quits at EOF. A supervisor maps SIGTERM/SIGINT and restarts after crashes, with limits.
- **Wire:** `word {json}` lines.
  - `patch {put: Item[], drop: id[], snapshot?}`, with `Item = {id, tag, text?, attrs: Record<string,string>, children: id[]}`. Every attribute is a string.
  - Native → TS: `event {...}`, `patch-lost`, and others.
  - **No version field.** The contract is held by code generation and golden fixtures: `contract-rune.ts` writes `contract.rs` and `wire_fixtures.txt`, which a Rust test decodes. `--check` runs in typecheck.
- **Host:** `Renderer.Host` over a TS mirror tree with integer ids.
  - Mutations mark nodes dirty, and `commit()` diffs each dirty node against what it last sent, then writes one patch. So it's incremental and batched per flush.
  - Rust keeps `HashMap<Id, Item>` and rebuilds the `El` tree from the root each commit, letting Rune's keyed retention keep it cheap.
  - It claims the `"html"` vocabulary and compiles styles in TS into flat attributes.
- **Events:** handlers stay in JS. Rust hit-tests and writes `event {id, kind, rect, mods}`. TS walks up to the innermost handler and dispatches.
  - Text fields: Rust owns a `TextEdit` and reports value + UTF-16 selection. An `Echoes` queue drops stale acknowledgements.
- **Recovery:** a malformed patch is logged to stderr. Native replies `patch-lost`, and TS resyncs with a full snapshot.
- **Logs:** stderr only. Every stdout write goes through one lock.
- **Headless:** an `offscreen` Cargo feature adds `--fixture` (read patch lines before the first frame), `--stream` and replay. With Rune `tooling` this gives `--snap`, `--tree` and `--script`. `flow.ts` drives real app flows through the bridge, with no native binary unless captures are requested.
- **Benchmarks:** `bench.ts` reports p50/p95/p99 against a 144 Hz budget across state changes, replay, paced stream and a visible mode. **No measured numbers are committed.** The "~46 states in under 2 s" figure **doesn't appear** in Bark, Rune or Effect UI. We treat it as an informal target only.
- **Generic (reusable concept):** the `Renderer.Host` dirty-set/commit diff, integer ids, handlers kept in TS, the patch + resync protocol, stdin-EOF lifecycle, golden-fixture contract, stdout lock, text-field echo handling, and the offscreen snap/tree/script harnesses.
- **Bark-specific (don't copy):** Swift/AppKit surfaces, Chromium/CEF, WebKit, custom wgpu shaders, the HTML style compiler, mods, and its `[patch.crates-io]` block, which is obsolete at Rune HEAD.

## Search for an existing adapter

`gh search` (2026-12-18) found no maintained Effect UI ↔ Rune adapter. The only `@effect/ui` + Rune code is Bark's application-specific host. `rune-embed` is the closest reusable piece, but it's Rust-only and has no Effect UI integration.

## Implications for Docket

See `docs/decisions/0003-*`, `0004-*` and later for the decisions taken from this research.
