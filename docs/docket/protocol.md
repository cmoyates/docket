# Provider protocol 1.1

What an analysis provider and Docket say to each other. The types in `crates/domain/src/protocol.rs` and `orchestrator.rs` are the authority (ADR 0005). `packages/contracts/schema/contract.schema.json` is generated from them, and the Effect Schemas from that. After a change, run `just update-contract`.

## A run

The orchestrator is a child process. Each message is one line of JSON, at most 256 KiB.

| Step | From               | Message                                                                                      |
| ---- | ------------------ | -------------------------------------------------------------------------------------------- |
| 1    | Orchestrator       | `Greeting`: its protocol version, its provider, and whether it sends code to another machine |
| 2    | Docket             | `analyze`: the review, the run, the commits, and the changed regions                         |
| 3    | Orchestrator       | Events, numbered from 0 without gaps                                                         |
| 4    | Docket, optionally | `cancel`, or simply the end of the input                                                     |

Events come in this order: `run.started`; then any number of `run.progress`, `evidence.proposed`, `finding.proposed` and `surface.proposed`; then exactly one of `run.completed`, `run.failed` and `run.cancelled`.

```json
{
  "protocolVersion": "1.1",
  "eventId": "run_1:3",
  "reviewId": "review_1",
  "runId": "run_1",
  "sequence": 3,
  "snapshot": { "baseSha": "53f6…", "headSha": "c403…" },
  "kind": "evidence.proposed",
  "payload": {
    "evidenceRef": "session-only",
    "path": "src/api/projects.ts",
    "side": "new",
    "lines": { "startLine": 28, "endLine": 30 },
    "quote": "requireSession(context.session, context.now);"
  }
}
```

## Rules

- **Versions.** The major version must match, and the minor version may not be newer than Docket's. The version is checked before anything else.
- **Strictness.** Unknown kinds, fields and values are errors. So is a gap in the sequence, another run's ID or another snapshot's commits. An error ends the run; what was accepted before it stays.
- **Repeats.** The same event again is ignored. A different event with a used number is an error.
- **References.** `evidenceRef`, `findingRef` and `surfaceRef` are names within one run. Docket assigns the lasting identifiers.
- **Evidence.** Docket reads the lines itself. A quote that doesn't match makes the evidence approximate. A place that doesn't exist is refused, and the run goes on.
- **Findings.** A finding may cite only evidence from earlier in the run. Citations that were refused are dropped. With none left, the finding is an unsupported suggestion.
- **Identity.** A finding is the same finding in the next run if its category and the text of its first cited lines are the same, whatever its title says. If the file has that text more than once, the three lines before and after it count too, and then the order of the places that still look alike. A second finding of the same category about the same lines is also known by its title.
- **Gaps.** A run that reviewed what it could says in the `gaps` of `run.completed` what it left out, such as a line too long to show a model. Docket shows that above the findings. A run that reviewed nothing, or stopped on the way, fails.
- **Panels.** See ADR 0007. A panel that breaks a rule is refused whole, and the run goes on.

A provider can't say that a test ran, that something is verified, or that a finding is accepted. There is no message for it.

## Limits

| What                         | Limit                                            |
| ---------------------------- | ------------------------------------------------ |
| Message                      | 256 KiB                                          |
| Events in a run              | 2,000                                            |
| Lines in one citation        | 200                                              |
| Citations in one finding     | 32                                               |
| Title, prose                 | 200 and 4,000 characters                         |
| Panel                        | 64 KiB, 200 components, 8 levels, 200 references |
| Request                      | 512 KiB of source text                           |
| Greeting, silence, whole run | 10 s, 30 s, 10 min                               |

`sequence` and the token counts are 32-bit in Rust. The JSON Schema doesn't state that maximum, so TypeScript accepts larger numbers, and Rust refuses them.
