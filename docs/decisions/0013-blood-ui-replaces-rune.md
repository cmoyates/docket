# 13. Blood UI replaces Rune

Status: accepted (2026-12-25). Replaces [ADR 0004](0004-rust-and-rune-native-frontend.md) for the Blood version.

## Context

Docket is being rewritten in Blood ([ADR 0012](0012-rewrite-in-blood.md)). Rune is a Rust library with no C interface, so keeping it meant a Rust host and a bridge that carries every screen and event between two languages. ADR 0003 tried a bridge before, and ADR 0004 removed it.

## Decision

- The window is Blood UI, the `ui` package that ships with the compiler and is pinned with it.
- `blood/workspace` decides what is on screen, as plain data, and knows nothing about the window. `blood/desktop` draws that data and turns input into commands. That is the same split as between `docket-workspace` and `docket-desktop-host`.
- Docket has its own diff view, in `blood/desktop/diff*.blood`: unified and split, coloured, drawing only the rows in sight, with selecting and copying code.
- `desktop` doesn't ask for network access, so the program can't use it.

## Consequences

- Blood UI v0.0.23 has no right-click, and text outside the diff can't be selected. A finding has a Copy button, the `y` key and a palette command instead. Right-click should come with the next release.
- Docket reads the system's light or dark setting when it starts, and doesn't follow later changes.
- Translucent colours come out stronger than in Rune, because they blend in linear light. Tints are mixed into solid colours first (`Look.tint`).
- An idle window doesn't redraw, so its clock is old. Every command sets the time before it is recorded.
- On Linux the window needs a graphics library that the CI image lacks, so CI doesn't build `desktop`.
