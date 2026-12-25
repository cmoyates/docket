# Handoff: V03 Rune + Effect UI proof of concept (paused 2026-12-18)

Branch `feat/rune-effect-ui-poc`, pushed, no PR yet. **Never merge automatically**: open a PR at the end and stop.

Read these first:

- `docs/research/rune-effect-ui.md`: upstream findings and pinned revisions.
- `docs/decisions/0003-effect-ui-rune-bridge-architecture.md`: the bridge architecture (status: proposed, one open issue).

## The brief, condensed

Prove that Effect UI (TypeScript, MVU state) can drive Rune (native Rust rendering) through an explicit adapter, using TDD in vertical slices.

### Architecture

- **Ownership:** TS/Effect owns behaviour; Effect UI owns state; Rune owns rendering; Rust owns platform work.
- **Transport:**
  - A long-lived Bun process plus a Rust child, talking over versioned typed NDJSON on stdio.
  - No webview, Electron, React, Tauri, HTML or HTTP.
  - No FFI or shared memory without evidence.

### Slices

- **V03.1:** native window, text/layout, resize, clean exit, headless path.
- **V03.2:** Effect UI model, messages, update and view. Counter, toggle, text input and controlled async, tested without the native app.
- **V03.3:** the bridge. Packages:
  - `packages/rune-adapter` (TS `Renderer.Host`);
  - `crates/rune-bridge` (protocol, no Rune dependency);
  - `crates/desktop-host` (Rune).

  It must prove:
  - TS state change → window updates;
  - native input → model updates;
  - element identity is stable;
  - text input keeps focus and selection;
  - no needless rebuilds;
  - malformed messages are handled;
  - either process exiting cleans up the other, with no leaked children;
  - logging can't corrupt IPC (stdout is protocol only, logs go to stderr).

- **V03.4:** versioned contract. Effect Schema in TS, serde in Rust, golden cross-language fixtures. Cover:
  - round trips;
  - unknown variants, missing fields and invalid payloads;
  - Unicode, large text and empty collections;
  - repeated updates and rapid sequences;
  - unsupported versions.

  Add property tests (fast-check, proptest).

- **V03.5:** decision inbox demo with synthetic data:
  - list and selected item;
  - title, description, repo, priority;
  - evidence and alternatives;
  - custom response, resolve/defer;
  - outstanding count and auto-advance;
  - keyboard navigation;
  - light and dark themes.

### Test layers

| Layer | What it tests                                             | Where                             |
| ----- | --------------------------------------------------------- | --------------------------------- |
| A     | pure state                                                | —                                 |
| B     | Effect UI Play/Scene                                      | —                                 |
| C     | adapter (tree, patches, simulated input, contract)        | —                                 |
| D     | native headless render (PNG, tree, geometry, hit-testing) | `HeadlessEmbed` / `rune::Runtime` |
| E     | full native integration                                   | —                                 |

- Document what each layer proves and what it doesn't, in `docs/testing.md`.
- Build at least 50 deterministic fixtures from composable builders, shared across layers.

### Benchmarks

- Measure each layer separately:
  - at 1, 10, 50 and 100 states;
  - cold and warm;
  - debug and release;
  - sequential and concurrent;
  - full tree vs patch;
  - with and without PNG.
- Record machine details and percentiles.
- Targets:
  - 100 scenarios < 2 s;
  - 1000 transitions < 100 ms;
  - 50 offscreen states < 2 s;
  - interaction < 16 ms.
- Report misses honestly.

### Tooling

- **just recipes:** `dev`, `dev-ui`, `test-ui`, `test-bridge`, `test-native`, `test-visual`, `bench-ui`, `capture-ui <fixture>`, `inspect-ui <fixture>`. Output must be machine-readable, and the recipes must not steal focus.
- **CI:** keep Linux; add a macOS job only for the native crate.

### Documents

- `docs/testing.md` updates.
- More ADRs.
- `docs/benchmarks/ui-baseline.md`.
- A standalone completion report: 13 sections plus a GO / GO WITH CAVEATS / NO-GO verdict.

## Done

