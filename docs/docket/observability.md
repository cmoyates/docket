# Observability

Local first. Docket writes a log on this machine and sends nothing anywhere. There is no telemetry, crash upload or OTLP export.

## The log

`~/.docket/docket.log`, one JSON object a line, written through `tracing` (in the Blood version by `blood/desktop/journal.blood`). Above 5 MB it is set aside as `docket.previous.log` at the next start, replacing the one before.

| Event                                                                            | When                                                                                |
| -------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `app.start`, `app.start-failed`                                                  | The program starts, or can't open its data                                          |
| `review.open`, `review.lock-inputs`, `review.head-moved`, `review.base-diverged` | The input of a review changes                                                       |
| `review.complete`, `review.reopen`, `review.delete`, `review.damaged`            | The review as a whole                                                               |
| `analysis.start`, `.complete`, `.fail`, `.cancel`, `.interrupt`                  | A run                                                                               |
| `evidence.reject`, `surface.reject`, `provider.violation`                        | Provider output that was refused, with the class of reason                          |
| `decision.commit`, `decision.note`, `comment.preview`                            | The reviewer acts                                                                   |
| `problem`                                                                        | Something the reviewer asked for failed. Its `reference` is the one shown on screen |

## What is never logged

Source text, diffs, file paths, repository names, titles, claims, notes, prompts, addresses and tokens. Log identifiers, counts, durations and error classes. `scenes::the_log_names_events_but_nothing_private` checks a whole review.

Error types used in logs must keep to that rule in their messages: `GitError`, `StoreError`, `WorkspaceError`, `DecodeError` and `ProtocolViolation` do. A failure of the database carries the database engine's own words. They can name Docket's tables and columns, never what is in them.

## The audit trail

Every change to a review also adds an event to the database, in the same transaction. The Activity tab shows it. It is the record of what happened; the log is for diagnosis.

## Not built yet

- Spans with durations around Git, the store and the view. The events are there, the timing is not.
- Export through OpenTelemetry. `tracing` is the seam for it, and it needs consent and a redaction review first.
