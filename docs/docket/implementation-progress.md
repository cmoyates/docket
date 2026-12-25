# Implementation progress

## The rewrite in Blood (2026-12-25)

Branch `feat/blood-rewrite`. Decisions: ADRs 0012 and 0013. Checked on one Mac (Apple silicon); CI runs every package but `desktop` on Linux, and `desktop` on macOS.

- **Ported:** every Rust crate, with the same digests, identifiers, JSON and database schema, and the whole interface: inbox, breakdown, diff, findings, panel, activity, comment preview, command palette. New is the decision queue on the left of every screen.
- **Used by hand in a real window,** on the demo only: an analysis, decisions, a note, the diff with a selection dragged over code, and a restart that kept the review.
- **Added since:** pull requests from GitHub, kept to be read offline; models of Anthropic and OpenAI, with a question before code is sent; a store of their answers; Blood's own SQLite. See ADR 0014. A ChatGPT plan can be used in place of an API key (ADR 0015). Signing in, keys, the model and opening a review are in the window too; **nobody has signed in with a real account yet**.
- **Tried on a Mac:** the Rust and the Blood version read each other's database. A change of 200 files and 20,000 lines opens in about a second, and an arrow key takes about 10 ms. The orchestrator with the mock provider gives its four findings in the window and leaves no process behind.
- **Tried with models:** pretend servers for each. The real Anthropic and OpenAI refused a made-up key, and Docket said so. **No real model has reviewed anything yet.**
- **Not done:** the cost of a review, right-click, selecting text outside the diff, following a change of the system's appearance, `bench-review`, packaging and signing.
- **Not verified:** a file of 10,000 lines in the window, VoiceOver, trackpad scrolling, resizing the window, and what lands on the clipboard.
- **Before the switch:** the points above, then the Rust version can go.

Everything below is about the Rust version.

## The Rust version (2026-12-24)

Where the master plan stands, from one unattended cloud session on 2026-12-24. **Every result here is from Linux** (x86-64, 4 cores, no GPU, no display). Nothing was run on a Mac.

Branch `claude/docket-master-plan`, draft PR #3 into `main`.

## Gates

| Gate                  | State            | What is behind it, and what is missing                                                                                                                             |
| --------------------- | ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| G0 — Compatibility    | **Partly met**   | Foundation green, Rune pinned, licences checked. Missing: a macOS build with the features now enabled                                                              |
| G1 — UI               | **Partly met**   | Every scene renders headless, and scripts lead from a finding to its lines. Missing: the window on a Mac                                                           |
| G2 — Offline core     | **Met**          | Fixture with fixed SHAs, anchors pinned to blobs, contract shared by Rust and TypeScript, SQLite store that survives restarts                                      |
| G3 — First demo       | **Met headless** | Mock analysis → finding → panel → decision → restart, offline, as a script against the real program. Missing: the same by hand on a Mac                            |
| G4 — Live AI          | **Partly met**   | Supervised Effect sidecar, bounded IPC, context selection, redaction. Missing here: any live provider, consent, cost tracking. The Blood version has the first two |
| G5 — Semantic quality | **Partly met**   | Symbol comparison, checks without a model, a labelled set. Missing: evidence of quality on real pull requests                                                      |
| G6 — Real PR          | **Not started**  | Excluded from this session                                                                                                                                         |
| G7 — Product          | **Partly met**   | Crash recovery, diagnostics, deletion, benchmark, accessibility audit. Missing: packaging, signing, and daily use on a Mac                                         |
| B — Blood lab         | **Not started**  |                                                                                                                                                                    |

## Commands and results

| Command                                           | Result                                                                                                                             |
| ------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `just check`                                      | Passes in 38 s warm. 131 Rust and 69 TypeScript tests, clippy with warnings denied, oxlint, both type checkers, dead code, secrets |
| `just audit` (its three commands, run one by one) | No known vulnerabilities; licences and sources allowed                                                                             |
| `just test-ui`                                    | Screens, view tree and program. Included in `just check`                                                                           |
| `just test-ipc`                                   | Both ends, and the Rust supervisor with the real orchestrator. Included in `just check`                                            |
| `just snapshot-ui`                                | 13 images and trees in `target/ui`                                                                                                 |
| `just evaluate`                                   | Precision 89% and recall 89%, each 8 of 9, with a 95% interval of 56% to 98%                                                       |
| `just build-orchestrator`                         | One 105 MB program. The app ran an analysis with it                                                                                |
| `just bench-review`                               | See below                                                                                                                          |

Not run: `just ci` as a whole, because of its coverage step. `just setup` was run in parts, with Node 24 from a preinstalled copy.

### Benchmark

Release build, headless. It covers Git, parsing, layout and input, and leaves out the GPU and the display. Milliseconds.

| Change                                | Open | First frame | Page down, p50 / p95 | Next finding, p95 | Analysis |
| ------------------------------------- | ---- | ----------- | -------------------- | ----------------- | -------- |
| 10 files, 400 changed lines           | 50   | 20          | 2.6 / 7.9            | 3.8               | 44       |
| 1 file of 10,000 lines, 4,000 changed | 61   | 30          | 8.2 / 10.6           | 4.5               | 289      |
| 200 files, 20,000 changed lines       | 124  | 31          | 11.1 / 15.2          | 6.9               | 840      |

One run each, so read them as orders of magnitude. A debug build is many times slower in Rune's layout.

## By phase

### Phase 0: audit and decisions

