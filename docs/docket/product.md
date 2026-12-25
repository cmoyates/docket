# Product

Docket helps one developer understand a change faster, with every claim traceable to the exact code it is about. The master plan has the full vision; this page fixes the terms and the promises.

A review opens on what changed, item by item, and not on the diff. The diff is the evidence behind it (ADR 0011).

## Promises

1. **A claim is never shown as a fact.** A finding is what a provider says. Docket adds how well its evidence resolved. Only a person decides.
2. **Every citation is checked by Docket.** It reads the cited lines from Git itself and pins them to a commit, a blob, a side and a range. A finding that cites nothing is labelled "unsupported suggestion".
3. **Nothing is decided on code that has moved.** After a push the review is outdated, and takes no decisions until the new version is loaded.
4. **Decisions are kept.** Analyzing again, restarting or a force-push never removes one.
5. **It works offline.** Reading the diff, deciding and completing a review need no provider and no network. That includes a pull request that was downloaded before.
6. **Nothing is published.** A comment can be previewed. There is no code that sends one.
7. **The breakdown leaves nothing out silently.** What Docket can't tie to a function, type or test is listed as that.

The words used here and in the code are defined in the root `GLOSSARY.md`.

## Not in this version

Writing to GitHub, running tests, editing code, and more than one reviewer.
