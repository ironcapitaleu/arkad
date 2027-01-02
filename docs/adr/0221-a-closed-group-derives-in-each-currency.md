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

A filer can also translate only some lines. Then a member has a value in yuan and none in US dollars. Two members, the noncontrolling
interest and its net income, count as zero if they are absent. In US dollars this zero is wrong.

## Assumptions

- A sum that holds in one currency of a filing also holds in its translation. The assumption is false if the derived values of the two
  currencies differ by more than the exchange rate and the rounding explain.

## Decision

1. **A closed group works on each unit of a period on its own.** No rule converts an amount.
2. **If a member has no filed value in a unit but one in another unit, the group derives nothing in the first unit.** A value
   that `core::dedup` blocks counts as a filed value here. A derived value does not count.

## Options Considered

Measured on 2027-01-02 with the series step on the Notes files `2026_01` to `2026_06`, on `main` at `5bbe3f26`. The counts cover the
values of the whole company, without dimensions.

| Option | Empty values that get a figure | Companies | Values that change or go away |
| ------ | ------------------------------ | --------- | ----------------------------- |
| **A (chosen): each unit on its own, with decision 2** | 363 | 108 | 0 |
| B: each unit on its own, without decision 2 | 377 | 116 | 0 |
| C: one derivation per period, and none with two units | 0 | 0 | 0 |

- B gives 14 values more than A, and A gives up eight right ones for six others:
  - Four contradict the values in the other currency. For example, Aurora Mobile (CIK 0001737339) reports its net income of 2024 in
    both currencies, and the share of the noncontrolling interest only in yuan (0001104659-26-035657). B counts this share as zero in US
    dollars and gives the net income of all owners as the one of the parent.
  - Two are an exchange rate effect of zero, where the filer reports an effect in the other currency.
  - Eight agree with the other currency. A wrong figure is worse than an empty one, so these eight stay empty.
- C leaves the newest year of these companies empty.

## Consequences

- 187 of the 363 values are in another currency than US dollars.
- The rule reads the series, not one filing. The series job computes each company again for a new `TRANSFORM_VERSION`, so the values need
  no full replay.
- Four new `RollForwardMismatch` findings, one `Gap`, and one `NegativeOther` appear, because the checks read the new values.
- The check of the debt maturities still needs one unit for all its values.

## Sources

- The values of Hello Group: the 20-F 0001193125-26-183444, read on 2027-01-01.
- The counts: a temporary program that ran the series step of each option on the six Notes files and compared the standardized
  facts, on 2027-01-02.
