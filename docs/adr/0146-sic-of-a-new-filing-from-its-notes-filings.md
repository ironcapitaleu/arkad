# ADR 0146: The SIC of a New Filing Comes from the Notes Filings of Its Company

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The agent of STA-914 |
| Ticket | [STA-914](https://linear.app/state-machine/issue/STA-914), accessed 2026-12-22 |

## Context

A new filing comes from its XBRL instance, which holds no SIC, the industry code of the SEC. Silver
takes the SIC from the stored `submissions` file of the company. The scheduled runs fetch no
`submissions` file ([ADR 0104](0104-no-submissions-in-the-scheduled-runs.md)), so a filing has no
SIC if no earlier run stored the file. That ADR leaves one question open: what to do when a consumer
needs the SIC.

That consumer exists. The rules of [ADR 0142](0142-industry-template-per-filing.md) read the SIC to
give each filing its industry template. A filing without a SIC can get the wrong template. The 10-Q of
J. W. Mays of 2026-12-10 is one: the company owns real estate, and the filing has no SIC.

A Notes filing is a filing that silver reads from a Notes file, the quarterly or monthly ZIP of the
SEC. Each of its rows holds the SIC as the SEC gives it in that file.

## Assumptions

- A company rarely changes its SIC. 199 companies changed it from 2025-09-01 to 2026-12-22.
- The Notes units of `filings` stay small. They are 13 MB in 79 parts, and each day unit reads all of
  them.
- `submissions` files stay out of the scheduled runs, as ADR 0104 decides.

## Decision

1. **A stored `submissions` file with a SIC wins.** Its SIC is the value on the day of the fetch.
2. **Otherwise the filing takes the SIC of the latest Notes filing of its company.** That filing has a
   SIC, and its filed date is on or before the day of the unit. If two Notes units hold it, the
   quarterly one gives the SIC.
3. **The `sic_*` columns name the Notes file.** `sic_source_key` starts with `sec/notes/` instead of
   `sec/submissions/`, so a reader can tell the two sources apart. The schema stays the same.
4. **The Notes file is an input of the day unit.** So a rerun after a new Notes file writes the
   day again if that file gives a SIC of the day. `transform_version` stays the same, because each
   changed row has a new input.

## Options Considered

Measured on 2026-12-22 on the raw store and the silver store of `arkad-dev-516509`. Of 5,416 filings
of the daily path, 475 have no SIC.

| Option | SEC requests | Data to read per day unit | Filings that get a SIC |
| ------ | ------------ | ------------------------- | ---------------------- |
| **A (chosen): the Notes units of silver `filings`** | 0 | 13 MB | 283 of 475 |
| B: the raw Notes files | 0 | 27.8 GB | 283 of 475 |
| C: all units of silver `filings` | 0 | More than 13 MB | 283 of 475, or more |
| D: fetch each `submissions` file that the store does not hold | At least one per company without a file | One small file per company | Not measured |

- A reads data that silver already holds, and sends no request.
- B reads the same SICs from files about 2,000 times as large.
- C adds the filings of the daily path. Their SIC comes from a `submissions` file that the reader
  already reads, or from a Notes filing. So C adds no source, and the rows of a day then depend on the
  order in which the days run. A depends only on the Notes units, not on another day.
- D also gives a SIC to a company without a Notes filing. It brings back a part of the requests that
  ADR 0104 removed, and needs a rule for when a stored file is stale.

## Consequences

- 283 of the 475 filings get a SIC after a replay of their days. 192 keep a null, because their
  company has no earlier Notes filing with a SIC.
- If the SEC changed the SIC of a company after its latest Notes filing, the new filing has the old
  SIC. The Notes row of the filing gives the SIC of the SEC once its Notes file arrives.
- The Notes units must exist before the day units. If `transform-daily` runs first, its filings get
  no SIC from a Notes filing. A scheduled run corrects only the last four days. An older day needs a
  replay.
- A day unit fails if the job cannot read a Notes unit of `filings`.
- Each day unit reads the Notes units again, so its time grows with the number of Notes files.
- A new Notes file rewrites a day of a rerun even if the SIC has the same value, because the source
  changed.

## Open Questions

- The 192 filings without a SIC need option D. A consumer that needs them reopens this decision.

## Sources

- The Parquet parts of `filings` in the datasets bucket of `arkad-dev-516509`, copied and counted
  with DuckDB on 2026-12-22: the filings, the null SICs, the filled SICs, the SIC changes, and the size of the Notes
  parts.
- `gcloud storage du -s gs://arkad-dev-516509-raw/sec/notes/` on 2026-12-22: 27,799,512,884 bytes.
- [ADR 0104](0104-no-submissions-in-the-scheduled-runs.md): the requests of the scheduled runs.
- [ADR 0142](0142-industry-template-per-filing.md): the templates and the rules that read the SIC.