- **Done:** `current-state.md`, `product.md`, `rune-feasibility.md`, `threat-model.md`, `observability.md`, `protocol.md`, root `GLOSSARY.md`, ADRs 0004 to 0010.
- **Baseline before any change:** Rust green. TypeScript lint, types and tests failed, because `@effect/ui` comes from a host this session can't reach.
- **Found:** Rune builds on Linux as pinned, and draws without a GPU. The inherited feature list had left accessibility out.

### Phase 1: native interface

- **Works:** inbox, a breakdown of what changed as the first thing in a review, files, unified and split diff with syntax colours, findings with evidence, generated panel, activity, comment preview, light and dark, everything by keyboard. Try `just dev-desktop --demo`.
- **Artifacts:** `docs/docket/images/`, semantic trees in `crates/desktop-host/tests/snapshots/`.
- **Checked:** every screen passes Rune's accessibility audit, with one exception inside Rune Kit's text field. No scene has content that overflows its parent.

### Phase 2: contract, fixture, Git, store

- **Works:** renames, deletions, binary files, type changes, whitespace-only changes, unusual names and files without a final line break. A change can't hide itself with `.gitattributes`.
- **Contract:** Rust types → JSON Schema → Effect Schema, all generated, with 51 shared cases that both sides judge alike.
- **Store:** one writer, append-only history, migrations with a backup, damage confined to one review.

### Phase 3: the offline review

- **Works:** a streamed analysis that can be cancelled and can fail in five ways, each leaving a usable review; decisions, notes and an audit trail; analysis repeated without losing decisions; a force-push that blocks decisions until the new version is loaded.

### Phase 4: orchestrator, with the mock provider only

- **Works:** `just dev-desktop --demo --orchestrator packages/orchestrator/src/main.ts`. One process per run, a versioned greeting, limits on size and time, cancellation, retries before the first result, and a kill for a process that won't leave.
- **Privacy:** only changed regions are shared, credential files are withheld, lines that look like secrets are replaced, and a provider that sends code elsewhere is refused.
- **Not done in the Rust version:** live providers and a consent screen, which the Blood version has; cost tracking, contradiction signals between findings, OpenTelemetry export, trace spans across the process boundary. The run ID links the logs of both sides.

### Phase 5: beyond text

- **Works:** changed symbols in TypeScript, JavaScript and Rust; five checks that need no model, used for every repository except the demo; a "What changed" panel; the evaluation set.
- **Found by using it on this branch:** six false alarms about tests that were removed with their code. Fixed, and now a labelled case.
- **What the score is worth:** little beyond regression testing. The 21 cases are tiny, synthetic, and written by the author of the checks.
- **Not done:** callers in unchanged files, LSP, a reviewer override rate.

### Phase 7: reliability

- **Works:** a command palette, recovery after a crash, `--diagnostics`, deletion of a review with its history, a bounded log, the benchmark.
- **Not done:** packaging, signing and notarization, saved window state, automatic retention limits, contrast measurements.

## Deviations from the plan

| Deviation                                                                                        | Why                                                                      |
| ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| No OpenCode crate; Rune Kit's own diff view instead                                              | ADR 0004, `rune-feasibility.md`                                          |
| The app is `crates/desktop-host`, not `apps/desktop`, and has no separate `ui-rune` crate        | `CLAUDE.md` names the native host; one crate was enough                  |
| The Effect UI playground and the `rune-embed` spike are removed                                  | ADR 0004. They remain on `feat/rune-effect-ui-poc`                       |
| `docket-ipc` is a module of `crates/analysis`                                                    | The transport has one user                                               |
| No `setDisposition`, `prepareComment`, `openDiff`, `expandEvidence` or `copyReference` in panels | ADR 0007: a generated button must not decide. The rest wasn't needed yet |
| The breakdown is in the middle of the review screen, and the diff is behind it                   | ADR 0011                                                                 |
| No `DependencyGraph`                                                                             | ADR 0007                                                                 |
| `just check` gained no new gate, and CI installs Bun in the Rust job                             | The IPC test starts the real orchestrator                                |
| fallow's duplication check skips the generated contract file                                     | ADR 0005                                                                 |

## Not verified

- **Anything on macOS:** the build, the window, input methods, VoiceOver, menus, performance, memory.
- **Drawing with a GPU.** All images come from Rune's CPU painter.
- **Real pull requests**, apart from one run over this branch.
- **Each Git hardening flag by itself.** The set is there; only the attributes and revision cases have tests.

## Close the gates on a Mac

```sh
git fetch origin && git switch claude/docket-master-plan
just setup && just check                          # G0: note the time of the first build
just dev-desktop --demo                           # G1: a window opens
```

In the window, for G3: press `s`, wait for four findings, press `Return` (the diff marks lines 28 to 30 of `src/api/projects.ts`), `Esc` for the breakdown, `a`, `j`, `i`, then `3` for the panel. Quit, run `just dev-desktop`, press `Return`, and check that both decisions are there.

```sh
just dev-desktop --demo --orchestrator packages/orchestrator/src/main.ts     # G4, mock only
just bench-review                                                            # on battery and on power
just snapshot-ui && open target/ui                                           # drawn by Metal this time
```

Also turn on VoiceOver and move through a review with Tab. If a semantic snapshot differs on macOS, look at the difference before accepting it: the baselines were made on Linux.

## Next narrow step

The work goes on in the Blood version. There, sign in or add a key, and let a real model review a pull request.
