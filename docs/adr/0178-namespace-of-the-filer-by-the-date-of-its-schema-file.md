# ADR 0178: Namespace of the Filer by the Date of Its Schema File

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of STA-1087 |
| Ticket | [STA-1087](https://linear.app/state-machine/issue/STA-1087), accessed 2026-12-25 |

## Context

A filer defines elements of its own in a schema file. The instance names this file, but not the namespace that the file
defines. The parser needs this namespace: it gives the elements of the filer the filing ID as family. The
Notes files, the label file, and the calculation file do the same. If the parser misses the namespace, the facts match
no label and no line of the calculation file.

The SEC names the schema file `<prefix>-<date>.xsd`. Some filers bind their namespace to another prefix. AgeX Therapeutics uses
`AGE` with `age-20231231.xsd` (0001493152-24-011022). Two filings of the sample below use `fil`.

## Assumptions

- The URI of the namespace of a filer ends with the date in the name of its schema file.
- The URI of a standard taxonomy ends with a year or with a date that has hyphens, so it never ends with that date.

## Decision

The parser takes the first match:

1. The namespace whose prefix names the schema file and whose URI ends with the date of the file.
2. The one namespace whose URI ends with that date. If two URIs end with it, none counts.
3. The namespace whose prefix names the file.

## Options Considered

Measured on 2026-12-25 on 80 random 10-K and 10-Q filings of the Notes file `2024q1`.

| Option | Filings with a namespace of the filer |
| ------ | ------------------------------------- |
| **Date first, then the prefix (chosen)** | 80 |
| Prefix, with the same letters in upper and lower case | 78 |
| Prefix only | 73 |

- In each of the 80 filings, exactly one namespace ends with the date. In 73, its prefix also names the file.
- **Prefix first, then the date** finds the same 80. But the prefix of a filer can equal the prefix of a standard taxonomy, such
  as `ecd`. The parser then takes the standard namespace.
- **Read the schema file** gives the namespace as filed. It costs one more download per filing.

## Consequences

- The facts of the filer in an instance have the same family as in the Notes files.
- If the namespace of a filer has no date, and one other URI ends with the date, the parser takes the wrong one
  and gives no finding for it. The sample has no such filing.
- The sample covers one quarter. The finding `UndeclaredFamily` shows the filings that no match covers.
