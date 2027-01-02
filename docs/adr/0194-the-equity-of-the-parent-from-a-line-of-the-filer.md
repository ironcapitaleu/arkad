# ADR 0194: The Equity of the Parent From a Line of the Filer

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent of STA-1109 |
| Ticket | [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-27 |

## Context

`EquityAttributableToParent` comes from `StockholdersEquity`. If a filing has no such total, the value is the total equity
less `MinorityInterest`. That is wrong if the other owners have elements of their own.

WEC Energy reports 13,613.6 million USD for 2025-12-31, under its own element `TotalCommonShareholdersEquity`. Our value is the
total equity, 14,052.8. It holds 408.8 of noncontrolling interests, under `OtherMinorityInterests`, and 30.4 of preferred
stock of a subsidiary (0000783325-26-000018).

An element of the filer has no published meaning, so no alias can name it.

## Assumptions

- The equity of the parent holds the retained earnings.
- The name or the label of a line says if it belongs to the owners of a subsidiary, as in
  [ADR 0193](0193-the-net-income-of-the-parent-from-its-filed-sum.md).
- The filings of 2026 stand for the filings of other years.

## Decision

1. **A line that the filer named itself counts as the equity of the parent if the calculation linkbase proves it.** One role
   must hold two sums, and the lines of both must give the filed value.
2. **The sum of the line adds the retained earnings.** No line with a value in it names other owners, a
   debt, a liability, or temporary equity. So a total capitalization with
   `LongTermDebtNoncurrent` does not count.
3. **A second sum adds the line, and next to it stand only liabilities and other owners.** The liabilities are the total, the
   current, and the noncurrent liabilities. Treasury stock, other comprehensive income, or preferred stock of the parent next
   to the line stops the rule, because the line is then only a part.
4. **The rule only fills a gap,** and if two lines pass, neither counts.
5. **An element of US GAAP does not count,** also if it passes, such as `MembersEquity`. Its published meaning decides, so
   it belongs in an alias list.
6. **The rule has a module of its own, `core::parent_equity`,** because `add_proven_parts` reads only durations. Its ID is
   `us-gaap/proven-part/equity-attributable-to-parent@1`.
7. **The Notes reader also keeps the sums with `LiabilitiesAndStockholdersEquity` as a total, and the labels of the balance
   sheet.**

## Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): the two sums around the line** | Finds the line of WEC Energy, and leaves out the subtotals of Marsh & McLennan, Viatris, and Estee Lauder before treasury stock |
| B: more elements for the noncontrolling interest, such as `OtherMinorityInterests` | Corrects 408.8 of WEC Energy, but not the preferred stock of 30.4 |
| C: the name of the element | Free text. A name such as "common equity" does not say if the amount is before treasury stock |

**Check of option A.** The code ran on the Notes files of 2026-02 to 2026-08 and 2026-10, before and after. It gives 14 values
of two companies, WEC Energy and Pennant Group. The eight values of WEC Energy change. The six of Pennant Group are the same as the
derived values. No candidate of another rule changes.

## Consequences

- An interest of other owners whose name and labels hold none of the words, such as "Limited partners of the operating
  partnership", counts as equity of the parent. The measured files hold no such case.
- The check for a debt, a liability, or temporary equity reads the name of the element, not its labels. A debt with another
  name inside the line, such as `LongTermNotesPayable`, counts as equity of the parent. The measured files hold no such case.
- A redeemable interest "at redemption value" next to the line stops the rule, so the present value stays.
- Few filers have such a line, so the rule changes few values.
- Sky Harbour and Full Truck Alliance have such a line and get no value from the rule. They report their common stock only
  by class, so the lines do not give the filed value. Their derived value stays.
- The noncontrolling interest of WEC Energy has no filed value, so `core/roll-up` derives it. It then holds the preferred stock
  of the subsidiary too.
- The Notes reader drops all sums of a filing if a kept row of `cal.tsv` is broken. Decision 7 keeps more rows, so a broken
  row in the balance sheet also stops the other rules that read these sums.
- Stored units get the values only after a full replay.

## Sources

- The Notes files `2026_02` to `2026_08` and `2026_10` of the SEC, with their files `cal.tsv`, `pre.tsv`, and `num.tsv`, read on
  2026-12-27.
- The filings 0000783325-26-000018 of WEC Energy, 0001766400-26-000014 of Pennant Group, 0001437749-26-027302 of Sky Harbour,
  0001193125-26-153778 of Full Truck Alliance, 0000062709-26-000258 of Marsh & McLennan, 0001792044-26-000041 of Viatris, and
  0001001250-26-000041 of Estee Lauder.

## Amendment 1 (2027-01-02): A Line Inside the Equity Can Have No Value

Decided by the agent of [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2027-01-02. This amendment changes
decision 1 for one case. The other decisions stay.

**Reason.** Some filers report their common stock only per class of shares. Then a line of the first sum has no value without
dimensions. The lines cannot give the filed value, so the rule stops. The derived value is wrong if the filer also
names the share of other owners itself. Full Truck Alliance prints an equity of its shareholders of 37,676.7 million CNY for 2024
(0001193125-26-153778). Our value is the total equity, 37,692.1. Its own element `StockholderEquityAttributableToNoncontrollingInterest`
holds the other owners.

**Decision.** If a line of the first sum has no value, only the second sum must give its filed value. These conditions hold:

- The first sum still adds the retained earnings, and they have a value.
- No name or label of a line without a value names other owners. No such name holds a debt, a liability, or temporary equity.
- Each other line of the first sum has one value.
- The second sum adds a noncontrolling interest with the weight 1 and a value other than zero. Its name or a label says
  noncontrolling or minority. Its name does not hold "debt", "liabilit", or "temporary". So the line of the filer does not
  hold this interest.

The second sum gives the filed total within the rounding of the values. Only liabilities and other owners stand next to
the line.

**Options.** Measured on 2027-01-02. The code ran on all reports in the Notes files `2026_01` to `2026_06`, before and after the change.

| Option | Result |
| ------ | ------ |
| **A (chosen): the second sum decides** | 7 values of two companies, Full Truck Alliance and Sky Harbour. No other value changes |
| B: the sum of the values per class of shares | Not measured. It needs the values of each class, and the rule reads only values without dimensions |
| C: more elements for the noncontrolling interest | Not measured. The element of Full Truck Alliance is its own, so no list of US GAAP elements can name it |

- The values of Sky Harbour are equal to the derived values, because it reports `MinorityInterest` (0001437749-26-009045).
- **Benchmark.** The comparison read the equity of the parent of each benchmark company. No score falls, and no correct figure
  changes.

**Consequences.**

- In this case, no check compares the lines inside the equity with its filed value. A line inside with a neutral name and no value can
  belong to other owners, such as "Limited partners of the operating partnership". The measured files hold no such case.
- A filer can have a redeemable interest next to the line and a permanent one inside it. If its linkbase leaves the permanent one
  out of the first sum, the line counts with the share of the permanent one. The measured files hold no such case.
- A loan from the other owners can stand next to the line, such as `NotesPayableToNoncontrollingInterest`. Its name holds none of the
  three words, so it counts as the noncontrolling interest. If the first sum leaves out their share, the line counts with it.
- The consequence "Sky Harbour and Full Truck Alliance have such a line and get no value from the rule" no longer holds.
- The noncontrolling interest of Full Truck Alliance still has no value, and the group `equity` counts it as zero. So `check_roll_ups` can give a
  finding for the difference. A finding removes no value.
- `TRANSFORM_VERSION` goes to 92. Stored units get the values only after a full replay.

The program of the measurement is not committed.
