# ADR 0174: An Extension Concept Needs the Approval of the Owner

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The project owner approved the exception for Berkshire Hathaway, and asked for much more care with every other company. The agent of STA-1020 chose the form |
| Ticket | [STA-1020](https://linear.app/state-machine/issue/STA-1020), accessed 2026-12-25 |

## Context

Berkshire Hathaway reports its interest, dividends, and other investment income as
`InvestmentIncomeInterestDividendAndOther`. This is an extension concept: the company defined it in its own filing. It
reports no US GAAP concept for the line. So 23,261 of the 25,264 million USD of "Other revenue" for 2025 were
investment income without a name.

An alias list holds only concepts of a published taxonomy. An extension concept has no published definition. Two
companies can give one name to different amounts, and a company can change what its concept holds.

## Assumptions

- Berkshire Hathaway keeps the name. Its 10-K filings for 2017 and 2025 and its 10-Q filings for the second and third
  quarter of 2026 use it.
- The line is the investment income of an insurer. The company calls it "Interest, dividend and other investment
  income". It holds no gains and no losses on investments. The name does not say whether the amount is before or
  after the investment expenses.

## Decision

1. **An extension concept maps to a standard concept only through an approved entry.** `EXTENSION_CONCEPTS` in
   `us_gaap::mappings` holds the entries. The project owner approves each one.
2. **One entry is approved:** `InvestmentIncomeInterestDividendAndOther` of the CIK 0001067983 is
   `NetInvestmentIncome`.
3. **An entry holds for one company.** The same name in a filing of another company has no effect.
4. **Only the line sum reads an entry** ([ADR 0171](0171-line-sum-fills-a-line-of-revenue.md)). So a value needs its
   proof: the lines of each group add up exactly to the revenue of the group, and the groups to the revenue of the
   company.
5. **The value names its rule**, `us-gaap/extension/net-investment-income@1`, so a query finds every such value.
6. **A test holds the full list.** A second entry fails it.

## Options Considered

| Option | Investment income of Berkshire Hathaway | Effect on other companies |
| ------ | --------------------------------------- | ------------------------- |
| **A (chosen): an approved entry per company, with the proof of the line sum** | 15,764, 21,825, and 23,261 million USD for 2023 to 2025 | None |
| B: the local name in the alias list, for every company | The same | A company with the same name for another amount gets a wrong value |
| C: no entry | None, the amount stays in "Other revenue" | None |

In the Notes archives `2026_02`, `2026_03`, and `2026_10`, no other filer uses the name.

## Consequences

- If the company renames the concept, the amount goes back to "Other revenue". No wrong value appears, and no check
  reports the change.
- If the company keeps the name and changes what the line holds, the value is wrong, and no check reports it. The
  exact sum proves that the lines fill the revenue, not what each line means.
- The segments get no value from an entry.
- The transform version rises to 36, so the next run reads every company again. The filings of the past need a replay.
- For a request to add another company, an agent reports the case to the owner and adds no entry.

## Amendment 1: The Fuel of a Utility Needs No Entry

| Field | Value |
| ----- | ----- |
| Date | 2027-01-02 |
| Decided by | The project owner approved the rule for the fuel of a utility. The agent of STA-1121 decided where it runs |
| Ticket | [STA-1121](https://linear.app/state-machine/issue/STA-1121), accessed 2027-01-02 |

**Decision.** A fixed name rule gives `FuelAndPurchasedPower` of the utility template its value, also from extension concepts
([ADR 0151](0151-statement-lines-per-template.md), Amendment 10). So this line needs no entry per company. The rule is the one exception to
decision 1.

**Where it runs.** The agent of STA-1121 decided this, and the owner did not. The rule runs for every filing, because resolution does not depend on the template. Gold publishes its value
only for a utility. [STA-957](https://linear.app/state-machine/issue/STA-957), accessed 2027-01-02, must build this limit of gold first.

**The rule is interim.** The owner accepts it as an interim solution, not as the final one.
[STA-1231](https://linear.app/state-machine/issue/STA-1231) (accessed 2027-01-02) looks for a proper replacement: a source or a proof that does not read words of names. The rule ID `us-gaap/filed-sum/fuel-and-purchased-power@1` makes the
values easy to find and to replace.

**What stays:**

- The entry for Berkshire Hathaway is the only one, and it holds for one company.
- Every other line and template needs an approved entry for an extension concept. The rule for fuel is no precedent.
- The filed sum of the capital expenditures reads extension concepts under its own decision
  ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md)).
- For a request to add another company, an agent reports the case to the owner and adds no entry.

## Sources

- The 10-K of Berkshire Hathaway for 2025, accession `0001193125-26-083899`, and for 2017, accession
  `0001193125-18-057033`, read on 2026-12-25.
- The 10-Q for the second quarter of 2026, accession `0001193125-26-341032`, and for the third quarter, accession
  `0001193125-26-452412`, read on 2026-12-25.
- The Notes archives `2026_02`, `2026_03`, and `2026_10` of the raw store, read on 2026-12-25.
