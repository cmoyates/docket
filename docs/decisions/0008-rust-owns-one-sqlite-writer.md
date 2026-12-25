# 8. Rust owns one SQLite writer

Status: accepted (2026-12-24). The Blood version ([ADR 0012](0012-rewrite-in-blood.md)) keeps every rule here, in `blood/store`, with the same SQLite and the same schema.

## Decision

- `crates/store` is the only code that opens the database, through `rusqlite` with a bundled SQLite, so behaviour doesn't depend on the system's version.
- The connection takes an exclusive lock for its lifetime. A second Docket gets a clear "already in use" error instead of a second writer.
- Every state change and its audit event commit in one transaction.
- Snapshots, evidence, findings, surfaces, decisions and audit events are append-only, enforced by triggers. A finding's disposition is computed from its decisions.
- Migrations are numbered, run in a transaction, and back the file up first. A database from a newer Docket is refused, not modified.
- Tokens are never stored. The database does hold paths, titles and evidence digests of private repositories, so its directory is created with owner-only permissions. Source text is not stored: it is read from Git by blob ID.

## Consequences

- Writes happen on the UI thread for now. They are single small transactions. Move them to a worker if measurements on the Mac say so.
- If the repository is deleted or its objects are pruned, a stored review can still show its findings and decisions, but not the source.
