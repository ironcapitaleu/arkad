# ADR 0213: Both Paths Keep Transition Reports

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The agent of STA-850. The owner asked it to close the gaps of the free cash flow |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-28 |

## Context

A company that changes its fiscal year files a **transition report** for the months between the old and the new year. An
annual one is a 10-KT, a quarterly one is a 10-QT.

The lead chose the forms 10-K, 10-Q, 20-F, and 40-F on 2026-10-28, and the design named the transition reports as
candidates to add later. Both ingestion paths read the forms from `SELECTED_FORMS` in `sec`. So silver has no value for the
months that only a transition report covers. For example, Ferguson moved its year end from July to December. Its 10-KT
(0002011641-26-000006) reports August to December 2025. Without it, the operating cash flow of these five months is missing.

The chronology of `xbrl` and the filing list of gold already know these forms. Three later steps need a rule for them: the
trailing twelve months and the revenue growth of gold, and the statement views of silver.

## Assumptions

- The Notes files list the transition reports of all companies with XBRL data, as they do for a 10-K.
- A transition report uses the same elements and linkbases as a 10-K or a 10-Q.

## Decision

1. **`SELECTED_FORMS` holds 10-KT and 10-QT, and their amendments.** So the backfill and the daily path keep them.
2. **`Form` has one variant for each, `TenKt` and `TenQt`.** `Form` keeps the form text of the SEC, so the chronology can
   tell a transition period from a year.

## Options Considered

Measured on 2026-12-28 on the file `sub.tsv` of all 80 Notes files, from `2009q1` to `2026_10`.

| Option | Transition reports in silver | Change after the selection |
| ------ | ---------------------------- | -------------------------- |
| **A (chosen): two variants of `Form`** | 445 of 395 companies: 319 10-KT, 78 10-QT, and 48 amendments | Three: the trailing twelve months, the revenue growth, and the statement views |
| B: store a 10-KT as a 10-K, and a 10-QT as a 10-Q | The same 445 | The chronology takes a part of a year for a year |
| C: leave them out | None | None |

174 of the 395 companies are active on 2026-12-28. 25 of these have no free cash flow for the last twelve months.

- A won because the chronology needs the form to tell a transition period from a year.
- B hides that the period is not a year.
- C leaves months without a value, although the company reported them.

## Consequences

- The filing list of a company shows its transition reports.
- A transition report also repeats the years before it, so it can replace the value of an older 10-K, as each newer filing
  does.
- Not each of the 25 companies gets a free cash flow. The twelve months need a value for each part, and a filer can report
  the transition period without the quarters inside it.
- A transition period of two or four months counts as one quarter. It can be a column of the quarterly statements, but the
  trailing twelve months leave it out ([ADR 0160](0160-fourth-quarter-of-one-basis.md), Amendment 6).
  A full quarter has no revenue growth against it
  ([ADR 0214](0214-revenue-growth-of-periods-of-one-length.md)).
- A transition period of about eleven months counts as four quarters, so it can be a column of the annual statements.
  A year has no revenue growth against it (ADR 0214).
- Silver holds the older transition reports only after two steps. First, `daily-filings` runs over the days from 2026-10-24,
  7 days before the end of the newest stored Notes file, `2026_10`. The raw store has no transition report filed after that
  file. Then a full replay writes all of them.

## Open Questions

- How many of the 25 companies get a free cash flow. The first release after a full replay answers it.

## Sources

- `sec/src/lib/shared/form/mod.rs`, `xbrl/src/core/chronology.rs`, and `gold/sql/mirror_filings.sql` on `main` at
  `0b394d6`.
- The `sub.tsv` member of each Notes file in the raw bucket of `development`, read on 2026-12-28.
