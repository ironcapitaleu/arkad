# ADR 0067: A Finding per Missing Periodic Report, From the Calendar of Chronology

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-602 comment `e6c1cc4e`](https://linear.app/state-machine/issue/STA-602#comment-e6c1cc4e), accessed 2026-11-29). Amendment 1: Accepted by the project owner on 2026-11-29 ([STA-602 comment `85f8cbfa`](https://linear.app/state-machine/issue/STA-602#comment-85f8cbfa), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | [STA-602](https://linear.app/state-machine/issue/STA-602), accessed 2026-11-29 |

## Context

Supermicro filed no 10-K for fiscal year 2018. Its 10-K for fiscal year 2019
(`0001375365-19-000079`) reports fiscal year 2018 as a comparative. The gap check of
`core::chronology::check_chronology` reads values, not filings, so it reports no gap for that year.
The acceptance test A7 (`xbrl/tests/acceptance_gaps.rs`) asserts this.

The check COV-1 of the Linear document "Data Expectations: the Checks, When They Run, and What a
Failure Does: Findings" asks for an annual report for every fiscal year of a listed company. Its
measurement flags Supermicro for the missing 10-K and for the missing 10-Qs of 2017-09-30,
2017-12-31, and 2018-03-31. The owner chose on 2026-11-29 that the check covers quarterly reports
too.

In this document:

- A **periodic report** is an annual report (`10-K`, `10-KT`, `20-F`, `40-F`) or a quarterly report
  (`10-Q`, `10-QT`). The form counts without its `/A` suffix.
- The **calendar** is the list of expected period ends of one entity that `check_chronology`
  computes from the forms and the periods of report of the filings of the entity. The gap check
  reads it.
- An **expected report** is a periodic report that the calendar expects at one of its ends: an
  annual report at a fiscal year end, and a quarterly report at the end of `Q1`, `Q2`, or `Q3`.

The choice binds the series step, the `findings` dataset of silver, and the coverage checks of MVP
Data that read it.

## Decision

1. **The check runs in `check_chronology`, on the calendar of each entity.** It reads the same
   filings and the same expected ends as the gap check. It runs for each entity of the filings,
   also for an entity with no value.
2. **One `MissingReport` finding per expected end that no periodic report covers.** The finding
   holds the entity, the expected end, the fiscal period of the end, and a reason or none. It
   names no concept and no filing.
3. **A report covers an expected end if its period of report lies within 7 days of the end.**
   - An annual report and a `10-QT` cover any expected end.
   - A `10-Q` covers only the end of `Q1`, `Q2`, or `Q3`, never a fiscal year end.
4. **A quarterly report with a fiscal period of `Q1`, `Q2`, or `Q3` takes the computed end of that
   fiscal period**, if no computed end lies within 7 days of its period of report. The computed
   end must lie in the same fiscal year as the report. This rule of the calendar also holds for
   the gap check.
5. **The reason is `FiscalYearChange` or none.** `FiscalYearChange` holds if the expected end lies
   in the 12 months after the latest period of report under the old fiscal year end, as for a
   `Gap`.
6. **Silver stores the finding as one row of `findings`**, written by the series step:

   | Column | Value |
   | ------ | ----- |
   | `kind` | `MissingReport` |
   | `concepts` | Empty |
   | `periods` | One entry: the expected end, `quarters` 0, `period_start` null |
   | `subject` | The fiscal period: `FY` for an annual report, `Q1`, `Q2`, or `Q3` for a quarterly report |
   | `reason` | `FiscalYearChange`, or null |
   | `filing_id` | Null |

## Amendment 1: The Fiscal Year in Decision 4

Date: 2026-11-29.

**Reason.** Decision 4 says that the computed end lies "in the same fiscal year as the report".
`Filing::fiscal_year` holds the fiscal year focus of the cover page, and filers label that year in
different ways. So an implementer can read the rule in two ways, and the two can pick different
ends.

**Decision.** In decision 4, the fiscal year comes from the calendar, not from
`Filing::fiscal_year`:

- The computed end lies after the fiscal year end of the calendar before the period of report, and
  no later than the next fiscal year end of the calendar.
- If no next fiscal year end exists, the latest period of report is the limit.
- A computed end that another quarterly report already covers is not free. The report takes no
  end then, and adds an end of its own.

**Consequences.**

- The rule reads only the periods of report and the fiscal periods of the filings.
- A filer that labels its fiscal year by the calendar year of the start gets the same ends as
  every other filer.

## Options Considered

Measured on 2026-11-29 with the rules of decisions 1 to 4 in a Python script, on the filings of
the 41 CIKs of the 33 companies of the fixture set. The filings come from the SEC submissions JSON,
with the periodic reports filed from 2009-01-01. The script takes the period of report from
`reportDate` of that JSON. That JSON has no fiscal period, so for decision 4 the script gives a
`10-Q` the nearest free computed end of a quarter within 45 days.

### Where the Check Runs

| Option | Needs | Waits for |
| ------ | ----- | --------- |
| **A. `check_chronology`, on its calendar (chosen)** | A new loop over the calendar of each entity | Nothing |
| B. A check of MVP Data | Its own calendar, or a call into `xbrl` for the calendar | The check format and the runner of MVP Data, a ticket in Backlog |

- A reuses the rules of the calendar: the cadence of each form, the move from 20-F to 10-K, the
  length of a `10-KT`, and the fiscal year changes. So the gap check and the report check expect
  the same periods.
- A writes to `findings`, which records when a finding opens and when it resolves. A late report
  resolves its finding in the next series run.
- B can read the run date, so it can flag a report that is due after the latest period of report.
  A has no run date, so it cannot. B can also work on a company across a change of CIK. A works on
  one entity, that is, one CIK.

### How a Quarterly Report Takes an Expected End

| Option | Findings on 41 CIKs | Supermicro | Costco |
| ------ | ------------------- | ---------- | ------ |
| 7-day window only | 49 | 4 | 37 |
| **7-day window, then the fiscal period (chosen)**, measured with the proxy: the nearest free quarter end within 45 days | 6 | 4 | 0 |

- Costco closes 12, 12, 12, and 16-week quarters. Its 10-Qs end 5 to 27 days before the computed
  ends, which step 3 months from the fiscal year end. With the 7-day window only, a computed end
  more than 7 days away stays without a report, and the 10-Q adds an end of its own.
- The 4 findings of Supermicro are the real gap: 2017-09-30 `Q1`, 2017-12-30 `Q2`, 2018-03-30
  `Q3`, and 2018-06-30 `FY`.
- The other 2 findings come from a wrong `reportDate` of EDGAR: Ameren's 10-K
  `0001193125-12-085489` (2011-11-23 for 2011-12-31), and Baker Hughes Co's 10-Q
  `0001701605-18-000052` (2017-03-31 for 2018-03-31). The series step takes the period of report
  from the XBRL, which holds the correct period for both reports.

### The Length in Silver

| Option | Join with `standardized_facts` on `periods` |
| ------ | ------------------------------------------- |
| **A. `quarters` 0 (chosen)** | Matches no duration. A reader joins on the entity and the end |
| B. The length of the expected period | A fiscal year end of a filer of 10-Qs has the length of one step, 1 quarter, in the calendar. So the length does not tell an annual report from a quarterly report |

A follows [ADR 0050](0050-missing-required-finding.md), decision 4. `subject` holds the fiscal
period, so a reader tells an annual report from a quarterly report without the length.

## Consequences

- Supermicro gets a `MissingReport` for 2018-06-30 `FY` from its 10-Ks of fiscal years 2017 and
  2019 in the fixture set, and from the full set of its filings. The gap check still reports no
  gap for that year. The fixture set holds only four 10-Ks of Supermicro, so all four together
  give a finding for each fiscal year between them that has no 10-K in the set.
- A missing report and a missing value of the same period give a `MissingReport` and a `Gap` for
  each concept. The two findings have different kinds, so they do not merge.
- The calendar ends at the latest period of report. Before the first fiscal year end, it holds only
  the periods of report of quarterly reports. So a report due before the first report or after
  the latest report gives no finding. An IPO, a delisting, and a report not yet due give no finding.
- A report due after the latest period of report gives no finding until a later report arrives.
  If a filer files its `Q1` 10-Q before its 10-K, the 10-K gives a finding until it arrives.
- A report that EDGAR holds but that silver lacks gives a finding too. The check reads the filings
  of silver, not the EDGAR index.
- A fiscal year change without a transition report can give findings next to the change. The
  reason `FiscalYearChange` marks them.
- A `10-Q` with no fiscal period takes only an expected end within 7 days, as before.
- Decision 4 also removes `Gap` findings at the computed ends of filers such as Costco.
- A report missing at a change of CIK gives no finding, because each CIK has its own calendar.
- Before the first release, the new value of `kind` keeps the schema version of `findings` at 1
  ([ADR 0033](0033-byte-form-of-content-digest.md), Amendment 2).

## Open Questions

- The check of MVP Data for COV-1 and COV-2 decides how it reads the rows of `MissingReport`, and
  how it adds the reports due after the latest period of report.
- If a reader needs the length of the expected period, option B of "The Length in Silver" reopens
  decision 6.
- Decision 4 rests on a proxy for the fiscal period. If the fiscal periods of Notes `sub.fp` or of
  `dei:DocumentFiscalPeriodFocus` disagree with the order of the reports, decision 4 reopens.

## Sources

- `xbrl/src/core/chronology.rs` and `xbrl/tests/acceptance_gaps.rs` at commit `969d401`: the
  calendar and the test A7.
- `xbrl/src/tests/fixtures/data/manifest.tsv` at commit `969d401`: the 41 CIKs, and the Supermicro
  10-Ks `0001375365-19-000039` (period 2017-06-30, fiscal year end `0630`) and
  `0001375365-19-000079` (period 2019-06-30, fiscal year end `0630`).
- The SEC submissions JSON of each CIK, for example
  ([CIK0001375365.json](https://data.sec.gov/submissions/CIK0001375365.json), accessed
  2026-11-29), with its older pages.
- The Linear document ([Data Expectations: the Checks, When They Run, and What a Failure Does:
  Findings](https://linear.app/state-machine/document/data-expectations-the-checks-when-they-run-and-what-a-failure-does-fa778ad7c147),
  accessed 2026-11-29): COV-1, COV-2, and the flagged companies.
- [ADR 0050](0050-missing-required-finding.md) and [ADR 0064](0064-durations-under-46-days.md):
  the shape of `MissingRequired` and of `periods`.
- The owner chose annual and quarterly reports as the scope in the session of 2026-11-29.
