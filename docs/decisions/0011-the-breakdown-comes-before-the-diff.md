# 11. The breakdown comes before the diff

Status: accepted (2026-12-24)

## Context

The master plan puts the diff in the middle of the review screen and the semantic view beside it. That makes a reviewer read lines first and work out the meaning alone, which is what Docket is meant to save them from. The list of changed symbols existed only as a generated panel, after an analysis, behind a tab.

## Decision

- A review opens on the breakdown: what changed, grouped into interface, implementation, removed, added, moved, tests and everything else. Each item names the calls it gained and lost, and carries the findings about it.
- The diff is one step behind it. Opening an item, a file or a piece of evidence shows the lines, and `Esc` goes back. Selecting a finding or an item does not leave the breakdown.
- Docket makes the breakdown itself from syntax trees (ADR 0010), in `crates/workspace`. It needs no provider and no analysis, and no provider can change it.
- It must not hide anything, because the diff is no longer there to show it. Changed lines that belong to no listed symbol, files in other languages, binary files and files that only partly parse are items under "Everything else". A property test checks that every changed line is accounted for.
- It is read on a thread of its own, and isn't stored: the snapshot fixes its input.

## Consequences

- The breakdown is only as good as the syntax trees. For a language other than TypeScript, JavaScript and Rust it is a list of files, and it says so.
- It says how code differs and not what that means. The wording must not claim more: "no longer calls requireOwner", not "no longer checks the owner".
- At most 300 items are listed. The screen says how many are only in the diff.
- The panel that Docket's own checks compose repeats part of it. It can go once the panel has something else to show.
