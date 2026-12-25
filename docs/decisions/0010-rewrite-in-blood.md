# 10. Rewrite Docket in Blood

Status: accepted (2026-12-25). Supersedes the Blood half of [ADR 0009](0009-model-privacy-and-blood-isolation.md) and skips the evaluation gate in section 13 of the master plan.

## Decision

- Docket is rewritten in Blood, in `blood/`, one package per Rust crate. The owner decided this directly, without the isolated experiment and benchmark that the plan asked for first.
- The compiler is pinned to v0.0.23 in `blood/workspace.blood`. Blood promises no backward compatibility before 1.0, so an upgrade is its own change.
- The Rust version stays, unchanged, until the Blood version does everything it does. It is the reference: digests, finding identifiers and JSON must be identical, so stored reviews and decisions carry over.
- Each package lists the host access it may use. `domain` may use none.
- Until the switch, the Blood version runs only on synthetic repositories.

## Consequences

- Blood's authors say not to use it in production. Its ownership checker still accepts some unsafe programs, so "memory safe" is weaker than in Rust.
- Docket must not use Blood's cryptography or TLS to protect anything: they are unaudited. SHA-256 is used only to identify content.
- Rust's lints, coverage, `cargo deny` and `cargo audit` do not cover this code. `blood check`, `blood lint` and `blood test` do part of that work, and are not in CI yet.
