# ADR 0169: The Full Name of a Segment Is an Optional Key of the Company File

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-1018. The project owner asked in the chat for the full name of each segment on the site |
| Ticket | [STA-1018](https://linear.app/state-machine/issue/STA-1018), accessed 2026-12-24 |

## Context

Gold cuts the `name` of a segment to 24 characters, so it fits the label of a chart. In the release of
2026-12-24, 16,708 of 69,259 entries have a cut name, in 4,109 companies. The company file holds no other name.
So the site cannot show the whole name in a table or on hover. The choice binds the SQL that writes the file, the
schema, and the frontend.

## Assumptions

- The parser of the frontend reads each key by its name and ignores an unknown key. ADR 0132 read this in the
  code on 2026-12-20.

## Decision

1. **Each entry of `segments` gets the optional key `full_name`.** It holds the name before the cut.
   `schema_version` stays 4, as ADR 0168 did for `provenance`.
2. **`name` keeps its limit of 24 characters.** A reader with room for 24 characters only takes `name`. Every
   other reader takes `full_name`.

## Options Considered

| Option | Effect |
| ------ | ------ |
| **A second key (chosen)** | No reader breaks. A reader picks the name that fits the place |
| Drop the limit of `name` | A reader that relies on the limit gets labels that do not fit |
| The frontend builds the name from `member` | The rule for a name exists in two places. A filed label that differs from the member is lost |

## Consequences

- An entry grows by about 40 bytes, so a release grows by about 3 MB before compression.
- A file of an earlier build has no `full_name`. A reader then shows `name`.

## Sources

- The counts: the company files of the release of 2026-12-24, build `fae0a591`.
- [ADR 0132](0132-share-classes-in-company-file-version-3.md) and
  [ADR 0168](0168-provenance-in-the-company-file.md): the optional keys.
