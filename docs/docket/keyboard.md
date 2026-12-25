# Keyboard

## Command palette

`⌘K` (in the Rust version `Ctrl+K` outside macOS) opens and closes the command palette, also from a text field. It lists what can be done on the current screen, with the shortcut for each command, and the findings, changes and files of the review or the reviews in the inbox.

- Type to search. Every word has to match. Beginnings of words work too: `anag` finds "Analyze again".
- `↑` / `↓` select, `Return` runs, `Esc` closes. The Rust version then puts the cursor back where it was.
- Deleting a review from the palette still asks first.

## Opening reviews and settings (Blood version)

`⌘O` opens a pull request or a branch. `⌘,` opens the settings: who reviews, and light or dark. `Esc` closes either.

## Breakdown and diff

A review opens on the breakdown of what changed. `↑` / `↓` move through it, `Return` shows the code of what is selected, and `Esc` or `b` goes back to the breakdown.

## Shortcuts

Single keys, active unless a text field has focus or the palette, the settings or the opener is open. Tab and Shift+Tab move through every control, and Return or Space activates one.

| Key                  | In the inbox                           | In a review                                                                                |
| -------------------- | -------------------------------------- | ------------------------------------------------------------------------------------------ |
| `j` / `k`            | Next, previous review (also `↓` / `↑`) | Next, previous finding                                                                     |
| `J` / `K`            |                                        | Open the next, previous review                                                             |
| `q`                  | Show or hide the decision queue        | Show or hide the decision queue                                                            |
| `x`                  | Delete the review, after asking        |                                                                                            |
| `Return`             | Open the review                        | Show the code of the selected change or finding. In the diff: the finding's first evidence |
| `b`                  |                                        | Show the breakdown                                                                         |
| `d`                  | Open the demo review                   |                                                                                            |
| `a` / `r` / `i`      |                                        | Accept, reject, investigate the finding                                                    |
| `u`                  |                                        | Take the judgement back                                                                    |
| `n`                  |                                        | Write a note. One that was begun waits at its finding (Blood version)                      |
| `y`                  |                                        | Copy the finding as text (Blood version)                                                   |
| `⌘C`                 |                                        | Copy the code selected in the diff, while the diff is on screen (Blood version)            |
| `c`                  |                                        | Preview a comment, or close the preview                                                    |
| `s`                  |                                        | Start an analysis                                                                          |
| `1` – `4`            |                                        | Summary, Findings, Panel, Activity                                                         |
| `[` / `]`            |                                        | Previous, next file, in the diff                                                           |
| `v`                  |                                        | Unified or split, in the diff                                                              |
| `↑` / `↓`, Page keys |                                        | Move through the breakdown or the diff                                                     |
| `Esc`                |                                        | Close the preview, or go back: diff, breakdown, inbox                                      |
