# ADR 0195: Fixed Rules Make Every Figure

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner |
| Ticket | [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed 2026-12-27 |

## Context

Some figures are missing because a filer uses an unusual element or an element of its own. A model could guess the meaning of
such an element, and a script could read the web page of the filing. Both give a value that nobody can trace to a rule.

## Assumptions

- The SEC publishes the facts, the labels, and the sums of a filing as data files, so no figure needs a web page.
- Users compare our figures with the report. A figure that changes without a reason costs their trust.

## Decision

1. **Every figure in the product is 100% reproducible.** The data comes from an API or a published data file. The same input
   and the same `TRANSFORM_VERSION` always give the same figure.
2. **Only fixed rules make a figure, and a person can follow each one.** No machine learning, no language model, and no HTML
   page takes part.
3. **The ground truth is free in its method.** A person or an agent reads the original report in any way, also on a web page.
   The test against it is automated and gives the same scores for the same release and key.

The decision holds for now, as the owner said. A change needs a new ADR.

## Options Considered

| Option | Result |
| ------ | ------ |
| **Fixed rules only (chosen)** | Each figure has a rule and a filed source. Some figures stay empty until a rule proves them |
| A model sorts the unusual elements | Fills more figures, but a new version of the model can change them, and nobody can follow why |
| A script reads the web page of the filing | A page changes its layout without notice (`AGENTS.md`, "No Scraping") |

## Consequences

- A figure stays empty if no rule proves it. An empty figure is better than a guess.
- The answer key can come from an agent, because the product never reads it.
