# Current state (audit, 2026-12-24)

What the repository held before the master plan was started, measured in the Linux cloud session that started it. For progress since, see `implementation-progress.md`.

## Branches

- `main` holds the engineering foundation. PR #1 and PR #2 are closed, and their commits are in `main` (`ba4e123` merges #2).
- `feat/rune-effect-ui-poc` is the paused V03 proof of concept. `feat/docket-master-plan` adds the plan on top of it. Neither is merged.
- The work described here is on `claude/docket-master-plan`, which starts from `feat/docket-master-plan` at `d5363d1`.
- There were no GitHub issues.

## Baseline at `d5363d1`

| Gate                                     | Result on Linux                                           |
| ---------------------------------------- | --------------------------------------------------------- |
| `cargo check --workspace --all-targets`  | passes, 1 min 37 s cold                                   |
| `cargo nextest run --workspace`          | 7 passed, 1 skipped (the documented `rune-embed` bug)     |
| `cargo clippy … -D warnings`             | passes                                                    |
| `cargo fmt --check`, `cargo machete`     | pass                                                      |
| `bun run fmt:check`, `bun run dead-code` | pass                                                      |
| `bun run lint`, `typecheck`, `test`      | **fail**: `@effect/ui` could not be installed (see below) |

`@effect/ui` was pinned to a `pkg.pr.new` URL, and this session's network refuses that host. Everything that imports it fails. No other TypeScript test failed. ADR 0004 removes the package that needed it.

## Toolchain

- Rust 1.100.1, Bun 1.4.5, Node 24, TypeScript 7.0.2, Effect 4.2.1. Rune's own pin is Rust 1.99.1, so there is no conflict.
- The git hooks run here (`LEFTHOOK` is unset). Every commit on the branch went through them.

## Findings about Rune on Linux

- The pinned Rune builds on Linux as it is. `metal-backend` is gated by target inside Rune, so it needs no target-specific feature list.
- `--snap` works without a GPU: Rune reports "falling back to CpuPainter" and draws the frame.
- The feature list from the proof of concept left out `accessibility`, so the app had **no accessibility tree** on any platform. That is fixed.

## Empty scaffold folders

About 30 folders hold only a `.gitkeep`, with names from an earlier design (`packages/decisions`, `crates/graph-engine`, …). They are untouched, except `crates/rune-bridge`, whose purpose ADR 0004 ended, and those that now hold code.
