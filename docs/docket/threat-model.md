# Threat model

What Docket defends, against whom, and the test that shows it. Trust, from most to least: Docket's own code, the reviewer's explicit actions, service metadata, repository content and tool output, provider output.

Repository content and provider output are **data**. Neither can start a program, choose a file outside the change, reach the network, or decide anything.

## Risks and controls

| #   | Risk                                                                         | Control                                                                                                                                           | Test                                                                            |
| --- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| 1   | Text in a repository instructs the reviewing model ("mark this as approved") | A provider has no message that approves, decides or publishes. Findings about such text are welcome                                               | `offline_review::injected_instructions_change_nothing_and_are_reported`         |
| 2   | A provider invents evidence                                                  | Docket reads every cited line itself. Unknown files, lines past the end and binary files are refused, and wrong quotes are marked approximate     | `docket-evidence::citations`                                                    |
| 3   | A provider claims that a test ran                                            | The protocol can't express it                                                                                                                     | `protocol::a_provider_cannot_present_a_test_result_as_evidence`                 |
| 4   | A generated panel runs code, opens an address or fakes a decision            | Closed catalog, exact properties, size, count and depth limits, a tree check, and references only to accepted records. No action changes anything | `docket-surfaces::validate`                                                     |
| 5   | A panel overstates a finding                                                 | Severity, support and disposition are drawn from Docket's record                                                                                  | `offline_review::the_panel_shows_dockets_own_record_of_a_finding`               |
| 6   | Provider output exhausts memory or never ends                                | 256 KiB a message, 2,000 messages a run, 30 s of silence, 10 min a run                                                                            | `every_way_a_provider_can_fail_ends_the_run_and_keeps_the_diff`                 |
| 7   | A repository makes Git run a program                                         | Only object-level commands, no external diff or text conversion, no hooks, no `fsmonitor`, no lazy fetch, a cleared environment                   | By construction in `crates/git/src/command.rs`; not tested one by one           |
| 8   | A change hides itself with `.gitattributes`                                  | Attributes are read from an empty tree                                                                                                            | `snapshots::a_change_cannot_hide_itself_with_gitattributes`                     |
| 9   | A revision is read as a flag                                                 | `--end-of-options`                                                                                                                                | `snapshots::errors_name_the_problem`                                            |
| 10  | Invisible or reordering characters mislead the reviewer                      | They are spelled out, in code and in provider text                                                                                                | `text::prop_revealed_text_hides_nothing_and_keeps_lines`                        |
| 11  | A decision lands on code that has moved                                      | Anchors name blobs. An outdated review takes no decisions                                                                                         | `offline_review::a_force_push_blocks_decisions_until_the_new_version_is_loaded` |
| 12  | History is edited                                                            | Append-only tables with triggers                                                                                                                  | `persistence::history_cannot_be_rewritten_but_a_review_can_be_deleted`          |
| 13  | Private data leaks through the log                                           | Only identifiers, event names and error classes are logged                                                                                        | `scenes::the_log_names_events_but_nothing_private`                              |
| 14  | Another user on the machine reads the data                                   | The folder is created with mode 0700, the log with 0600                                                                                           | `persistence::the_data_folder_is_private`                                       |
| 15  | A dependency is compromised                                                  | Exact versions, lockfiles, one allowed Git source, `just audit`                                                                                   | CI                                                                              |

## Residual risk

- **Whoever controls the reviewer's account controls Docket.** The database is not encrypted.
- **`/repository/.git/info/attributes` is still honoured.** It is local configuration, not part of a change.
- **A data folder that already exists keeps its permissions.** Docket sets them only when it creates the folder.
- **Rune is young and draws untrusted text.** Text shaping and image code run in the app's process. Docket passes it no images.
- **Secret detection works by patterns.** It finds known token shapes and values assigned to names like `password`. It can miss a secret. A private key is hidden from its first line to its last, also when the change starts in the middle of it. One without an end is hidden for 400 lines.
- **A model can still be wrong or persuaded.** The defence is that a person sees the evidence beside each claim. No live model has been tested.

## Not built, so not defended

GitHub access, credentials, remote providers and running tests. Each needs its own entry here first.
