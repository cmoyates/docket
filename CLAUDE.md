# Docket

A local-first, agent-powered semantic code review environment with interactive pull requests, evidence-based verification, and a human decision inbox.

Native desktop app: Rust (stable, edition 2024) with Rune and Rune Kit for the interface, SQLite for storage, and Effect v4 on Bun for provider orchestration. A rewrite in Blood is in `blood/` (ADRs 0012 and 0013); the Rust version is its reference and stays unchanged until the switch. Architecture decisions are in `docs/decisions/`; the plan is `docs/docket/master-plan.md`, and where it stands is `docs/docket/implementation-progress.md`.

## Workspace

- `crates/*`: Rust crates. Members are listed explicitly in the root `Cargo.toml`; add a crate there when it gets real code. Each crate sets `[lints] workspace = true`.
  - `domain` (types, rules, protocol) ← `evidence`, `git`, `surfaces` ← `store`, `analysis` ← `workspace` (lifecycle and screens, no Rune) ← `desktop-host` (Rune). Dependencies only point left. `fixtures` builds synthetic repositories.
- `packages/*`, `apps/*`: Bun workspace packages (`@docket/*`). ESM, source-only (`exports` point at `src/*.ts`, no build step). The root `tsconfig.json` type-checks every package; packages need no tsconfig of their own.
- Empty scaffold directories hold a `.gitkeep`. Don't populate them speculatively.
- Repo-local tool binaries live in `.tools/bin` (gitignored); the justfile puts them on `PATH`.

## Commands

`just` lists everything. Run `just setup` once (deps, pinned tools, git hooks), `just doctor` to diagnose.

| Loop                     | Command                                                                  |
| ------------------------ | ------------------------------------------------------------------------ |
| TDD inner loop           | `just test-fast` (unit tests only)                                       |
| Focused TS test          | `bunx vitest run <path>` or `bunx vitest --project unit`                 |
| Focused Rust test        | `cargo nextest run -p <crate> <filter>`                                  |
| Before handing work back | `just check` (fmt-check, lint, typecheck, all tests, dead-code, secrets) |
| Comprehensive            | `just ci` (check + build + coverage); `just audit` needs network         |
| Fix formatting           | `just fmt`                                                               |
| UI                       | `just test-ui`; `just snapshot-ui` draws every scene to `target/ui`      |
| Protocol changed         | `just update-contract`                                                   |

## Conventions

- **TDD.** Write a failing test first, make it pass, refactor. Every behaviour change ships with tests.
- **Test tiers** are encoded in names so each runs alone (`just test-property`, `just test-integration`):
  - TS: `*.test.ts` unit, `*.property.test.ts` property (fast-check, `@effect/vitest`), `*.integration.test.ts` integration, co-located in `src/` or in a package `test/` dir.
  - Rust: `#[cfg(test)] mod tests` unit, `prop_*` proptest functions, `tests/*.rs` integration; `insta` for snapshots (`cargo insta review`). `unwrap`/`expect` are allowed in `#[test]` fns and `#[cfg(test)]` modules only, so put integration-test helpers in a `#[cfg(test)] mod support`.
  - Property iterations: `DOCKET_PROPERTY_RUNS` (TS), `PROPTEST_CASES` (Rust).
  - UI and contract tests, and future tiers (benchmarks, fuzz, mutation): `docs/testing.md`.
- **Formatting** is owned by oxfmt (TS/JSON/MD/YAML/TOML) and rustfmt. Never hand-format.
- **Linting:** oxlint (type-aware) and clippy are configured in `.oxlintrc.json` and `[workspace.lints]` in `Cargo.toml`. Fix the code; don't weaken the config. A justified Rust suppression is `#[expect(lint, reason = "...")]`, never `#[allow]`. Unsafe code is denied; an FFI exception is a module-level `#[expect(unsafe_code, reason = "...")]` with a `// SAFETY:` comment per block.
- **No panics in production Rust:** `unwrap`/`expect`/`panic!`/`todo!`/`dbg!`/`println!` are lint errors outside tests.
- **Dead code** is an error (fallow for TS, cargo-machete for Rust). Delete rather than comment out.
- **Pre-commit** (lefthook) only checks staged files: formatting, oxlint, rustfmt, gitleaks. Don't bypass it with `--no-verify`.

## Dependencies

- Add with `bun add --exact` / `cargo add`. Exact versions; lockfiles are committed.
- Rust versions shared across crates go in `[workspace.dependencies]`.
- Each new dependency needs a reason a few lines of our own code can't cover. Prefer what's already in the tree. It must pass `just audit` (licenses in `deny.toml`).
- Tool versions are pinned in `package.json`, `rust-toolchain.toml` and `scripts/bootstrap-tools.sh`. Bump them deliberately, in their own commit.
- TypeScript is pinned to the newest 7.x that `@effect/tsgo` supports. Bump both together, along with `oxlint-tsgolint` (its version encodes the TS version).

## Naming conventions

| Item                | Name                                                    |
| ------------------- | ------------------------------------------------------- |
| Application         | Docket                                                  |
| Repository          | `docket`                                                |
| CLI                 | `docket`                                                |
| Bun workspace       | `docket`                                                |
| TypeScript packages | `@docket/*`                                             |
| Rust crates         | `docket-*` (directory under `crates/` drops the prefix) |
| Native host         | `docket-desktop-host`                                   |
| Local configuration | `docket.toml`                                           |
| Application data    | `~/.docket/`                                            |

## Agent skills

### Issue tracker

GitHub Issues on `cmoyates/docket` via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` + ADRs in `docs/decisions/`. See `docs/agents/domain.md`.
