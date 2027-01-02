# ADR 0221: A Closed Group Derives in Each Currency

| Field | Value |
| ----- | ----- |
| Date | 2027-01-02 |
| Decided by | The agent of STA-1185 |
| Ticket | [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2027-01-02 |

## Context

A closed group is a sum whose members are complete, such as equity = equity of the parent + noncontrolling interest. If exactly one
member has no filed value, `core::closed_group` derives it from the others.

Many foreign filers add a translation into US dollars to the newest year. So each member has two values for this period. The rule put
all values of a period together and derived nothing if it found two units. So the newest year of such a company stayed without each
derived figure. For example, Hello Group (CIK 0001610601) files its total equity and its noncontrolling interest for 2025 in yuan and
in US dollars (0001193125-26-183444). Its equity of the parent for 2025 was empty.

A filer can also translate only some lines. Then a member has a value in yuan and none in US dollars. Three members count as zero
if they are absent: the noncontrolling interest, its net income, and the temporary equity. If the filer did not translate one of them,
this zero is wrong in US dollars.

## Assumptions

- A sum that holds in one currency of a filing also holds in its translation. The assumption is false if the derived values of the two
  currencies differ by more than the exchange rate and the rounding explain.

## Decision

1. **A closed group works on each unit of a period on its own.** No rule converts an amount.
2. **If a child that is zero if absent has a filed value only in another unit, the group derives nothing in the first unit.** The
   exchange rate effect is such a child too. A value that `core::dedup` blocks counts as a filed value here, and so does a fourth
   quarter. A value that this rule derives does not count. This is the third exception of
   [ADR 0019](0019-zero-if-absent-in-the-placement.md), Amendment 2.

## Options Considered

Measured on 2027-01-02 with the series step on the Notes files `2026_01` to `2026_06`, on `main` at `5bbe3f26`. The counts cover the
values of the whole company, without dimensions.

| Option | Empty values that get a figure | Companies | Values that change or go away |
| ------ | ------------------------------ | --------- | ----------------------------- |
| **A (chosen): each unit on its own, with decision 2** | 372 | 115 | 0 |
| B: each unit on its own, without decision 2 | 377 | 116 | 0 |
| C: as A, but decision 2 holds for each member | 363 | 108 | 0 |
| D: nothing for a period with two units | 0 | 0 | 0 |

- B fills five more values than A. Three contradict the values in the other currency. For example, Aurora Mobile (CIK 0001737339)
  reports its net income of 2024 in both currencies, and the share of the noncontrolling interest only in yuan (0001104659-26-035657). B
  counts this share as zero in US dollars and gives the net income of all owners as the net income of the parent. The other two are an
  exchange rate effect of zero, where the filer reports an effect in the other currency.
- C leaves nine values of A empty. Eight of them agree with the other currency at the exchange rate. One is the other comprehensive
  income of PDD Holdings for 2025 in yuan (0001104659-26-050727). The ninth value contradicts the other currency. uCloudlink (CIK
  0001775898) reports its net income in Hong Kong dollars only as a rounded amount (0001213900-26-035481).
- D leaves the newest year of these companies empty.

## Consequences

- 189 of the 372 values are in another currency than US dollars.
- The rule reads the series, not one filing. The series job computes each company again for a new `TRANSFORM_VERSION`, so the values need
  no full replay.
- The currency that gold shows changes for no company in the measured files.
- Four of the 372 values are wrong: two of HUYA, one of uCloudlink in Hong Kong dollars, and one of Coda Octopus in euros. Gold shows only
  the one of HUYA in yuan, because it shows each company in one currency, and the other two companies report in US dollars.
- The checks report six more findings:
  - Two `RollForwardMismatch` findings show a wrong new value. HUYA (CIK 0001728190) files its exchange rate effect with the wrong sign
    (0001104659-26-048944), so its change in cash for 2025 is wrong in both currencies. The rule gives the same error for its
    years 2023 and 2024, which have one currency.
  - Two `RollForwardMismatch` findings belong to a right sum. Origin Agritech (CIK 0001321851) has a difference of 27,000 CNY in its own
    statement. Fitness Champs (CIK 0002023796) translates its opening cash at the rate of the year before.
  - One `NegativeOther` and one `Gap` belong to Coda Octopus (CIK 0001334325). It files its balance sheet a second time
    with the unit EUR and the same numbers. So its noncurrent assets for 2025 in euros are wrong, and those in US dollars are right.
- The check of the debt maturities still needs one unit for all its values.

## Sources

- The values of Hello Group: the 20-F 0001193125-26-183444, read on 2027-01-01.
- The counts: a temporary program that ran the series step of each option on the six Notes files and compared the standardized
  facts, on 2027-01-02.

## Amendment 1 (2027-01-02): The Sum of Fitness Champs Is Wrong

"Consequences" says that the change in cash of Fitness Champs (CIK 0002023796) for 2025 is a right sum. This is wrong. The filer reports an effect of
exchange rates of -17 thousand USD (0001493152-26-023516). Its opening cash of 230 thousand, its flows of 1,302 thousand, and an effect of +17
thousand give its closing cash of 1,549 thousand. So five of the 372 values are wrong.

[ADR 0217](0217-two-lines-reverse-the-sign-of-a-pretax-income.md), Amendment 1, corrects the values of HUYA and of Fitness Champs.
The decision of this ADR does not change.
