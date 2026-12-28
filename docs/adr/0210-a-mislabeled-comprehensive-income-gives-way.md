# ADR 0210: A Mislabeled Comprehensive Income Gives Way

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The project lead asked for the fix of STA-1179. The agent of the session chose the rule |
| Ticket | [STA-1179](https://linear.app/state-machine/issue/STA-1179), accessed 2026-12-28 |

## Context

The comprehensive income is the net income plus the other comprehensive income. Some filers put the element of the
other comprehensive income, `OtherComprehensiveIncomeLossNetOfTax`, on the line of the comprehensive income. We then
showed the total as the other comprehensive income.

Three filings show the error in their own labels:

| Filing | Label of the line with `OtherComprehensiveIncomeLossNetOfTax` | Net income | Value of the line |
| ------ | ------ | ------ | ------ |
| Beazer Homes, 0000915840-15-000030, fiscal year 2015 | "Comprehensive income (loss)" | 344.09 million USD | 345.37 million USD |
| Xencor, 0001558370-15-001384, second quarter of 2015 | "Comprehensive loss" | -8.87 million USD | -8.92 million USD |
| Kindred Biosciences, 0001561743-16-000072, second quarter of 2016 | "Comprehensive loss" | -4.95 million USD | -4.93 million USD |

The opposite error also exists: a filer puts the element of the comprehensive income on the line of the other
comprehensive income. The two values are then equal too, but the comprehensive income is wrong. A rule must tell the two
errors apart.

## Assumptions

- The net income of a filing is correct. A filing with a wrong net income and a correct other comprehensive income near
  it shows that this is false.
- A comprehensive income within 25% of the net income is a total and not the other comprehensive income. If a filer puts
  the element of the total on an other comprehensive income of that size, this is false for the filing.

## Decision

1. **An other comprehensive income gives way if it equals the comprehensive income or the net income, and the sum does not
   fit.** The sum is the net income plus the value. It fits if any filing reports it as the comprehensive income of the
   period. "Equal" means within 0.1%, the tolerance of the roll-up check.
2. **The rule needs one more proof.** Either the comprehensive income is within 25% of the net income, or another filing
   gives an other comprehensive income that fits.
3. **A value never gives way only because it equals another value.** If the net income is zero, the other
   comprehensive income is the comprehensive income. The sum fits, and the value stays.
4. **The rule runs across filings, before `core/dedup/newest-filing@1`.** If another filing has a correct value, it counts.
   Otherwise `core/roll-up/comprehensive-income@1` derives the value from the two other lines.
5. **No company has a rule of its own.**

## Amendment 1: The Nine Months of a Mislabeled Year Give Way

Date: 2026-12-28. Decided by the project lead for the nine months. The agent of
[STA-1179](https://linear.app/state-machine/issue/STA-1179), accessed 2026-12-28, chose the tests. It adds to decision 2 and
answers the open question.

**Reason.** Decision 1 corrects a year if a later filing gives the comprehensive income. The nine months of the same
filer often hold a total too, but no filing gives their comprehensive income. The fourth quarter is the year less the nine
months, so it became the negative of a total. M&T Bank (0001193125-12-454853, 0001193125-15-056342) had -743 million USD
for the fourth quarter of 2012, from 116 million for the year less 860 million for the nine months.

**Decision.** An other comprehensive income within 25% of the net income also gives way if its sum fits no filing and one of
these holds:

1. It is the first nine months of a year with a mislabeled total.
2. Another filing has a mislabeled total for the same period.

If a filing gives the comprehensive income of the period, it must have the sign of the value and be within 25% of the net
income of a filing. Without these two tests, a wrong digit in 0001493152-23-021506 and a wrong sign in
0001213900-16-011299 made figures worse.

If no filing gives the comprehensive income of the nine months, the nine months and the fourth quarter stay empty.

**Effect.** Measured on 2026-12-28 on the `candidates` dataset of `development`. The rules before and after this amendment ran
on all values of the five income lines.

- 78 values of nine months become empty. Each one is within 21% of the net income. The comprehensive income that a rule had
  derived from it, about twice the net income, becomes empty too.
- 18 derived fourth quarters become empty. Of the 16 quarters in "Consequences", 13 are now empty. Two stay because they are
  correct. In the last one, 0001662574 for 2017, no filing gives a comprehensive income, and the value moves by less than 1%.
- 25 values of the other comprehensive income get another value, and each one is closer to the correct value. Seven are
  still not exact. 0001368622 for its fiscal year 2015 is still a total. For 0000924805, 0000937556, 0001547996, and
  0001648636, the roll-up subtracts a restated net income from an older total.
- No period gets a new difference between the three lines.
- `TRANSFORM_VERSION` goes to 76.

**Open question.** Can a quarter or a half year give way too if the year of the same filer is mislabeled? Many of them are
near the net income. A measured count of correct values that such a rule drops answers it.

## Options Considered

Measured on 2026-12-28 on the `candidates` dataset of `development`: 523,948 values without dimensions of 6,880
entities. 3,679 values of 569 entities equal the comprehensive income or the net income, and their sum does not fit the
values of their own filing. For some of them, another filing decides which value is wrong.

| Option | Values that give way | Entities | Another filing proves the value wrong | Another filing proves the comprehensive income wrong |
| ------ | ------ | ------ | ------ | ------ |
| **Within 25%, or a value that fits in another filing (chosen)** | 2,433 | 465 | 368 | 0 |
| Within 25% only | 2,339 | 452 | 273 | 1 |
| Every value | 3,679 | 569 | 368 | 196 |

The chosen option compares the sum with the comprehensive income of every filing. The two other options compare it only
with the values of the filing. So the chosen option keeps one value that "Within 25% only" drops.

- **The limit of 25%.** Up to 25%, other filings prove 262 values wrong that equal the comprehensive income, and
  prove the comprehensive income wrong once. From 50% to 75%, the counts are 10 and 13. So a larger gap alone proves
  nothing.
- **Within 25% only** made one correct fourth quarter wrong: the entity 0000897077 for 2017. Its report
  0000897077-20-000011 gives the total for the year, 40% above the net income. The reports 0000897077-18-000010 and
  0000897077-19-000012 give the correct value.
- **Every value** drops correct values. An example is 56,393 thousand USD of the entity 0000889331 for the third quarter of
  2024. The filing 0000889331-24-000191 has the correct total, and 0001628280-25-047026 repeats the other comprehensive
  income as the total.

**Effect.** The old and the new series rules ran on all values of the five income lines of these entities.

- 2,062 values of the other comprehensive income at 430 entities change, and 123 of them become empty. Of these, 109 are
  fourth quarters that a rule had derived from a wrong value. For the other 14, no rule can derive a value.
- No filed value whose sum fits changes.
- Periods in which the three lines differ by more than 0.5% and 1 million fall from 11,128 to 9,686, and no period gets
  such a difference.
- 106 comprehensive incomes, one net income, and one net income of the parent become empty or change with it, because a rule
  had derived them from the wrong value. 16 more comprehensive incomes get another derived value.

## Consequences

- With the changed values, the data check `comprehensive_income_mismatch` on the public figures of 2026-12-28 falls from
  794 to 683 companies, and from 2,474 to 1,961 periods.
- A value stays if no filing gives the comprehensive income, because nothing proves it wrong.
- A value stays if the gap is larger than 25% and no other filing gives a value that fits.
- If the rule corrects a year and the nine months stay wrong, the derived fourth quarter is wrong. In 16 such quarters of 15
  entities, the old value came from two wrong amounts, and the new one comes from other amounts. It can be further from the
  correct value. An example is the entity 0000036270 for 2012.
- `TRANSFORM_VERSION` goes to 71, so the next series run computes every company again.

## Open Questions

- Can the nine months give way too if the year of the same filer is mislabeled? A measured count of correct nine
  months that such a rule drops answers it.

## Sources

- The dataset `candidates` of the project `arkad-dev-516509`, read on 2026-12-28. The scripts were not committed.
- The labels of the three filings, from `pre.tsv` in the Financial Statement and Notes files of the SEC for 2015q3, 2015q4,
  and 2016q3, read on 2026-12-28 from the raw store of the same project.
- The company files of the release `c378356a` of 2026-12-28.
