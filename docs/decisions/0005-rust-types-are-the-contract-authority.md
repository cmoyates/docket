# 5. Rust types are the contract authority

Status: accepted (2026-12-24)

## Context

The provider protocol crosses a process boundary between Rust and TypeScript. The plan asks for one canonical schema, not two hand-kept models. It suggests Effect Schema if Rust generation from it is reliable, or a neutral JSON Schema otherwise.

Rust is the side that must never be wrong: it validates untrusted provider output and owns the database.

## Decision

- The `serde` types in `crates/domain` (`protocol` and what it uses) are the authority.
- `schemars` derives a JSON Schema from them, committed under `packages/contracts/schema/`. A Rust test fails when the committed file is out of date.
- `packages/contracts` generates its Effect Schemas from that JSON Schema with Effect's own `SchemaRepresentation` and `Codegen`. A TypeScript test fails when the generated file is out of date.
- Shared fixtures in `fixtures/contract/` hold valid and invalid messages. Rust and TypeScript must agree on every one.
- **Strict decoding.** Unknown kinds, unknown fields and unknown enum values are errors. A peer must share the major version and have a minor version no newer than ours. The version is checked first, so a newer peer gets a version error.
- Provider messages have no way to express "a test ran" or "this is verified". Those facts can only come from Docket.

## Consequences

- The generated file repeats the envelope for every kind of event, so fallow's duplication check skips that one file. It is still type-checked, linted and checked for dead code. It also carries one oxlint suppression, because its patterns refuse control characters on purpose.
- Adding an optional field is a minor version bump, and an old reader refuses the new writer instead of guessing.
- Rules JSON Schema can't express (a range that ends before it starts, unresolved references) are enforced only in Rust. The fixtures mark them.
