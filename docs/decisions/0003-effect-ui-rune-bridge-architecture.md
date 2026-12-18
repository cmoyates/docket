# 3. Effect UI ↔ Rune bridge architecture

Status: proposed (2026-12-18). The `rune-embed` choice is blocked by an upstream bug; see "Open issue" below. This is a proof-of-concept decision; revisit it before production UI work. Research is in `docs/research/rune-effect-ui.md`.

## Context

Docket's behaviour lives in TypeScript/Effect, with UI state in Effect UI. Native rendering and layout are Rune's job, and platform concerns belong to Rust. We need an explicit, testable adapter between them. Bark proves the general shape (a Bun process plus a Rust child over stdio). Rune has since gained `rune-embed`, its own retained-tree embedding API for outside runtimes, which didn't exist at Bark's pinned Rune revision.

## Decision

- **Two processes, NDJSON over stdin/stdout.**
  - A long-lived Bun process owns the Effect runtime and every Effect UI tree.
  - It spawns `docket-desktop-host` (Rust, Rune) as a child.
  - No sockets, FFI, shared memory, webview or HTTP.
  - stdout carries protocol lines only. Logs go to stderr.
- **`rune-embed` is the native tree.** The host drives `rune_embed::build_app` / `HeadlessEmbed`: flat numeric node ids, incremental `TreeOp`s, controlled text inputs with `seq`/`ack_seq` echo suppression, events, and layout rects. We don't write our own retained tree or `El` builder.
- **Protocol ownership is split by layer.**
  - The **envelope** belongs to Docket and is versioned:
    - `hello`/`ready` handshake with a protocol version;
    - `patch` with a sequence number;
    - `quit`;
    - `event`;
    - `error` with codes.
  - The **op payload** inside `patch` is `rune-embed`'s JSON `TreeOp` format, so `rune-embed` is the single Rust parser for it.
  - TypeScript models both with Effect Schema (`packages/rune-adapter`). Golden fixture lines generated from those Schemas are decoded by Rust tests. That catches drift without a second hand-written model.
- **Package boundaries.**
  - `packages/rune-adapter` (TS):
    - protocol Schemas;
    - an Effect UI `Renderer.Host` that turns renderer mutations into ops, batched into one patch per `commit()`;
    - typed view helpers;
    - the Bun child-process transport.
  - `apps/desktop` (TS): the Effect UI application, its fixtures and its entry point.
  - `crates/rune-bridge` (Rust, **no Rune dependency**): envelope decoding/encoding, version negotiation, error codes, line limits. Pure and Linux-testable.
  - `crates/desktop-host` (Rust, Rune): the stdio loop, applying ops to `rune-embed`, the key capture hook, headless capture/inspect modes.
- **Views** use `h.el(tag).prop(name, value)` with structured props, through typed helpers in `rune-adapter`. There's no HTML vocabulary and no style compiler.
- **Keyboard:** `rune-embed` reports no key events. The host installs `App::on_key_capture` and forwards keys as a Docket `key` event; it takes arrow keys only when no text field has focus.
- **Lifecycle:**
  - EOF on the host's stdin, or a `quit` message, ends the host.
  - The host's exit or stdout EOF ends the TS side's scope.
  - The TS side kills the child when its scope closes.

## Consequences

- Rune Kit components and motion props aren't reachable through `rune-embed`'s six node kinds (box, row, col, spacer, text, text_input). The PoC is built from those primitives. Native animation, Rune Kit widgets and images need either upstream `rune-embed` growth or a Docket-specific `El` builder in `desktop-host`. Revisit this when the product UI needs them.
- `rune-embed` is about a week old and experimental. It's pinned to one Rune revision, and an upgrade must rerun the contract fixtures.
- The Rust envelope parser is hand-written with `serde`. Only the op payload is shared with `rune-embed`.

## Open issue: `rune-embed` loses element keys at the pinned rev

At Rune `5ddf099`, `rune-embed`'s view memoizes every subtree that has no text input under `NodeId::memo_key()` (`embed:m:<id>`). `rune::memo` re-keys the root element with the memo key, so the element key `embed:<id>` disappears. Press, focus, hover, `WantRects` and `node_rect` then fail for those nodes.

- Upstream's own `rune-embed` host tests fail 4 of 8 at `5ddf099`, and also at `e8b1d8b0a^` and `356ed98e7^`. No newer commit fixes it as of 2026-12-18.
- `tests/embed_spike.rs` reproduces the bug (the ignored click test). The text-input caret and no-rebuild spikes pass.
- A candidate one-line fix is to memoize under `element_key()`. It is untested, because the build ran out of disk.

Options:

1. Vendor `rune-embed` with the fix.
2. Build our own `El` from our own tree in `desktop-host`, as Bark does, keeping `rune-embed`'s op and prop names as the wire vocabulary. This also opens Rune Kit and motion.

Option 2 is preferred. The decision is pending.
