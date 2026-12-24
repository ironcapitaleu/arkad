# ADR 0168: The Provenance of a Value Is an Optional Key of the Company File

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-1016. The project owner asked in the chat for a provenance that every user can check |
| Ticket | [STA-1016](https://linear.app/state-machine/issue/STA-1016), accessed 2026-12-24 |

## Context

A user must be able to check each value of a chart against the filings, and then agree or disagree with the
calculation. The first values are the operating cash flow, the capital expenditures, and the free cash flow.

A new gold table, `line_facts`, will name the filed facts behind each value and the facts that the value leaves
out ([STA-1015](https://linear.app/state-machine/issue/STA-1015), accessed 2026-12-24). The company file must carry them to the frontend. The choice binds the SQL that
writes the file ([STA-1008](https://linear.app/state-machine/issue/STA-1008), accessed 2026-12-24), the export,
the frontend ([STA-1009](https://linear.app/state-machine/issue/STA-1009), accessed 2026-12-24), and each later
line with a provenance.

## Assumptions

- The parser of the frontend reads each key by its name and ignores an unknown key. ADR 0132 read this in
  the code on 2026-12-20.
- Cloudflare Pages serves at most 20,000 files per site. The release holds about 15,300 company files.

## Decision

1. **The company file gets the optional key `provenance`.** `schema_version` stays 4, as ADR 0132 and
   ADR 0144 did for their keys.
2. **The section names every fact with its accession number**, so a user finds it in the filing.
3. **The section also names the facts that do not count, each with a reason.** A user who disagrees with a
   rule sees what the rule left out.
4. **The formula and the reason of a rule are texts in `files.sql`.** STA-1008 adds the texts, and a
   test that fails if a rule of `xbrl` for these lines has no text.
5. **The export recalculates each value from its facts.** If one differs, the release stops. The release also
   stops if an entry names one fact twice or no fact, or if a value has two entries.
6. **A value whose facts gold cannot name has no entry.** Gold never shows an uncertain origin.

## Options Considered

| Option | Files per release | Effect |
| ------ | ----------------- | ------ |
| **A key in the company file (chosen)** | About 15,300 | One request gives the values and their facts |
| One more file per company | About 30,600 | Above the limit of Cloudflare Pages |
| Schema version 5 | About 15,300 | The frontend must read version 5 before gold writes it. The new key breaks no reader, so the step has no use |

## Consequences

- A row of `facts` takes about 110 bytes of JSON, and an entry of `values` about 190 bytes. `statement_lines`
  holds about 587,000 values of the two lines, from 668,000 standardized facts. With the facts that are left
  out, the estimate is 1 million rows of `facts`. So the files grow by an estimate of 0.22 GB in total, from
  0.45 GB, before compression. A company with 13 years and 52 quarters gets about 40 KB more.
- A new line needs its concept in `mirror_standardized_facts.sql`, its elements in `refresh_mirror.sql`, its
  left-out facts in `line_facts.sql`, and the texts of its rules in `files.sql`.
- When STA-1008 writes the key, `as_of` must follow `as_is_facts` too, because the files then show amounts of
  that dataset.

## Open Questions

- The size is an estimate. The first release with the key gives the measured size.

## Sources

- [ADR 0132](0132-share-classes-in-company-file-version-3.md) and
  [ADR 0144](0144-one-concept-per-filed-share-count.md): the optional keys.
- [ADR 0167](0167-filed-amounts-from-the-as-is-facts.md): the source of the amounts.
- The bytes: one row and one entry of the JSON text that the draft of STA-1008 writes, on 2026-12-24. The count: `statement_lines` in
  development on the same day.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the limit of Cloudflare Pages.
