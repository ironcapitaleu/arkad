# ADR 0072: Signal for a One-Year Shift in One Filing

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-11-29 ([STA-640 comment `40f81a8b`](https://linear.app/state-machine/issue/STA-640#comment-40f81a8b), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project lead |
| Ticket | [STA-640](https://linear.app/state-machine/issue/STA-640), accessed 2026-11-29 |

## Context

`core::suspicious_period::suspicious_periods` flags a standardized value without dimensions whose
period is most likely a typo of the filer. It has two signals: a start before 1900, and an end more
than 100 years from the period of report of the filing.
[ADR 0069](0069-no-signal-for-a-start-before-the-first-filing.md) decided that the check has no
signal for a start before the first filing. The typos in its samples are one year off and start
after the first filing. For example, a 10-Q for the first quarter of 2026 reports net income for
2025-01-01 to 2026-03-31, 5 quarters, next to the quarter of 2026. The filer meant the comparative
quarter of 2025.

STA-640 asks for a signal that finds such a typo from the values of one filing, and for a rule of
confirmation that compares the start. The rule of the check compares the end only, so it cannot
count start typos.

Terms in this ADR:

- A **row** is a Notes `num` row of copy rank 0 (`iprx` 0) that is a duration without dimensions,
  in a filing of the window below. The Notes `coreg` counts as a dimension. "Row" follows ADR 0069.
- An **odd length** is 5 to 7 quarters, the Notes `qtrs`.
- The **exact start** is the end less the true length. The true length in days is
  (`qtrs` − `durp`) × 91.25, rounded.
- A **sibling** is a value of the same filing with the same concept, unit, and dimensions.
- The two **moved periods** of a value from its exact start S to its end E are the later start,
  S + 1 year to E, and the earlier end, S to E − 1 year. A date matches a date of a moved period
  within 7 days, so a 52-53 week year matches.
- A **tiled** value is the sum of two siblings: one starts at S, the other ends at E, and the first
  ends where the second starts, within 7 days.
- **Confirmed (code rule)** is the rule of the check today: another filing reports the same entity,
  concept, unit, dimensions, and value, with an end on the same month and day, in a year at most 3
  from the year of the period of report.
- **Confirmed (moved period)** is the rule of the new signal: another filing reports the same
  entity, concept, unit, dimensions, and value for a moved period.

The decision binds `core::suspicious_period`, `PeriodSignal`, and the finding rows that the `sec`
crate writes.

## Decision

1. **The check gets a third signal for a one-year shift in one filing.** A value without dimensions
   hits the signal if it has an odd length and one of these holds:
   - Its filing has a sibling for exactly one of its two moved periods, and the value is not tiled.
   - Its filing has a sibling with the same value for one of its two moved periods.
2. **The signal has its own rule of confirmation, and the rule compares the start.** Another value
   confirms the flagged value if it has the same entity, concept, unit, dimensions, and value, its
   period matches a moved period of the flagged value, it hits no signal, and it comes from
   another filing. The moved period fixes both dates, so the rule needs no limit of years.
3. **The two signals of today keep their rule of confirmation.** A value that hits an existing
   signal and the new signal is confirmed by the rule of the existing signal. The measurement
   found no such value.
4. **The flagged value keeps its period.** The as-is layer and the standardized layer keep every
   value as filed. The signal only adds a finding.

## Options Considered

Measured on 2026-11-29 over the 24 Notes files `2023q1` to `2025q3` and `2025_10` to `2026_10`,
filings of 2023-10-01 to 2026-10-30. The window holds 305,793 filings of 10,211 entities, the same
counts as ADR 0069. A scratch DuckDB program counts each option. Each sample holds 40 rows, drawn
at random with `setseed(0.640)`. A row judged in an earlier sample keeps its judgment.

| Option | Rows | Filings | Entities | Confirmed (code rule) | Confirmed (moved period) | Typos in a sample |
| ------ | ---- | ------- | -------- | --------------------- | ------------------------ | ----------------- |
| A: no signal | 0 | 0 | 0 | - | - | - |
| J of ADR 0069: odd length | 1,932 | 1,020 | 521 | 1,010 | 338 | about 5 of 40 (ADR 0069) |
| K1: J, with a sibling of 1 to 4 quarters and the same end | 692 | 373 | 234 | 344 | 121 | 19 of 40 |
| K2: J, with a sibling for a moved period | 314 | 215 | 152 | 130 | 93 | 23 of 40 |
| **M (chosen):** K2, a sibling for exactly one moved period and not tiled, or a sibling with the same value for a moved period | 235 | 150 | 115 | 118 | 93 | 32 of 40 |
| E: J, with a sibling with the same value for a moved period | 93 | 74 | 62 | 57 | 53 | 40 of 40 |

- **K1 is the candidate of the ticket.** Half of its sample is real. The real rows are repurchase
  programs to date, restructuring programs, and values since inception, next to the value of the
  last quarter or year.
- **K2 compares the start.** A typo moves one date by a year, so a moved period of the flagged
  value is the period the filer meant. K2 still flags programs to date whose filing reports the
  year and the quarter of the program.
- **M removes two shapes of real rows.** A typo replaces one column of the filing, so the filing
  has one moved period and lacks the other. A program to date often has both, or its value is the
  sum of two siblings. A sibling with the same value counts in every case. In the samples, 2 rows
  judged real have the same value as a moved period: a repurchase program rounded to millions, and
  a value of 0. M keeps the example of the ticket: the
  value differs from the quarter of 2026, and the filing lacks the quarter of 2025.
- **E is exact but narrow.** It finds a column that the filer tagged twice. It misses the example
  of the ticket, because the comparative of 2025 has another value than the quarter of 2026.
- **The rule of moved periods confirms 93 rows of M.** In the samples, every row that it confirms
  is a typo, except a value of 0 of a filer that changed its fiscal year. The code rule confirms
  118 rows of M, but it does not compare the start, so a value of another year with the same end
  can confirm it.
- **The count of J differs from ADR 0069.** The rows, filings, and entities match. ADR 0069 gives
  642 confirmed rows. The code rule as `suspicious_period.rs` states it confirms 1,010. With an
  equal length in quarters added to the rule, the count is 640. The decision of ADR 0069 does not
  rest on this count.

How a reader judged a row. The reader read every sibling of the row, and each value of another
filing that repeats the value of the row.

- A row is a **typo** if one of these holds:
  - Its value equals the value of a moved period, in its filing or in another.
  - Its filing lacks the column that its form needs, such as the comparative quarter of a 10-Q,
    and the row stands in that column.
  - The period has no meaning for the concept, such as a count of segments over 5 quarters next
    to the same count for a quarter.
- A row is **real** if its value is the sum of the values of the periods it covers, or if it
  starts at the inception of the entity or of a program, such as a repurchase program.
- An unclear row counts as real. Example: a SPAC with an inception on 2025-05-22 reports a column
  from 2025-01-01 to 2026-03-31. The start is wrong, but the move is not one year.
- Some typos move a date by a quarter, not a year. For example, a value of a full year starts one
  quarter early. These count as typos.

## Consequences

- The check flags about 235 values in three years of filings. About 1 in 5 of them is real, most
  often a program to date. A consumer that needs certainty reads the confirmed findings only.
- The rule of confirmation differs between signals. The finding keeps one field `confirmed_by`,
  and its meaning stays the same: the newest other filing that reports the value for a plausible
  period.
- The signal and its rule of confirmation read the candidates of the entity, not the series. The
  series holds one value per series key, from the newest filing, so a sibling of the flagged
  filing can be missing there. `standardize_series` receives the candidates of every filing of
  the entity, so the check needs a new input, not a new step.
- The signal does not cover a typo that leaves a length of 1 to 4 quarters, such as a quarter
  whose start and end both lie a year late. Its length is normal, so no sibling comparison starts.
- The signal does not cover a one-year typo in a value of 4 quarters. Its length becomes 8
  quarters or about 0, outside 5 to 7 quarters.
- The signal does not cover a start moved a year late or an end moved a year early in a value of
  1 to 3 quarters. The start then lies after the end.
- The signal does not cover a value with dimensions, as for the two signals of today.
- The signal does not cover a shift of more than 7 days other than one year. A quarter shift hits
  the signal only by chance.
- [STA-644](https://linear.app/state-machine/issue/STA-644) (accessed 2026-11-29) implements the
  signal as `PeriodSignal::OneYearShift`.

## Open Questions

- Whether the share of real rows stays near 1 in 5 in filings before 2023. A measurement over
  older Notes files answers it.
- The decision reopens if a consumer reports a real value that the signal flags and that the
  finding misleads, or if a later measurement finds fewer than 3 typos in 4 sampled rows.

## Sources

- [STA-640](https://linear.app/state-machine/issue/STA-640) (accessed 2026-11-29): the candidate
  and the example of a typo.
- [ADR 0069](0069-no-signal-for-a-start-before-the-first-filing.md): the window, the meaning of a
  row, and option J.
- The Notes files at `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/`,
  `2023q1_notes.zip` to `2026_10_notes.zip`, accessed 2026-11-29.
- `xbrl/src/core/suspicious_period.rs` at `8be8127`: the signals and the rule of confirmation.
