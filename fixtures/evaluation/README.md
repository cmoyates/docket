# Evaluation set

Small changes with a hand-written verdict: what a reviewer should be told, and nothing else. `crates/analysis/tests/evaluation.rs` runs a provider over all of them and scores it. `just evaluate` prints the report.

- `before` and `after` hold files as lists of lines.
- `expected` lists the findings that should be made: a category and one line that the evidence has to cover. An empty list means that the change is harmless, and any finding is a false alarm.
- A finding counts as correct if its category matches and some evidence of it covers the line.

Two cases are here because the current checks get them wrong: `guard-inlined` and `condition-inverted`.

**What the score is worth.** The cases are few, tiny, synthetic, and written by the author of the checks. The score shows that a change to the checks made something better or worse. It says nothing about how well Docket reviews real pull requests.
