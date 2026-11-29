# ADR 0069: No Signal for a Period That Starts Before the First Filing

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-11-29 ([STA-491 comment `993e5a4a`](https://linear.app/state-machine/issue/STA-491#comment-993e5a4a), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project lead |
| Ticket | [STA-491](https://linear.app/state-machine/issue/STA-491), accessed 2026-11-29 |

## Context

`core::suspicious_period::suspicious_periods` flags a standardized value without dimensions whose
period is most likely a typo of the filer. It has two signals: a start before 1900, and an end more
than 100 years from the period of report of the filing. A typo of a few years in the start year
hits neither signal.

A third signal was proposed: the period starts before the first filing of the entity. The first
filing of an entity is the earliest `filingDate` of any form in its SEC submissions JSON. The
measurement of STA-477 found that this signal flags real values: the comparatives of a new
registrant, values since inception, and the history of the operating company after a SPAC merger
or a reverse merger. STA-491 asks for a bound that allows these values and still catches typos.

In this ADR, a **row** is a Notes `num` row of copy rank 0 (`iprx` 0) that is a duration, in a
filing of the window below. A **confirmed** row meets the rule of confirmation of the check.
Another filing reports the same entity, concept, unit, dimensions, and value. The Notes `coreg`
counts as a dimension, as the legal entity axis. The other value ends on the same month and day,
in a year at most 3 from the year of the period of report. The other value hits no signal. The
rule does not compare the start.

The decision binds `core::suspicious_period` and `PeriodSignal`.

## Decision

1. **The check has no signal for a period that starts before the first filing.** No tested bound
   separates typos from real values. `PeriodSignal` keeps its two variants.
2. **A typo of a few years in the start year stays without a finding.** The as-is layer and the
   standardized layer keep such a value as filed, as for every other value.

## Options Considered

Measured on 2026-11-29 over the 24 Notes files `2023q1` to `2025q3` and `2025_10` to `2026_10`,
filings of 2023-10-01 to 2026-10-30. The window holds 305,793 filings of 10,211 entities, the same
counts as STA-477. The first filing of an entity is its earliest `filingDate` in the SEC
submissions bulk file of 2026-11-29. The program reads `filings.recent` of `CIK…json` and every
`CIK…-submissions-NNN.json` page. The `sub` rows of the 24 files name 10,822 entities, and the bulk file has a first
filing for each. 10,211 of them file in the window, and 9,968 have a `num` row in the 24 files. A
scratch DuckDB program counts each bound. The typo column gives the rows of a random sample
without dimensions that a reader judged to be typos.

| Option | Rows | Filings | Entities | Confirmed | Typos in a sample |
| ------ | ---- | ------- | -------- | --------- | ----------------- |
| **A (chosen): no signal** | 0 | 0 | 0 | - | - |
| B: start before the first filing | 1,411,980 | 13,838 | 2,949 | 65,005 (4.6%) | not sampled |
| C: B, more than 3 years before | 13,797 | 2,253 | 610 | 1,001 (7.3%) | at most 2 of 40 |
| D: C without concepts named for inception, cumulative values, or a development stage | 13,783 | 2,252 | 609 | 998 (7.2%) | not sampled (a subset of C) |
| E: C in a `10-K`, `10-Q`, `20-F`, or `40-F` only, for a period with at most 3 rows in its filing | 3,540 | 1,592 | 488 | 270 (7.6%) | 0 of 45 |
| F: start before the earliest start in the first Notes filing of the entity | 412,175 | 3,971 | 1,729 | 115,317 (28.0%) | not sampled |
| G: F, more than 3 years before | 5,101 | 592 | 304 | 1,855 (36.4%) | not sampled |
| H: start before the earliest start in every earlier Notes filing of the entity | 321,657 | 1,911 | 1,585 | 118,456 (36.8%) | not sampled |
| I: H, more than 3 years before | 4,147 | 275 | 272 | 1,706 (41.1%) | not sampled |
| J: a length of 5 to 7 quarters, without dimensions | 1,932 | 1,020 | 521 | 642 (33.2%) | about 5 of 40 |

- **B to E misfire.** C reproduces the rows, filings, and entities of STA-477. STA-477 counted 45
  confirmed rows. The rule of confirmation gives 1,001, and 29 of them end on the same date as the
  hit. The rest are equal values of another year. C's hits are tax rates of earlier years,
  lawsuits, share issues, and repurchase programs that run for years, all real. D removes 14 rows:
  most values since inception have no such word in their concept name. E keeps the periodic
  reports and the periods of few rows, and its sample holds no typo.
- **F to I cannot see the first filing.** Only 306 of 9,968 entities have their first Notes filing
  in these files within 90 days of their first filing. For most entities, the earliest Notes filing
  is a later 10-K or 10-Q, so its comparatives become hits. The high share of confirmed rows
  comes from these comparatives: a later filing repeats the value with the same start, and the rule
  of confirmation does not compare the start.
- **The typos start after the first filing.** The typos in the samples are one year off. For
  example, a 10-Q of 2026 reports net income for 2025-01-01 to 2026-03-31, 5 quarters, next to the
  first quarter of 2026. 1,731 of the 1,932 rows of J start after the first filing, so no bound
  from the first filing reaches them.
- **J misfires too.** Most rows of 5 to 7 quarters are real: repurchase and restructuring programs
  to date, values since inception, and leases.

## Consequences

- The check gives no finding for a typo of a few years in the start year. A reader finds such a
  value by its odd length or by a second value of the same concept and end.
- No code changes. `PeriodSignal` and the two limits of the check stay as they are.
- The confirmed share of a start signal does not measure its typos, because the rule of
  confirmation does not compare the start. A later design of such a signal needs a rule that does.

## Open Questions

- Whether a signal that compares two values of one filing finds typos, for example a value of 5
  quarters whose end matches a quarter of the same concept.
  [STA-640](https://linear.app/state-machine/issue/STA-640) (accessed 2026-11-29) designs it.
- The decision reopens if a measurement over Notes files from 2009 finds the earliest period of
  the first filing for most entities, or if a consumer reports start typos that reach gold.

## Sources

- [STA-477](https://linear.app/state-machine/issue/STA-477) (accessed 2026-11-29): the first
  measurement, 1,411,980 rows and 13,797 rows beyond 3 years.
- [STA-491](https://linear.app/state-machine/issue/STA-491) (accessed 2026-11-29): the ideas
  to test.
- The Notes files at `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/`,
  `2023q1_notes.zip` to `2026_10_notes.zip`, accessed 2026-11-29.
- The SEC submissions bulk file
  `https://www.sec.gov/Archives/edgar/daily-index/bulkdata/submissions.zip`, accessed
  2026-11-29: the first filing of 10,822 entities.
- `xbrl/src/core/suspicious_period.rs` at `22b083b`: the signals and the rule of confirmation.
