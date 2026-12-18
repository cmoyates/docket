# 1. Defer Turborepo

Status: accepted (2026-12-18)

## Context

Turborepo adds task-graph orchestration and caching on top of Bun workspaces. Docket currently has one TypeScript package with no build step. Every TS tool it uses (tsgo, oxlint, oxfmt, Vitest, fallow) runs once over the whole repo in under a second warm. On the Rust side, cargo already caches incrementally.

## Decision

Don't adopt Turborepo yet. `just` is the single command interface. It calls Bun scripts and cargo directly.

## Revisit when

- packages gain build or codegen steps that depend on each other, or
- `just check` gets slow enough that per-package caching or `--affected` filtering would pay off.
