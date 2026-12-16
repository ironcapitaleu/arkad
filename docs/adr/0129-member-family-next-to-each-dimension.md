# ADR 0129: Silver Keeps the Family of Each Member

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-16 ([STA-770 comment `5f4d567c`](https://linear.app/state-machine/issue/STA-770#comment-5f4d567c), accessed 2026-12-16). Amendment 1 accepted by the project lead on 2026-12-16 ([STA-770 comment `05facc4f`](https://linear.app/state-machine/issue/STA-770#comment-05facc4f), accessed 2026-12-16) |
| Date | 2026-12-16 |
| Deciders | The project lead |
| Ticket | [STA-770](https://linear.app/state-machine/issue/STA-770), accessed 2026-12-16 |

## Context

Gap 6 of [ADR 0113](0113-gold-reads-standardized-values-from-silver.md): both parsers cut the
prefix of each member, so silver cannot tell a member of US GAAP from a member that a company
defines itself. Alphabet reports its class C shares twice on `ClassOfStock`: as `CommonClassC` of
US GAAP and as its own `CapitalClassC`, with the same value. Gold drops `CapitalClassC` by name.
The total of shares of [ADR 0128](0128-share-total-as-a-standardized-fact.md) must drop it
without a name.

**Member family**: the namespace family of a member, as a concept has one in `concept_family`:
`us-gaap`, `srt`, or `dei` for a member of a declared taxonomy, and the accession number of the
filing for a member that the company defines.

**Extension class**: a member of `ClassOfStock` whose family no plug-in of the registry declares.

Both parsers can know the family. The instance parser reads the prefix of each member and can
resolve it as it resolves the prefix of a concept. The Notes reader looks up the `tag.tsv` row of
each member, the filing's own row first, so a custom row gives the accession number and a standard
row gives its `version`.

## Decision

1. **Each pair of an as-is fact carries the family of its member.** The family sits next to the
   axis and the member, in a nullable field. A typed member, or a member without a tag row, has no
   family.
2. **The family is not part of the value key.** `Dimensions` and `FactKey` keep the axis and the
   member only, so the dedup, the candidates, and the standardized facts do not change.
3. **Silver stores the family in `as_is_facts` only.** The dimension struct of `as_is_facts` gains
   the field `member_family`. No other dataset changes.
4. **The class sum drops an extension class that copies a standard class.** In one filing, entity,
   and date, an extension class drops out if a class of a declared family has the same class letter
   and the same value. The class letter is the capital right after `Class` in the member name.
   An extension class with another value, or with no letter, stays. The rule becomes
   `core/share-total/class-sum@2`.
5. **The transform runs again.** `TRANSFORM_VERSION` goes up by one. A full replay gives older
   filings the family and the new sum. The project lead decides when the replay runs.

## Amendment 1: The Family Sits in Its Own Column

Date: 2026-12-16.

### Why

Decision 3 puts the family into the struct of `dimensions`. A new field in that struct changes the
bytes of every query and view that reads `dimensions`. Gold builds keys with
`TO_JSON_STRING(dimensions)` in `mirror_standardized_facts.sql`, so each key would change, and
`segments.sql` reads the struct as well.

### Decision

`as_is_facts` holds the family in its own column, `member_families:
list<struct<axis: utf8, family: utf8>>`, next to `dimensions`. An axis without a family has no
pair. The struct of `dimensions` does not change. Decision 3 holds in every other part: no other
dataset changes.

### Consequences

- Gold and the views that read `dimensions` keep their bytes.
- A reader that needs the family of a member joins the two lists on `axis`.

## Options Considered

Measured on 2026-12-16 on the branch of STA-769 at `65237920`.

| Option | Source of the family | Schema change | Exact |
| ------ | -------------------- | ------------- | ----- |
| **A (chosen): the family next to each pair** | The filing | One field in `as_is_facts` | Yes |
| B: the prefix in the member text, as `goog:CapitalClassC` | The filing | Every member value changes | Yes |
| C: a member counts as standard if the US GAAP release lists it | The vendored release | None | No |

- A stores a fact that the filing states, and keeps the member text that gold, the segment rules,
  and the member labels read.
- B changes every member value, so `segments.sql`, the member labels, and the company files break.
- C guesses. A company member that reuses a US GAAP name counts as standard, and a member of a
  newer release than the vendored one counts as an extension.

On the duplicate rule: a match on the value alone drops a real class whose count equals another
class, so the rule also needs the class letter, as ADR 0113, row 6, says.

## Consequences

- Gold reads one total per filing and date that holds each class once, and names no member
  (STA-772).
- A later rule can read the family of a member, for example to tell a company segment from a
  segment of the taxonomy.
- `as_is_facts` holds a few bytes more per row with dimensions.
- The class letter rule misses a duplicate whose name has no `Class` letter. That class stays, so
  the total can be too high but never too low.

## Open Questions

- When the full replay runs. The project lead decides, together with the replay of ADR 0128.

## Sources

- `xbrl/src/adapter/edgar/instance/document.rs:194-200` and `:255-280`, at `65237920`: the instance
  parser cuts the prefix of each member.
- `sec/src/lib/shared/notes_reader/mod.rs:165-192`, at `65237920`: the Notes reader finds the tag
  row of each member, the filing's own row first.
- `sec/src/lib/datasets/implementations/as_is_fact_row/schema_v1.txt`, at `65237920`: `dimensions`
  holds `axis` and `member` only.
- `gold/sql/shares.sql:37-47`, at `65237920`: gold drops `CapitalClassC` by name.
- [ADR 0113](0113-gold-reads-standardized-values-from-silver.md), "Gaps", row 6.
- [ADR 0128](0128-share-total-as-a-standardized-fact.md), "Decision".
