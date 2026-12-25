# Rune and OpenCode feasibility

Researched 2026-12-24. Rune was built and run; OpenCode was only read.

## Verdict

- **Adopt Rune** at the existing pin, `5ddf09951a2c828fb33f9e4dab145f8a708a73ad` (MIT).
- **Adopt `rune-kit-core`** from the same revision, for the diff view, controls and tokens.
- **Adopt no OpenCode crate.** `opencode-code-view` is a reference only.

## Rune at the pin

| Question               | Answer                                                                                              |
| ---------------------- | --------------------------------------------------------------------------------------------------- |
| Builds on Rust 1.100.1 | Yes, on Linux x86-64 here and on macOS in the proof of concept                                      |
| Headless images        | `--snap`, with a CPU painter when there is no GPU                                                   |
| Semantic tree          | `--tree`: elements, rectangles, styles, warnings, and the accessibility tree if the feature is on   |
| Scripts                | `--script`: taps and keys by element key, on a virtual clock                                        |
| In-process tests       | `App::headless_runtime`: layout, hit testing, focus and input without pixels                        |
| Diff view              | `rune_kit_core::diff::DiffView`: virtualised, unified and split, line marks, annotations, expansion |
| Syntax colours         | `rune-highlights` (MIT and Apache-2.0), no tree-sitter                                              |
| Disk                   | `target/` is about 3.6 GB for one debug build with tests                                            |

A click on something scrolled out of view is an error in a script, not a silent miss. That caught a real usability problem: the decision buttons were below the fold.

## OpenCode crates

At `anomalyco/opencode` `dev`, `1df3dca34ca83a4894fb6c1bf90c84ebbb2cf3ac`. All are MIT, version 0.0.x.

| Crate                | What it is                                      | Lines  | Packages it pulls in | Verdict                 |
| -------------------- | ----------------------------------------------- | ------ | -------------------- | ----------------------- |
| `opencode-code-view` | Code and diff views on top of `rune-kit`'s diff | 16,768 | 227                  | Not adopted             |
| `rune-parts`         | Renderer for agent-written outlines             | 1,334  | 84                   | Not adopted; idea noted |
| `opencode-ui`        | OpenCode's look                                 | 22,193 | 201                  | Not adopted             |
| `opencode-kit`       | Client for OpenCode's server                    | 69,577 | 147                  | Not adopted             |
| `opencode-runtime`   | OpenCode session state machines                 | 18,431 | 186                  | Not adopted             |

Why not `opencode-code-view`:

- It is itself a layer over the `rune-kit` diff view that Docket can use directly.
- It depends on `opencode-kit`, which brings HTTP and WebSocket clients, and it loads diffs from an OpenCode server.
- OpenCode pins a Rune revision 1,298 commits after ours. Two Rune copies have incompatible element types, so adopting it means following OpenCode's pin.
- `deny.toml` allows Git dependencies from the Rune repository only.

The package counts are upper bounds from the lockfile, not a resolved build.

## If Rune fails us

`docket-workspace` holds all behaviour without Rune, and `crates/desktop-host/src/diff.rs` is the only file that knows the diff view. `rune-headless` offers the same diff model without styling, as a first fallback.
