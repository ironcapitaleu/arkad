# ADR 0132: Share Classes as an Optional Key of Company File Version 3

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-20 ([STA-848 comment `da842265`](https://linear.app/state-machine/issue/STA-848#comment-da842265), accessed 2026-12-20) |
| Date | 2026-12-20 |
| Deciders | The project lead |
| Ticket | [STA-848](https://linear.app/state-machine/issue/STA-848), accessed 2026-12-20 |

## Context

STA-848 adds the count of each class of stock to the company file `companies/{cik}.json`, for the
share classes card of STA-849. The count of a class sits next to the total of shares outstanding of
each balance sheet date, so the new data goes into the `shares` object of the file.

The company file has `schema_version` 3 (ADR 0122). The rule of the gold files says that each
change to a schema raises the version, and that a reader that finds an unknown version shows an
error and no data. The Pages build of the frontend checks the version of each kind of file in the
pointer of the release. So a new version needs a frontend that reads it before gold writes it,
as ADR 0122 did for version 3.

Facts, read on 2026-12-20:

- The frontend parser reads each key of `shares` by name: `period_ends`, `shares_outstanding`, and
  `split_factor`. It reads no other key and fails on no other key
  (`src/lib/company/parseCompanyFile.ts`, function `readShares`, at frontend commit `98c4463`).
- The schema `gold/contract/company.schema.json` sets `additionalProperties` to `false` on
  `shares`. So a file with a key that the schema does not list fails a check against the schema.

In this ADR, an **optional key** is a key that the schema lists but does not require.

## Decision

1. **The company file stays at `schema_version` 3.** The schema lists `classes` as an optional
   key of `shares`. A file with `classes` and a file without it both match the schema.
2. **Gold writes `classes` in each company file.** A company without classes gets an empty list.
   So a reader of the files of one build never needs the case of a missing key.
3. **A reader treats a missing `classes` as an empty list.** A file of an earlier build has no
   `classes`, and it still matches the schema.
4. **This decision covers `shares.classes` only.** A later change to a schema still raises the
   version, unless an ADR says otherwise for that change.

## Amendment 1: A Class Can Have a Negative Count

Date: 2026-12-23. Decided by: the agent of [STA-896](https://linear.app/state-machine/issue/STA-896),
accessed 2026-12-23. Reason: the export of a full gold build in dev failed, because the schema
allowed no class count below 0.

MSA Safety (CIK 0000066570) files its treasury stock as a class with a count of -24,633,081 at
2014-12-31. That count plus its common stock of 62,081,391 is its total of 37,448,310. It was the only
one of 15,314 files that failed the schema.

1. **The schema sets no lower limit for a class count.** The total still has the limit 0.
2. **The company file keeps its `schema_version`.** The frontend parser takes any finite number
   for a class count (`readShareClasses`, at frontend commit `357cd95`), so no reader fails.

| Option | Why |
| ------ | --- |
| **No lower limit (chosen)** | Follows [ADR 0143](0143-share-counts-as-filed.md), Decision 1: no rule drops a class because of its value |
| Gold drops a negative count | Breaks ADR 0143. The other class then shows 62,081,391 shares next to a total of 37,448,310 |
| A new `schema_version` | Needs a frontend that reads both versions first, for a value that each reader already takes |

Consequences:

- A reader can get a negative class count. A chart of the classes must handle it.
- MSA Safety files the same class with a positive count from its 10-K of 2017-02-28 on. The classes
  then add up to more than the total.

Sources:

- The 15,314 files of the gold build `84db85d2` of 2026-12-23 in dev, checked against
  `gold/contract/company.schema.json` with and without the limit.
- `gold.mirror_share_totals` in dev on 2026-12-23, for CIK 0000066570.
- The frontend parser:
  [ironcapitaleu/frontend `357cd95`](https://github.com/ironcapitaleu/frontend/blob/357cd95a386b445d9b7a9eb1be93114b67455578/src/lib/company/parseCompanyFile.ts),
  accessed 2026-12-23.

## Options Considered

Measured on 2026-12-20, on arkad commit `d349234` and frontend commit `98c4463`.

| Option | `schema_version` | A deployed frontend before STA-849 | Order of the releases |
| ------ | ---------------- | ---------------------------------- | --------------------- |
| **A, optional key at version 3 (chosen)** | 3 | Reads the file, and shows no classes | Any |
| B, version 4 with a required `classes` | 4 | Shows an error until it reads version 4 | The frontend first |
| C, a new kind of file per company for the classes | 3 | Reads the company file, and fetches no class file | Any |

- A needs no ordered release. The frontend of STA-849 can merge before or after the gold change.
- B follows the rule of the gold files, but it needs a frontend that reads versions 3 and 4 in
  each deployment before gold writes version 4. It adds a release step for one new key that an
  old reader can skip.
- C adds a second fetch per company page and a second set of files to export and serve, for data
  that belongs to the dates of `shares`.

## Consequences

- The version no longer tells a reader whether a file holds `classes`. A reader checks the key.
- A frontend that does not know `classes` shows no classes and no error.
- The fixtures of `gold/fixtures/` hold `classes` at version 3.
- A later change that a reader cannot skip, such as a new required key, still raises the
  version.

## Open Questions

- If a second optional key comes up, the lead decides whether the gold files take a general rule
  for optional keys. This ADR does not set one.

## Sources

- The frontend parser: `src/lib/company/parseCompanyFile.ts` at
  [ironcapitaleu/frontend `98c4463`](https://github.com/ironcapitaleu/frontend/blob/98c4463dccf498a06ba96e8ed3179f27355eb977/src/lib/company/parseCompanyFile.ts),
  accessed 2026-12-20.
- `gold/contract/company.schema.json` at arkad commit `d349234`.
- ADR 0122, accepted on 2026-12-09.
