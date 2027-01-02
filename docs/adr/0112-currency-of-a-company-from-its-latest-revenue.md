# ADR 0112: The Currency of a Company Comes From Its Latest Revenue Value

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-710 comment `880b0d1b`](https://linear.app/state-machine/issue/STA-710#comment-880b0d1b), accessed 2026-12-05) |
| Date | 2026-12-05 |
| Deciders | The project lead |
| Ticket | [STA-710](https://linear.app/state-machine/issue/STA-710), accessed 2026-12-05 |

## Context

Each company file of gold has one `currency` field, such as `USD`. The amounts of the statement
lines are in that currency. Silver holds a `unit` per value, and a company can file values in
more than one unit. So gold needs one rule that picks one unit per company.

Two SQL files of the gold build compute the currency:

- `gold/sql/statement_lines.sql`
  ([STA-710](https://linear.app/state-machine/issue/STA-710), accessed 2026-12-05) keeps only the
  values in the currency, and the per-share values in the currency per share.
- `gold/sql/companies.sql`
  ([STA-718](https://linear.app/state-machine/issue/STA-718), accessed 2026-12-05, PR
  [ironcapitaleu/arkad#869](https://github.com/ironcapitaleu/arkad/pull/869), accessed 2026-12-05)
  writes the `currency` field.

The contract of `statement_lines.sql` names its inputs: `mirror_standardized_facts`,
`mirror_filings`, and `statement_periods`. It does not name `companies`. So each file computes the
currency on its own. If the two files used different rules, a company file would show amounts in
one unit and name another unit in `currency`.

**Tie**: two `Revenue` values of one company in different units share the latest period end.

## Decision

1. **The currency of a company is the `unit` of its `Revenue` value with the latest period end.**
   Values with a `null` amount do not count.
2. **On a tie, the first unit in alphabetical order counts.** For example, `EUR` wins over `USD`.
3. **A company without a `Revenue` value has the currency `USD`.**
4. **`statement_lines.sql` and `companies.sql` both follow this rule.** Each sorts the `Revenue`
   values by period end, latest first, then by unit, and takes the first unit.

## Amendment 1: On a Tie, the Currency of the Balance Sheet Counts First

**Date:** 2026-12-28. **Decided by:** the agent that works on
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-28.

**Reason.** CECO Environmental (CIK 0000003197) reports in `USD`. Its filings also hold a `Revenue` value of 750,000,000 `EUR`
with the same period end, for example in the 10-Q 0001193125-26-453470. So rule 2 picked `EUR`, and gold showed almost no line
of the company.

**Decision.** Rule 2 has a step before the alphabet. On a tie, the unit with the latest value of `Assets` without dimensions
counts first. A unit without such a value comes last. If the units are still equal, the first one in alphabetical order counts.
`statement_lines.sql` and `companies.sql` both follow this rule.

A company reports its whole balance sheet in its own currency. A single amount in another currency has no balance sheet.

**The rejected option.** The unit with the most `Revenue` values is wrong for MicroAlgo (CIK 0001800392). In the dev
data of 2026-12-28, it has seven values in `USD` and five in `CNY`, but `CNY` is its currency. Its amounts in `USD` for the last
years are translations for the reader.

**Consequences.**

- In the dev data of 2026-12-28, 216 companies have a tie, and 8 of them have a 10-K or 10-Q. This answers the first open
  question. The counts come from a query on `mirror_standardized_facts` and
  `mirror_filings` that computes both rules for each company.
- Three of them get another currency, each `USD`: CECO Environmental, NovaBridge Biosciences (CIK 0001778016), and CTW Cayman
  (CIK 0002047148). All three report in `USD`. NovaBridge Biosciences has values of `Assets` in `CNY` up to 2023 and in `USD`
  up to 2025, and every amount of its years 2024 and 2025 is in `USD`. CTW Cayman has `Assets` only in `USD`.
- The other 213 keep their currency. If the two units have the same latest end of `Assets`, the alphabet decides.
- On a tie, the rule does not cover a company that translates its whole balance sheet into a unit that sorts before its
  own. The translation then sets the currency. For example, VinFast Auto (CIK 0001913510) reports in `VND`, but has `Assets`
  in both units up to 2025, so it keeps `USD`. Its `Revenue` starts in 2021 in `VND` and in 2023 in `USD`, so its file has
  no `Revenue` for 2021 and 2022.
- The rule does not cover a single amount in another currency whose period end is later than every other `Revenue` value. That
  amount still sets the currency.

## Amendment 2: Without Revenue, the Currency of the Balance Sheet Counts

**Date:** 2027-01-01. **Decided by:** the agent that works on
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2027-01-01.

**Reason.** New Horizon Aircraft (CIK 0001930021) develops an aircraft and has no `Revenue` value. It reports in `CAD`, for
example in the 10-Q 0001213900-26-108211. Rule 3 gave it `USD`. So gold showed only the old values of the shell company that
it merged with. It showed no value of the last two years.

**Decision.** Rule 3 is: if a company has no `Revenue` value, its currency is the unit with the latest value of `Assets` without
dimensions. On a tie, `USD` counts first, then the first unit in alphabetical order. A company with neither value has the
currency `USD`. `statement_lines.sql` and `companies.sql` both follow this rule.

`USD` counts first on a tie because nothing shows which of the two units is the translation. So these companies keep the
currency that rule 3 gave them before.

**The rejected option.** The latest value of `Assets` can also count before `Revenue`. This changes only two more companies in the
dev data of 2027-01-01, and the last values of both are from 2019 or earlier. So the rule for a company with `Revenue` stays.

**Consequences.** The counts are of the dev data of 2027-01-01. They come from a query that compares `gold.companies` with the
result of the changed `companies.sql`.

- Six companies get another currency. Five get `CAD`: NexMetals Mining (CIK 0000795800), New Horizon Aircraft, Silver North
  Resources (CIK 0001409036), Corvus Gold (CIK 0001507964), and Event Cardio Group (CIK 0001394130). Consolidated Gems
  (CIK 0001423417) gets `AUD`. None of them has a value of `Assets` in `USD` with the same or a later period end.
- The older values in `USD` of these six companies leave the lines. Their periods can stay as columns without a value.
- Two companies with only foreign forms enter gold, because they have a `NetIncome` in their currency: Horizon Quantum
  Holdings (CIK 0002088256) in `SGD` and Genenta Science (CIK 0001838716) in `EUR`. No company leaves gold.
- Three companies have a tie and keep `USD`: ATRenew (CIK 0001838957), Gracell Biotechnologies (CIK 0001826492), and China
  Enterprises (CIK 0000908256). This count, and the one of the rejected option, come from a query on `mirror_standardized_facts`.
- On a tie, the rule does not cover a company that reports in another currency and translates its balance sheet into `USD`. It
  keeps `USD`, and its lines hold only the translated values.
- The rule does not cover a single value of `Assets` in another currency whose period end is later than every other one. That
  value sets the currency.
- The new rule 3 changes a consequence of [ADR 0110](0110-gold-files-cover-every-10-k-and-10-q-filer.md), Amendment 2. A foreign
  company without `Revenue` no longer always has the currency `USD`.

## Amendment 3: The Currency of a Broker-Dealer Comes From Its Net Revenue

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

For a broker-dealer, `NetRevenue` takes the place of `Revenue` in each rule of this ADR. The tie rule and the rule without
a revenue stay. Both SQL files need the template of the company for it.

## Options Considered

Reviewed on 2026-12-05 on commit `6591bd37` of `feat/gold-statements` and commit `f12b2f1f` of
`feat/gold-companies`. The count of ties in silver is not measured.

| Option | Input it needs | Same result on every run | Same rule in both files |
| ------ | -------------- | ------------------------ | ----------------------- |
| **A (chosen): first unit in alphabetical order** | `mirror_standardized_facts` only | Yes | Yes, one `ORDER BY period_end DESC, unit` in each file |
| B: the unit of the value with the later filing date | A join with `mirror_filings` in both files | No, if both values come from one filing | Yes, with a longer query |
| C: `statement_lines.sql` reads `currency` from `companies` | `companies` as a new input of `statement_lines` | Yes | Yes, one rule in one file |
| D: no tie rule | `mirror_standardized_facts` only | No, BigQuery returns either unit | No |

- A needs no new input, and the result depends on the data only.
- B still needs a second tie rule if both values come from one filing.
- C changes the contract of `statement_lines` and makes the build order of the two tables matter.
- D can give a company file amounts in one unit and a `currency` field in another.

## Consequences

- Both files return the same currency for each company, on every run.
- On a tie, the currency follows the alphabet and not the economics of the company. A company that
  reports in `USD` and files the same `Revenue` in `EUR` gets `EUR`.
- The case `gold/tests/cases/statement_lines/currency_tie_first_unit/` checks the tie in
  `statement_lines.sql`.
- The rule does not cover a company that changes its currency between two periods. Gold shows
  only the values in the currency of the latest `Revenue` value. The older values in the other
  unit stay out of the lines.

## Open Questions

- How many companies of silver have a tie. A count would show whether rule 2 picks a unit for a
  real company. The project lead decides whether a query for it is worth the bytes.
- If gold adds a currency conversion, the rule for older values in another unit reopens.

## Sources

- `gold/sql/statement_lines.sql`, the block `currencies`, at commit `6591bd37`
  ([statement_lines.sql](https://github.com/ironcapitaleu/arkad/blob/6591bd37/gold/sql/statement_lines.sql),
  accessed 2026-12-05).
- `gold/sql/companies.sql`, the block `currencies`, at commit `f12b2f1f`
  ([companies.sql](https://github.com/ironcapitaleu/arkad/blob/f12b2f1f/gold/sql/companies.sql),
  accessed 2026-12-05).
- The project lead asked for this ADR on 2026-12-05, in the chat of the STA-710 session.
