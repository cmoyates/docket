# Engineering foundation report (2026-12-18)

The engineering foundation is built and every local gate passes, including from a fresh clone of the branch. The work is on `chore/engineering-foundation` and is now pushed as PR #2. All four CI jobs (TypeScript, Rust, secret scan, dependency audit) passed on its first run.

## What's there

- **Rust:** toolchain pinned to 1.100.1, workspace-wide lints, rustfmt, nextest, cargo-deny, a Cargo workspace dependency table, and smoke tests (unit, proptest, insta snapshot, integration).
- **TypeScript:** a strict shared base tsconfig, ESM, plus one minimal package, `@docket/testing`. It holds a single helper, `propertyRuns`, so the tests have something real to check:
  - `*.test.ts` for unit tests.
  - `*.property.test.ts` for property tests.
  - `*.integration.test.ts` for integration tests.

  No other empty package was filled in.

- **Static analysis:** oxlint (type-aware), oxfmt and fallow. Fallow also covers duplication, complexity and import cycles.
- **Commands:** a `justfile` with every command from the brief, plus `test-property`, `test-integration`, `secrets` and `ci`. `just check` runs every offline gate; `just audit` is the only one that needs network.
- **Hygiene:** `.editorconfig`, `.gitattributes`, an expanded `.gitignore`, a lefthook pre-commit hook, and gitleaks.
- **CI:** `.github/workflows/ci.yml` with separate TypeScript, Rust, secret-scan and audit jobs on Linux. Permissions are read-only, every action is pinned to a commit SHA, caches are on, and superseded runs are cancelled.
- **Docs:**
  - `CLAUDE.md`: stack, workspace layout, commands, conventions, TDD, dependency rules.
  - `docs/testing.md`: the test tiers, plus the deferred fuzzing, mutation testing and benchmarks.
  - Two decision records in `docs/decisions/`: Turborepo deferred, and architecture boundary rules deferred.

  The Matt Pocock skills setup is unchanged.

## Versions

- **Runtimes:** Bun 1.4.5, Node 24, Rust 1.100.1.
- **TypeScript:** typescript 7.0.2, @effect/tsgo 0.78.0, effect 4.2.1, @types/bun 1.4.5.
- **Lint/format:** oxlint 1.98.0, oxlint-tsgolint 7.0.2009, oxfmt 0.83.0, fallow 3.59.0.
- **TS tests:** vitest 5.1.2, @vitest/coverage-v8 5.1.2, vite 8.4.4, @effect/vitest 4.2.1, fast-check 5.0.1.
- **Hooks:** lefthook 2.3.3.
- **Rust tools,** installed by `scripts/bootstrap-tools.sh` into a gitignored `.tools/` folder, not machine-wide: cargo-nextest 0.9.154, cargo-deny 0.22.3, cargo-audit 0.23.0, cargo-machete 0.10.1, cargo-llvm-cov 0.9.4, cargo-insta 1.49.0, just 1.58.0, cargo-binstall 1.30.0, gitleaks 8.30.1. Direct downloads are checked against pinned checksums.
- **Rust test crates:** proptest 1.12.0, insta 1.49.0.

## Decisions worth knowing

- **TypeScript is 7.0.2, not the latest 7.1.2.** @effect/tsgo 0.78.0 doesn't support 7.1.2, and that's what powers type-checking with Effect diagnostics. Bump typescript, @effect/tsgo and oxlint-tsgolint together once @effect/tsgo supports 7.1.2.
- **@effect/language-service isn't installed.** It only supports TypeScript 5/6; @effect/tsgo replaces it on TS 7.
- **Unsafe Rust is `deny`, not `forbid`.** With `forbid`, a future native-interop module could only opt out by dropping the shared lint config for its whole crate. With `deny`, the exception is a single module-level `#[expect(unsafe_code, reason = "...")]`, and every unsafe block must carry a `// SAFETY:` comment.
- **Clippy:** the `pedantic` group is on, with four noisy lints turned off. Nursery, restriction and cargo lints are picked individually.
  - `unwrap`, `expect`, `panic!`, `todo!`, `dbg!` and `println!` fail outside tests.
  - Suppressions must use `#[expect(..., reason)]`.
  - Lints are set to warn so half-written code still compiles during TDD; `just lint` and CI treat every warning as an error.
