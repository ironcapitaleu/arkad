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
   each rule that compares two values within their rounding, because all of them use one function.
2. **The value that the rule picks does not change.** It is still rank 0 of the copies.

## Options Considered

Measured on 2027-01-01 with the transform of the Notes files `2026_02`, `2026_05`, and `2026_08`, on `main` at
`a56a5211`. The counts cover the values of the whole company, without dimensions.

| Option | Empty values that get a figure | Values that change | Values that go away |
| ------ | ------------------------------ | ------------------ | ------------------- |
| **A (chosen): both ways count** | 60 | 0 | 0 |
| B: only away from zero | Not measured | Not measured | Not measured |
| C: only to the even digit | 0 | 0 | 0 |

- A adds agreements and takes none away.
- B takes away the agreement of each filer that rounds to the even digit.
- C leaves a correct figure empty.

## Consequences

- 59 of the 60 values had a conflict. The other one is the pretax income of Mattel (CIK 0000063276), which a calculation proves from
  the income tax that no longer has a conflict.
- 14 of the 60 values are an income tax, and 7 are a cash balance.
- A rule can also use the new agreement to confirm a value. Three values keep their amount and get the rule ID of a confirmed one.
- Two values that differ by a half and have another cause than rounding now agree too. Their difference is at most half a unit of the
  less precise one.
- `TRANSFORM_VERSION` goes to 88. Stored units get the values only after a full replay.

## Sources

- The two values of Apogee Therapeutics: `num.tsv` of the SEC Notes file `2026_03_notes.zip`.
- The counts: a temporary program that ran the transform of both commits on the three Notes files and compared the candidates.
