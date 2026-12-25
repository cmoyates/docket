# 9. Code leaves the machine only on request; Blood stays in a laboratory

Status: accepted (2026-12-24). The Blood half is superseded by [ADR 0012](0012-rewrite-in-blood.md), and what it says about remote providers by [ADR 0014](0014-local-first-with-models-of-choice.md). What a provider gets, and what is logged, still holds.

## Decision: model data

- The default provider is local and deterministic. Docket makes no network request in this version.
- A remote provider will need a per-repository consent that names the provider and shows what is sent, before anything is sent. That consent is not built, and neither is any remote provider.
- Any provider process, local or not, gets only the changed regions with their three lines of context. Binary files and files named like credential stores are withheld. Whitespace-only changes are shared, because they can change what code does, but last, so that they never take the space of other changes. Lines that look like secrets are replaced, and counted in the log. This is a safety net and not a guarantee: a pattern can miss a secret.
- A provider that says it sends code elsewhere is never given any. Both the kernel and the sidecar session refuse it.
- Logs and diagnostics carry IDs, counts, durations and error categories. They never carry source, diffs, paths, repository names, titles, notes or prompts.

## Decision: Blood

- Blood is a public pre-alpha with ownership-checker gaps it documents itself. It may only appear under `experiments/blood`, offline, on synthetic data, with no dependency from any Docket crate or package.
- It has not been started. The gate in section 13 of the master plan applies before any adoption.
