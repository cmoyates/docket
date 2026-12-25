# 7. Generated surfaces are declarative data

Status: accepted (2026-12-24)

## Context

Docket shows panels that a model composed. Running model-written code in the UI process would hand an untrusted party the reviewer's machine.

## Decision

- A surface is a `SurfaceDocument`: a flat list of components referring to each other by ID, checked against a closed catalog in `crates/surfaces`. There is no code, markup, URL, style or expression in it.
- Validation enforces input bytes, component count, depth, text length, table size, a single root, no cycles, no orphans and exact props. Unknown components and props reject the whole document.
- A surface refers to findings and evidence only by ID, and only to those of its own run that Docket accepted. The renderer shows Docket's own record of severity, support and disposition, so a panel can't overstate them.
- Actions are a closed enum of navigation commands the host implements. None writes to a repository, runs a command or opens a URL.
- Every surface is labelled as agent-generated. A rejected one becomes an error panel, with the findings and the diff still available.
- Surfaces are immutable whole documents. Patches and an A2UI adapter are later work.
- `DependencyGraph` is not in the catalog: Rune's `node-graph` is an interactive studio widget we haven't assessed. A table covers the need.
