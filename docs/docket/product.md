# Product

Docket helps one developer understand a change faster, with every claim traceable to the exact code it is about. The master plan has the full vision; this page fixes the terms and the promises.

## Promises

1. **A claim is never shown as a fact.** A finding is what a provider says. Docket adds how well its evidence resolved. Only a person decides.
2. **Every citation is checked by Docket.** It reads the cited lines from Git itself and pins them to a commit, a blob, a side and a range. A finding that cites nothing is labelled "unsupported suggestion".
3. **Nothing is decided on code that has moved.** After a push the review is outdated, and takes no decisions until the new version is loaded.
4. **Decisions are kept.** Analyzing again, restarting or a force-push never removes one.
5. **It works offline.** Reading the diff, deciding and completing a review need no provider and no network.
6. **Nothing is published.** A comment can be previewed. There is no code that sends one.

## Terms

| Term        | Meaning                                                                                |
| ----------- | -------------------------------------------------------------------------------------- |
| Review      | One change in one repository: a target branch and a head branch, across every push     |
| Snapshot    | The review's fixed input: a base commit, a head commit and the files that differ       |
| Run         | One provider's analysis of one snapshot                                                |
| Evidence    | Lines Docket read from a snapshot, with a digest and where the citation came from      |
| Finding     | A provider's claim, with the evidence it cites                                         |
| Support     | How well a finding's evidence resolved: linked, approximate or unsupported             |
| Disposition | The reviewer's current judgement: undecided, accepted, rejected or needs investigation |
| Decision    | One entry in the append-only log that dispositions are computed from                   |
| Panel       | A generated surface: declarative data from a closed catalog, drawn by Docket           |

## Not in this version

GitHub access, live AI providers, running tests, editing code, and more than one reviewer.
