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
- Every line has a size limit, enforced while reading, before any parsing.
- A versioned handshake comes first. Requests carry a run ID, and events carry a sequence number without gaps.
- The host supervises: a deadline for the handshake, for silence and for the whole run; cancel, then kill. A crash fails the run and never the app.
- The child gets a cleared environment and no database access. SQLite has one writer, in Rust (ADR 0008).

## Consequences

- The in-process mock provider and the sidecar feed the same `ProviderEvent` stream into the same validation, so the app works with no Bun installed.