- **Lints from the namtao.com article that weren't adopted:**
  - the whole nursery group, which has false positives;
  - `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`, `string_slice`, `unreachable` — too noisy to deny across the codebase;
  - its nightly toolchain;
  - `tests_outside_test_module`, which wrongly flags integration test files.
- **Vitest runs on Node**, because coverage doesn't work under Bun.
- **Turborepo is deferred,** since nothing needs a build step yet. **Boundary rules are deferred** too; fallow can enforce them once the first real package split is decided.

## Validation

- Install, setup and every recipe passed: format check, lint, typecheck, all test tiers, dead code, secrets, audit, coverage, build and `doctor`.
- `just clean` wasn't run, because it contains `rm -rf`, which was blocked in the agent session. `just --dry-run clean` shows `cargo clean` followed by removing `coverage` and `.fallow`.
- Deliberate violations were added to prove each gate fires, then all removed:

| Gate            | Violation                                                       | Result           |
| --------------- | --------------------------------------------------------------- | ---------------- |
| oxlint          | floating promise, unsafe `as`, value import used only as a type | caught           |
| typecheck       | unchecked array index, un-yielded Effect                        | caught           |
| fallow          | unused export                                                   | caught           |
| oxfmt, rustfmt  | unformatted file                                                | caught           |
| Vitest          | failing test                                                    | caught           |
| clippy          | `unwrap`, `dbg!`, `todo!`, undocumented unsafe block            | caught           |
| cargo-machete   | unused dependency                                               | caught           |
| cargo-deny      | wildcard version                                                | caught           |
| pre-commit hook | fake token plus unformatted file                                | blocked, in 0.4s |

- **Bug found while wiring this up:** in fast-check 5, `fc.assert` returns a Promise. Without `await`, a failing property test still passes. The type-aware lint caught this and the tests now await it.
- **Helpers in integration tests:** `unwrap` and `expect` are only allowed inside `#[test]` functions and `#[cfg(test)]` modules, so a helper in a `tests/` file needs a `#[cfg(test)] mod support`. That's documented in `CLAUDE.md`.

## Timings

"Cold" means a fresh Rust build folder and no fallow or Vite caches. Warm is the best of two reruns.

| Command          | Cold | Warm  |
| ---------------- | ---- | ----- |
| `just lint`      | 2.9s | 0.25s |
| `just typecheck` | 2.5s | 0.29s |
| `just test-fast` | 4.5s | 0.59s |
| `just test-ts`   | 0.4s | 0.38s |
| `just test-rust` | 4.1s | 0.33s |
| `just check`     | 7.7s | 2.0s  |

In a completely fresh clone, `just setup` took 6.2s and the first `just check` took 20s.

## Things to know

- **The agent's commits never ran the pre-commit hook.** `LEFTHOOK=0` was set in the agent environment, so hooks were skipped. The hook was verified by running it manually with that turned off.
- **One test commit happened and was undone.** While testing the hook, a fake GitHub token (random, not a real credential) was accidentally committed. That commit was soft-reset right away; it was never pushed and isn't on any branch.
- **Changes outside the repo:**
  - Installed the Rust 1.100.1 toolchain. A failed first install left it broken, so that copy was moved to the Trash and reinstalled.
  - rustup updated itself to 1.29.4.
  - `bun add lefthook` ran lefthook's install script, which added a `prepare-commit-msg` hook. A clean reinstall removed it; only `pre-commit` is installed now.
- **CI passed on its first run.** The secret-scan and audit jobs install every pinned tool even though each needs only one or two; caching keeps that to a few seconds.
- **Fallow output is noisy for now.** It warns on every run about the 23 empty scaffold folders, until they get a `package.json`.
