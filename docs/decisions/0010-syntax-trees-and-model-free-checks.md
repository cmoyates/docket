# 10. Syntax trees, and checks that need no model

Status: accepted (2026-12-24)

## Context

Phase 5 of the plan asks for changed symbols and for evidence from deterministic tools. The mock provider only knows the demo, so any other repository would get no analysis at all until a model is connected.

## Decision

- `crates/semantic` parses changed files with tree-sitter: TypeScript, JavaScript and Rust. It compares symbols by their tokens, so changes to layout and comments don't count, and it recognises moves and renames of unchanged code.
- `ChecksProvider` turns a few patterns into findings: a guard call that is gone, a removed test, an ignored error, a call to something removed, and comments that instruct review tools. It is an ordinary provider: its output goes through the same protocol, evidence check and panel catalog as a model's.
- It is the default outside the demo. It works offline.
- It resolves no names and knows no types. Its confidence values are low constants, its wording says what it can't know, and it looks at changed files only.
- `fixtures/evaluation` holds labelled changes, harmless ones included. The score is a reviewed snapshot, so a change to the checks shows what it gains and loses.

## Consequences

- tree-sitter brings C code into the build: three generated parsers and the runtime, all MIT. SQLite already needed a C compiler.
- Callers in unchanged files are not found. That needs a repository-wide index and evidence for files outside the change, which the snapshot's manifest doesn't cover yet.
- LSP is left for when these limits hurt.
