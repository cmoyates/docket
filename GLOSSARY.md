# Glossary

The terms of Docket's domain, as used in the code, the interface and the docs.

| Term        | Meaning                                                                                  |
| ----------- | ---------------------------------------------------------------------------------------- |
| Review      | One change in one repository: a target branch and a head branch, across every push       |
| Snapshot    | The review's fixed input: a base commit, a head commit and the files that differ         |
| Breakdown   | What a snapshot changes, item by item, read by Docket from syntax trees. It needs no run |
| Run         | One provider's analysis of one snapshot                                                  |
| Evidence    | Lines Docket read from a snapshot, with a digest and where the citation came from        |
| Finding     | A provider's claim, with the evidence it cites                                           |
| Support     | How well a finding's evidence resolved: linked, approximate or unsupported               |
| Disposition | The reviewer's current judgement: undecided, accepted, rejected or needs investigation   |
| Decision    | One entry in the append-only log that dispositions are computed from                     |
| Panel       | A generated surface: declarative data from a closed catalog, drawn by Docket             |
