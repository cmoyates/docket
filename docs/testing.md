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

There are no coverage thresholds yet. Add them once there is meaningful code to measure.

## Deferred

Each gets its own `just` recipe and CI job when introduced.

- **Headless UI tests.** For Effect UI components, once Effect UI is adopted. Expected suffix: `*.ui.test.ts`.
- **Native rendering tests.** For Rune / the desktop host, probably in `crates/native-testing`. They need macOS runners, so keep them out of the Linux CI jobs.
- **Benchmarks.** Criterion or divan for Rust hot paths, Vitest `bench` for TS. Add them when there is a performance budget to defend. They don't belong in `just check`.
- **Fuzzing (`cargo-fuzz`).** For parsers and decoders that take untrusted input (diffs, review specs, agent output). Needs nightly, so keep it in a separate toolchain-pinned job.
- **Mutation testing (`cargo-mutants`, StrykerJS).** Periodic or targeted runs to audit test-suite strength on core logic. Too slow for every commit. Fallow also has an opt-in mutation mode worth comparing against StrykerJS.
