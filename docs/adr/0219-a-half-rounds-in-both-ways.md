# ADR 0219: A Half Rounds in Both Ways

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

- A filer rounds a half to the even digit or away from zero. A filing that rounds a half toward zero, to an odd digit, shows that this is
  false.

## Decision

1. **Two values agree if they are equal after rounding both to the even digit, or after rounding both away from zero.** This holds for
   each rule that rounds two values and compares them. A rule that compares a sum with a total allows half a unit per value, so it
   already accepts a half.
2. **Inside one filing, the rule still picks rank 0 of the copies.** Across filings, `core/dedup/newest-filing@1` can now keep an older
   confirmed value that differs from the newer one by a half. Such a pair also no longer sets `restated`.

## Options Considered

Measured on 2027-01-01 with the transform of the Notes files `2026_02`, `2026_05`, and `2026_08`, on `main` at
`a56a5211`. The counts cover the values of the whole company, without dimensions.

| Option | Empty values that get a figure | Values that change | Values that go away |
| ------ | ------------------------------ | ------------------ | ------------------- |
| **A (chosen): both ways count** | 60 | 0 | 0 |
| B: only away from zero | Less than A | Not measured | More than 0 |
| C: only to the even digit | 0 | 0 | 0 |

- A adds agreements and takes none away.
- B takes away the agreement of each filer that rounds to the even digit. In the Notes files of 2026, 680 pairs of copies differ by a
  half. 306 of them agree in both ways, 290 only away from zero, and 38 only to the even digit.
- C leaves a correct figure empty.

## Consequences

- 59 of the 60 values had a conflict. The other one is the pretax income of Mattel (CIK 0000063276), which a calculation proves from
  the income tax that no longer has a conflict.
- 14 of the 60 values are an income tax, and 7 are a cash balance.
- A rule can also use the new agreement to confirm a value. Three values keep their amount and get the rule ID of a confirmed one.
- Two values that differ by a half and have another cause than rounding now agree too. Their difference is at most half a unit of the
  less precise one.
- `TRANSFORM_VERSION` goes to 88. The next series run computes each company again, so the comparisons across filings change then. The
  60 values need a full replay.
- The counts above cover the values of each filing, not the series. In the three files, 4,618 pairs of filings report different amounts
  for one value. Seven of these pairs agree only with the new rule. None of the seven has a confirmed value, so the newest amount stays
  and only `restated` changes. Nobody measured the series of all years.

## Sources

- The two values of Apogee Therapeutics: `num.tsv` of the SEC Notes file `2026_03_notes.zip`, read on 2027-01-01.
- The counts: a temporary program that ran the transform of both commits on the three Notes files and compared the candidates, on
  2027-01-01. The pairs of copies and of filings come from the same files.
