# Testing strategy

Tiers in use today, and the tiers deferred until there is real code to point them at.

## In use

| Tier        | TypeScript                             | Rust                                       | Runs in                 |
| ----------- | -------------------------------------- | ------------------------------------------ | ----------------------- |
| Unit        | `*.test.ts` (Vitest, `@effect/vitest`) | `#[cfg(test)] mod tests` (nextest)         | `just test-fast`        |
| Property    | `*.property.test.ts` (fast-check)      | `prop_*` functions (proptest)              | `just test-property`    |
| Integration | `*.integration.test.ts`                | `crates/*/tests/*.rs`                      | `just test-integration` |
| Snapshot    | (Vitest `toMatchSnapshot` when needed) | `insta`                                    | with unit tests         |
| Coverage    | `@vitest/coverage-v8` → `coverage/ts`  | `cargo llvm-cov nextest` → `coverage/rust` | `just coverage`         |

### UI tests

`just test-ui` runs three layers. None opens a window, and all run on Linux and in CI.

| Layer     | Where                                      | Proves                                                                                                             | Doesn't prove                                  |
| --------- | ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------- |
| Screens   | `crates/workspace/tests`                   | What is shown and what each command does, as plain data                                                            | That it is drawn                               |
| View tree | `crates/desktop-host/tests/review_flow.rs` | Layout, hit testing, focus, keys, names and roles, and Rune's accessibility audit, through Rune's headless runtime | Pixels                                         |
| Program   | `crates/desktop-host/tests/scenes.rs`      | The real binary draws every scene and follows a script (`--snap`, `--tree`, `--script`)                            | What it looks like, or that a Mac window opens |

- The semantic trees in `crates/desktop-host/tests/snapshots` are the reviewed baseline. Pixels are not compared: fonts and painters differ between machines. `just snapshot-ui` draws every scene to `target/ui` for a person to look at.
- `Runtime::frame` takes the time since the last frame, not the time since the start.

### Blood

`just test-blood` runs the tests of the Blood version (ADR 0012). They sit beside the code as `*_tests.blood`, and take a package or `-k TEXT` to run a part. A test that takes a `std.Tape` is a property test; add `--fuzz 30s` to search longer. The tests in `blood/desktop` press keys and click in a window that is never opened. CI runs all but those, because its image has no graphics library. `just snapshot-blood` draws every scene for a person to look at.

### Contract tests

Rust and TypeScript decode the same files in `fixtures/contract`, and each side fails if its generated schema is out of date. `just update-contract` regenerates both.

There are no coverage thresholds yet. Add them once there is meaningful code to measure.

## Deferred

Each gets its own `just` recipe and CI job when introduced.

- **Benchmarks.** Criterion or divan for Rust hot paths, Vitest `bench` for TS. Add them when there is a performance budget to defend. They don't belong in `just check`.
- **Fuzzing (`cargo-fuzz`).** For parsers and decoders that take untrusted input (diffs, review specs, agent output). Needs nightly, so keep it in a separate toolchain-pinned job.
- **Mutation testing (`cargo-mutants`, StrykerJS).** Periodic or targeted runs to audit test-suite strength on core logic. Too slow for every commit. Fallow also has an opt-in mutation mode worth comparing against StrykerJS.
