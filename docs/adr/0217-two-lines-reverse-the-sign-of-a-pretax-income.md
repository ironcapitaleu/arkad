# ADR 0217: Two Lines Reverse the Sign of a Pretax Income

| Field | Value |
| ----- | ----- |
| Date | 2026-12-29 |
| Decided by | The agent of STA-1185 |
| Ticket | [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-29 |

## Context

Many companies without an income tax show no pretax income on the income statement. They report it only in the tax note. Some of them
give the loss there as a positive amount, because the note says "loss before taxes". The product then shows a profit for a company
with a loss. Arbe Robotics is an example, with 46,421 thousand USD for 2025 (0001213900-26-035653).

The rest of the same filing contradicts the amount. The operating income and the net income are both losses.

## Assumptions

- If the operating income and the net income have the same sign, both are right. This can be false. A company with a small operating profit and a
  large interest cost can file its net loss as a positive amount. The rule then turns a right loss into a profit. No filing of the six months does this. The rule turns
  a loss into a profit for two companies, and other lines prove both profits. Regentis Biomaterials reports 1.72 USD per share for 2024. Its
  operating income of 932 thousand and its financial income of 3,869 thousand add up to 4,801 thousand (0001213900-26-019917). Huize reports 0.07 CNY per
  share for 2023 (0001193125-26-175067).
- The filings of January to June 2026 stand for the filings of other months.

## Decision

1. **A filed pretax income gets the other sign if two tests pass.** The operating income and the net income both have the other sign.
   The reversed amount less the income tax is the net income, within the rounding of the three values and within 1% of the amount.
2. **A missing income tax counts as zero.** Most of these companies pay none. The second test stops the rule if this is false.
3. **A missing operating income stops the rule.** ALR Technologies reports a negative pretax income and a positive net income of the same
   amount (0001903596-26-000182). Its filing cannot show which of the two is wrong.
4. **The value has its own rule,** `us-gaap/reversed-sign/pretax-income@1`, or `@2` for a part. The reader of a company file sees that the
   sign is not the filed one.

## Options Considered

The options ran as a script on the Notes files of January to June 2026.

| Option | Result |
| ------ | ------ |
| **A (chosen): two lines decide, and the amounts add up** | Changes 37 periods in 19 filings of 18 companies |
| A without the limit of 1% | Also changes Dana for March 2025. It rounds to tens of millions, and its net income holds a discontinued operation (0001437749-26-017296) |
| B: the net income alone decides | Also changes right values. Guochun International, Eva Live, and two more companies report a net loss as a positive amount (0001765048-26-000009, 0001493152-26-023770) |
| C: remove the value | Leaves the line empty if the company reports no tax, although the filing proves the amount |

All 37 periods were read one by one. In each one, only the pretax income has the wrong sign.

## Consequences

- The company file shows these values with the opposite of the filed sign. Most of them become a loss. Those of Regentis Biomaterials and Huize
  become a profit. The list of filed facts next to each value still has the filed sign, and the text of
  the rule explains the difference.
- A fourth quarter from a reversed year has no provenance, because its filed facts do not add up to it.
- A reversed proven part has the same rule as another reversed part. So a year and nine months of two bases can give a fourth quarter there. The
  measurement did not count this case.
- The rule does not correct a net income with the wrong sign.
- **Benchmark.** The comparison read the pretax income of each benchmark company. No score falls, and no correct figure changes.
- `TRANSFORM_VERSION` goes to 84. Stored units get the values only after a full replay.

## Open Questions

- The net income and the operating income can also have the wrong sign. The same three lines can prove it.

## Sources

- SEC Financial Statement and Notes data, `2026_01` to `2026_06`, read on 2026-12-28.
