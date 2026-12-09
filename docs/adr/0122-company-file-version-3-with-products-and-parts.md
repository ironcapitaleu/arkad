# ADR 0122: Company File Version 3 With Products and Parts of Segments

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-09 ([STA-824 comment `ed5e3bd5`](https://linear.app/state-machine/issue/STA-824), accessed 2026-12-09) |
| Date | 2026-12-09 |
| Deciders | The project lead |
| Ticket | [STA-824](https://linear.app/state-machine/issue/STA-824) (accessed 2026-12-09) |

## Context

The company file `companies/{cik}.json` has `schema_version` 2. Its `segments` entries take the
`axis` `business` or `geographic`. STA-824 adds two kinds of entry:

- A **product**: the revenue of one product, such as iPhone. A company files it alone, as Apple
  does, or inside one business segment, as Alphabet files its products inside Google Services.
- A **part** of a business segment, the kind `subsegment` of `silver.segment_axes`. It is a piece of
  the segment that holds it.

A product inside a segment and a part both need the member of the segment that holds them. The
frontend checks the version of each file. A reader that finds an unknown version shows an error
and no data (`gold/DESIGN.md`, "Rules for Every File"). The Pages build of the frontend checks the
version of each kind of file in the pointer of the release. So the order of the changes matters.

## Decision

1. **The company file moves to `schema_version` 3.** The field `axis` takes `business`,
   `geographic`, `product`, or `subsegment`. Each entry gains the field `parent_member`, a string or
   `null`. It is required, so a reader never has to tell a missing field from `null`.
2. **`companies.json` and `screener.json` stay at version 2.** Their schemas do not change.
3. **The frontend reads both versions before gold writes version 3.** The parser of the frontend
   reads company files of versions 2 and 3, and its Pages build accepts company files of versions 2
   and 3 ([ironcapitaleu/frontend#490](https://github.com/ironcapitaleu/frontend/pull/490),
   accessed 2026-12-09). It shows the new entries as
   [frontend ADR 0027](https://github.com/ironcapitaleu/frontend/blob/dev/docs/adr/0027-products-on-the-switch-parts-in-their-own-view.md)
   (accessed 2026-12-09) decides.

## Options Considered

| Option | Version | Older readers | Entries without a parent |
| ------ | ------- | ------------- | ------------------------ |
| **A, version 3 with a required `parent_member` (chosen)** | 3 | Show an error until they read version 3 | Hold `null` |
| B, version 2 with an optional `parent_member` | 2 | Read the file, and show products and parts as segments | Lack the field |
| C, products and parts in a new section of the file | 3 | Show an error until they read version 3 | No field |

- A keeps one list of entries, and its schema says each field of each entry.
- B breaks the promise that each change raises the version. A reader of version 2 lists a part
  next to its segment and counts its revenue twice.
- C needs a second list with the same arrays and a second rule for the order of entries.

## Consequences

- The release that first holds version 3 needs the frontend of #490 in each deployed frontend. Without it, the
  Pages build stops at the check of the version.
- The fixtures of `gold/fixtures/` move to version 3. Each of their entries holds
  `"parent_member": null`, because the six fixture companies hold no product or part in them yet.
- The frontend copies the fixtures again to test against version 3 (STA-825).

## Sources

- `gold/contract/company.schema.json` at the merge commit of STA-771 (#902).
- The frontend parser of versions 2 and 3,
  [ironcapitaleu/frontend#490](https://github.com/ironcapitaleu/frontend/pull/490) (accessed
  2026-12-09).
