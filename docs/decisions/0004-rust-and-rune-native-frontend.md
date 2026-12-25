# 4. Rust and Rune are the native frontend

Status: accepted (2026-12-24), for the Rust version only. [ADR 0013](0013-blood-ui-replaces-rune.md) replaces it for the Blood version. Supersedes [ADR 0003](0003-effect-ui-rune-bridge-architecture.md).

## Context

ADR 0003 kept UI state in Effect UI (TypeScript) and drove Rune through a process bridge. The master plan (`docs/docket/master-plan.md`) drops that: no Effect UI inside Rune, and no generic renderer bridge. The proof of concept also showed the cost: `rune-embed` loses element keys at our pin, exposes six node kinds, and can't reach Rune Kit.

## Decision

- The desktop app is Rust, using Rune directly. UI state lives in Rust, in the Rune-free `docket-workspace` crate; `docket-desktop-host` only maps it to elements.
- Rune stays pinned at `5ddf09951a2c828fb33f9e4dab145f8a708a73ad`.
- **Diff view:** use `rune-kit-core`'s `DiffView`, from the same repository and revision. It's MIT, virtualised, and has unified and split modes, line selection and annotations. It is wrapped in one Docket module, and its types don't leave the host crate.
- **OpenCode crates:** none adopted. See `docs/docket/rune-feasibility.md`.
- **Effect UI playground (`apps/desktop`): removed.** It has no role in the new direction, and its dependency came from a `pkg.pr.new` snapshot URL that isn't installable everywhere: this session's network refuses that host, which broke `bun install`, lint, typecheck and tests. Effect 4.2 ships `effect/ui`, so a future web client wouldn't start from that snapshot anyway.
- **`rune-embed` spike: removed.** Nothing uses `rune-embed` now. The spike and its findings stay in the history of `feat/rune-effect-ui-poc` and in ADR 0003.
- **Kept from the proof of concept:** the Rune pin and feature set, the headless test approach, and the `deny.toml` exceptions.

## Consequences

- TypeScript is a service layer only (ADR 0006). It never owns application state.
- `apps/desktop` in the plan's proposed tree is `crates/desktop-host` here, keeping the name `CLAUDE.md` gives the native host.
- A Rune bump can break the host crate, but not the domain, Git, store, surface or workspace crates.
