# ADR 0219: A Half Agrees With Both Rounded Values

| Field | Value |
| ----- | ----- |
| Date | 2027-01-01 |
| Decided by | The agent of STA-850 |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2027-01-01 |

## Context

A filing can hold two values for one fact: the exact one and a rounded one. `core/dedup/more-precise@1` and other rules of
`xbrl` ask if two values agree. They round both to the precision of the less precise one.

A value can lie exactly half way between two rounded values. The rule rounded such a half to the even digit. Many filers round it away
from zero. For 2025, Apogee Therapeutics (CIK 0001974640) files an operating cash flow of −227,450,000 and −227,500,000 in the 10-K
0001974640-26-000002. The rule rounded the first one to −227,400,000. So the two values had a conflict, and the operating cash flow
stayed empty.

## Assumptions

- A filer rounds a half away from zero or toward zero, and the direction says nothing about the value. In the Notes files `2026_01`
  to `2026_10`, 680 pairs of copies differ by a half. The assumption is false if many such pairs hold two different amounts and not one rounded amount.

| How the filer rounded the half | Pairs |
| ------------------------------ | ----- |
| Away from zero, to the even digit | 306 |
| Away from zero, to the odd digit | 290 |
| Toward zero, to the even digit | 38 |
| Toward zero, to the odd digit | 46 |

## Decision

1. **Two values agree if one way to round a half makes them equal: to the even digit, away from zero, or toward zero.** So a half
   agrees with the rounded value on each side. This holds for each rule that rounds two values and compares them. A rule that compares
   a sum with a total allows half a unit per value, so it already accepts a half.
2. **Inside one filing, the rule still picks rank 0 of the copies.** Across filings, `core/dedup/newest-filing@1` can now keep an older
   confirmed value that differs from the newer one by a half. Such a pair also no longer sets `restated`.

## Options Considered

Measured on 2027-01-02 with the transform of the Notes files `2026_02`, `2026_05`, and `2026_08`, on `main` at
`c8527b61`. The counts cover the values of the whole company, without dimensions.

| Option | Empty values that get a figure | Values that change | Values that go away |
| ------ | ------------------------------ | ------------------ | ------------------- |
| **A (chosen): a half agrees with both sides** | 63 | 0 | 0 |
| B: to the even digit or away from zero | 60 | 0 | 0 |
| C: only away from zero | 60 | 0 | 7 |
| D: only to the even digit | 0 | 0 | 0 |

- A adds agreements and takes none away.
- B leaves the 46 pairs of the last row in conflict. Three more figures stay empty.
- C takes away the agreement of each filer that rounds a half toward zero, to the even digit.
- D leaves each figure of option A empty.

## Consequences

- 62 of the 63 values had a conflict. The other one is the pretax income of Mattel (CIK 0000063276), which a calculation proves from
  the income tax that no longer has a conflict.
- 14 of the 63 values are an income tax, and 7 are a cash balance.
- A rule can also use the new agreement to confirm a value. Three values keep their amount and get the rule ID of a confirmed one.
- Two values that differ by a half and have another cause than rounding now agree too. Their difference is at most half a unit of the
  less precise one. If the less precise value has digits below its precision, as a sum can have, the difference can be almost one unit.
- `TRANSFORM_VERSION` goes to 90. The next series run computes each company again, so the comparisons across filings change then. The
  63 values need a full replay.
- The counts above cover the values of each filing, not the series. In the three files, 4,618 pairs of filings report different amounts
  for one value. Seven of these pairs agree only with the new rule. None of the seven has a confirmed value, so the newest amount stays
  and only `restated` changes. Nobody measured the series of all years.

## Sources

- The two values of Apogee Therapeutics: `num.tsv` of the SEC Notes file `2026_03_notes.zip`, read on 2027-01-01.
- The counts: a temporary program that ran the transform of each option on the three Notes files and compared the candidates, on
  2027-01-02. The pairs of filings come from the same files. The pairs of copies come from `num.tsv` of
  the files `2026_01` to `2026_10`, read on 2027-01-01.
