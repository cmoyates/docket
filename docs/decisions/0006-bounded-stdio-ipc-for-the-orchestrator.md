# 6. The Effect orchestrator is a supervised sidecar on bounded stdio

Status: accepted (2026-12-24)

## Context

Network-facing orchestration (providers, retries, cancellation) is Effect on Bun. The review core is Rust. They need a boundary.

| Option                                | For                                                     | Against                                            |
| ------------------------------------- | ------------------------------------------------------- | -------------------------------------------------- |
| Child process, NDJSON on stdio        | no port, dies with its parent, readable, easy to replay | one stream; text framing                           |
| Child process, length-prefixed frames | binary-safe                                             | harder to inspect; our payloads are JSON           |
| Local HTTP or socket                  | many clients                                            | a listener other local processes can reach         |
| FFI / embedded JS runtime             | no serialisation                                        | shares memory and crashes with the UI; unsafe code |

## Decision

- One child process, newline-delimited JSON on stdin and stdout. stderr is for logs only.
- Every line from the child has a size limit, enforced while reading, before any parsing. What Docket sends is bounded when it is made, and the child trusts it.
- **One process per run.** Nothing is left over from the last run, a crash reaches no other run, and "restart" is simply the next run. Start-up costs a fraction of a second.
- The child speaks first, with its protocol version and whether it sends code to another machine. Docket sends the request only if both are acceptable. Events carry a sequence number without gaps.
- The host supervises: a deadline for the greeting, for silence and for the whole run. To stop, it sends a cancellation, closes the pipe, waits two seconds and kills. A crash fails the run and never the app.
- The child leaves when its input ends, so it can't outlive a Docket that crashed.
- Retries with backoff are the orchestrator's job, and only until the first result has been passed on.
- The child gets `PATH`, `HOME` and `TMPDIR` and nothing else of the environment, and no database access. SQLite has one writer, in Rust (ADR 0008).

## Consequences

- The in-process mock provider and the sidecar feed the same `ProviderEvent` stream into the same validation, so the app works with no Bun installed.
