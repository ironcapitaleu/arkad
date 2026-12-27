# ADR 0189: The Filer of a Combined Report by Its Cover Page and Values

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1114 |
| Ticket | [STA-1114](https://linear.app/state-machine/issue/STA-1114), accessed 2026-12-26 |

## Context

Two or more registrants can file one **combined report**, such as a holding and its subsidiary. Some of these reports give
every statement under a member of the legal entity axis, and none without a member. Silver reads only values without this
axis, so the filer gets no statement.

The 10-Q of Cinemark Holdings 0001193125-26-199037 gives its statements under `Cnk` and those of its subsidiary under `Cusa`.
The 10-K of Tanger 0001628280-26-012252 does the same with `TangerInc` and `TangerPropertiesLimitedPartnership`.

The filer chooses the names of the members, and no element says which member is the filer. The choice binds the crates `xbrl`
and `sec`, silver, and gold.

## Assumptions

- The facts of the cover page without a member describe the filer.
- If a value stands both without a member and under members, the value without a member is the value of the filer.

## Decision

1. **The filing must prove which member is the filer.** Otherwise no fact changes, and the values stay empty.
2. **Two proofs count: the cover page and the values.** One proof is enough. If they name different members, there is no
   proof. The CIK without a member must be the CIK of the filer.
   - Cover page: at least one member with total assets is another registrant, by its CIK or its name. Exactly one other
     member with total assets remains.
   - Values: at least two values other than zero stand without a member and under two or more members with total
     assets, and equal the value of one member alone. All of them name the same member, and it is no other registrant.
3. **The cover page must name another registrant, and at least half of the comparable values must agree.** A value is
   comparable if it stands without a member and under this member. Two zeros do not count. If no value is comparable,
   this limit does not apply.

   A filing of one registrant can give the column of its parent alone in a note. This column can share the equity
   and the net income with the consolidated statements, but not most other values.
4. **No line total or parts total adds a value without a member to a value of the member.** The two lines can show one amount. For example, the
   10-Q of MGE Energy 0001161728-11-000034 gives one issue of debt of 30 million USD under two elements, one of them under
   its member. If an amount for a line of a sum stands only without the member, the other lines of the sum keep the member.
   A zero does not count. An upper line and the part that it replaces do not count either, because no sum adds both.
5. **The rule runs only if the filing reports total assets under members alone.** Every other filing keeps its facts.
6. **The as-is layer and the inputs of a candidate keep the member.** So each input names a fact as filed.

## Options Considered

Measured on 2026-12-26 on the 46 combined reports without total assets in 7 Notes files, from `2011q3` to `2026_05`.

| Option | Result |
| ------ | ------ |
| **Cover page or values (chosen)** | 29 filings of 13 companies gain 2,769 values. 5 change, 0 are lost |
| Cover page only | Misses the 10-K of Cinemark 0001193125-26-056015. Its cover page names `Cusa`, its statements `CinemarkUsaInc` |
| Values only | Misses filings with no value outside the members, such as 0000910606-11-000018 |
| Cover page or values, also if the cover page names no other registrant | 5 more filings gain values: four of WGL Holdings and the 10-K of CBL for 2013. Nothing shows that the filing has two registrants, so the column of a parent alone can pass |
| One different value rejects the member | Loses the 10-K of Cinemark 0001193125-26-056015. It agrees in 79 values and differs in one |
| Also add the two kinds of lines in one sum | Doubles the debt issued by MGE Energy, 60 instead of 30 million USD. It is the only such sum in the 46 filings |
| The sum takes only the lines of the member | Also gives 30 million USD for MGE Energy. It can change a present figure, and about 380 filings are not measured. STA-1138 tracks it |
| Name of the member, such as `ParentCompany` | A guess. `Cnk` and `TangerInc` are names of the filer |
| The member with the highest total assets | A guess. A subsidiary can have more assets. `CinemarkUsaInc` has 4,472.0 million USD, `Cnk` 4,433.9 million |

In 12 of the 46 filings, values without a member name a member. Each of these values names the filer.

## Consequences

- Cinemark and Tanger get statements again. The operating cash flow of Tanger for 2025 is 295.4 million USD.
- 17 of the 46 filings give no proof and stay empty, such as the funds, WGL Holdings, and Tanger from 2011 to 2014.
- The limit of half stopped none of the 46 filings. It guards against a case that these filings do not show.
- **Known limit.** If an amount for a line of a sum stands only without the member, the sum holds only such lines. It can
  then be too low. The value is the one from before this decision. [STA-1138](https://linear.app/state-machine/issue/STA-1138),
  accessed 2026-12-27, measures more filings.
- Gold shows such a value without its filed lines, because `mirror_filed_amounts` holds only facts without dimensions.

## Sources

- Notes data sets in the raw bucket, read on 2026-12-26.