| Commit    | What                                                                                                                                                                                  |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `e37f4ae` | V03.2 logic: `apps/desktop/src/playground/Playground.ts` (counter, toggle, name, async greeting via `Command.Service`), 6 Story tests                                                 |
| `4e47f01` | Lint fixes (`_tag` allowed in oxlint)                                                                                                                                                 |
| `70cf0a6` | V03.1: `crates/desktop-host` Rune window (`src/hello.rs`, `src/main.rs`), headless layout+resize tests, research doc. Rune pinned in root `Cargo.toml`; narrow `deny.toml` exceptions |
| `f3390b0` | `rune-embed` spike (`tests/embed_spike.rs`), ADR 0003 (proposed)                                                                                                                      |

Verified:

- Rune `5ddf099` builds on Rust 1.100.1 with lean features. A cold build takes about 75 s.
- `target/debug/docket-desktop-host --snap out.png --tree out.json --size 640x400` renders a correct PNG without opening a window.
- The real window opens.
- SIGTERM exits the process.
- `just check` is green.

## Blocker: `rune-embed` bug (see ADR 0003 "Open issue")

- **Cause:** at the pinned revision, `rune-embed/src/view.rs` `build_node` memoizes each subtree that has no text inputs under `id.memo_key()` (`embed:m:N`). `rune::memo` re-keys the root element with the memo key, so `embed:N` disappears.
- **What breaks:** press, focus, hover, `WantRects` and `node_rect` on those nodes.
- **Evidence:** upstream's own `cargo test -p rune-embed --lib host_tests` fails 4 of 8. The two older revisions tried fail the same way.
- **Candidate fix (untested; the disk filled):** in `view.rs`, `memo_with_hash(id.memo_key(), ...)` → `memo_with_hash(id.element_key(), ...)`.
- **Proven to work in `rune-embed`:**
  - JSON `replace_tree` and `patch`;
  - `set_text` without rebuilding siblings (`subtree_version` unchanged);
  - a controlled text input whose `set_value` + `ack_seq` echo keeps the caret mid-string.

## Next steps

1. **Decide the bridge.** Recommended: our own `El` builder in `desktop-host`, from a Docket tree store, as Bark does. Keep `rune-embed`'s op and prop names (`TreeOp`, `NodeProps` JSON) as the wire vocabulary.
   - This also unlocks Rune Kit and motion.
   - The alternative is to vendor `rune-embed` with the one-line fix (MIT, about 5k lines).
   - Then set ADR 0003 to accepted, with the decision recorded.
2. **Key forwarding.** `App::on_key_capture` takes a `fn` pointer, which can't capture a sender, so it needs a process-global sink such as a `OnceLock`.
3. **Prove clean exit in V03.3** with a spawned-child test: stdin EOF or `quit` gives exit 0 within a timeout. The SIGINT result in V03.1 was inconclusive.
4. **V03.2 remainder:** a view (`h.el(tag).prop(name, value)` with a custom vocabulary; see the OpenTUI vocabulary in `@effect/ui`) and Layer B Play/Scene tests.
5. **Map test layers to tooling:** layer → file suffix (`*.story.test.ts`, `*.play.test.ts`) → Vitest project → just recipe. Record it in `docs/testing.md`.
6. **Remaining work:** V03.3 → V03.4 → V03.5 → fixtures, benchmarks, recipes, macOS CI, completion report, PR.
7. **Still untested from the spike:**
   - `replace_tree` in a real window;
   - `--snap`/`--tree` through `rune_embed::build_app`;
   - a Linux GPU-free build.

## Gotchas

- `LEFTHOOK=0` is set in the agent environment, so hooks don't run. Run `just check` before every commit.
- The dcg hook blocks `rm`, heredocs containing `$(...)` or backticks, and `git restore`/`reset`. Use `/usr/bin/trash` for anything removable.
- Rune builds are large: `target/` grows to about 4.5 GB, and a Rune clone with its build reaches about 8 GB. Check free disk before cloning upstream.
- `@effect/ui` comes from a `pkg.pr.new` snapshot URL, which may expire. Its pin is in `apps/desktop/package.json`.
- The upstream clones were deleted. To re-clone: `anomalyco/rune` @ `5ddf099`, `Effect-TS/ui`, and `Makisuo/bark` @ `69514f4`.
