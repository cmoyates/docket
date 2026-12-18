# Docket

A local-first, agent-powered semantic code review environment with interactive pull requests, evidence-based verification, and a human decision inbox.

## Naming conventions

| Item                | Name                                                    |
| ------------------- | ------------------------------------------------------- |
| Application         | Docket                                                  |
| Repository          | `docket`                                                |
| CLI                 | `docket`                                                |
| Bun workspace       | `docket`                                                |
| TypeScript packages | `@docket/*`                                             |
| Rust crates         | `docket-*` (directory under `crates/` drops the prefix) |
| Native host         | `docket-desktop-host`                                   |
| Local configuration | `docket.toml`                                           |
| Application data    | `~/.docket/`                                            |

## Agent skills

### Issue tracker

GitHub Issues on `cmoyates/docket` via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` + ADRs in `docs/decisions/`. See `docs/agents/domain.md`.
