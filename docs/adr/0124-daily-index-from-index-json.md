# ADR 0124: The Daily Path Reads the Daily Index `index.YYYYMMDD.json`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-12 ([STA-814 comment `63f79904`](https://linear.app/state-machine/issue/STA-814), accessed 2026-12-12) |
| Date | 2026-12-12 |
| Deciders | The project lead |
| Ticket | [STA-814](https://linear.app/state-machine/issue/STA-814) (accessed 2026-12-12) |

## Context

The job `daily-filings` detects the filings of a date in the EDGAR daily index of that date. It
downloaded `daily-index/YYYY/QTRn/form.YYYYMMDD.idx`, a fixed-width text file. If the file was
missing, it read the quarter listing `daily-index/YYYY/QTRn/index.json` to tell a day without
filings from an index that the SEC has not published yet.

From 2026-12-07 on, the SEC publishes no `form.YYYYMMDD.idx`. The listing of 2026 Q4 names `form`,
`master`, `crawler` and `sitemap` files up to 2026-12-04 only. Each later day has
`company.YYYYMMDD.idx` and a new file `index.YYYYMMDD.json`. So every date from 2026-12-07 on
failed with `MissingDailyIndex`, and silver got no filing of those days.

`index.YYYYMMDD.json` is a JSON list with one object per filer of a filing. Each object holds the
string fields `cik`, `companyName`, `formType`, `dateFiled` (`YYYYMMDD`), `fileName` and `url`.
These terms have a narrow sense here:

- **JSON daily index**: the file `index.YYYYMMDD.json` of one day.
- **Text daily index**: the file `form.YYYYMMDD.idx` of one day.

The choice binds the request of `DownloadDailyIndex`, the listing rule of that state, the key of
`StoreDailyIndex`, the parser of `SelectFilings`, and the readers of stored days in silver.

## Decision

1. **`daily-filings` downloads the JSON daily index of each date.** It reads no text daily index.
2. **The rule for a missing index reads the names `index.YYYYMMDD.json` of the quarter listing.**
   The rest of the rule stays.
3. **`StoreDailyIndex` stores the file unchanged under `sec/daily-index/index.YYYYMMDD.json`.**
4. **`SelectFilings` parses the JSON daily index.** It keeps the same forms, and the first entry
   of each accession number, as it did for the rows of the text daily index.
5. **The code reads one format.** Silver reads only `sec/daily-index/index.YYYYMMDD.json`. The
   project is before v1, so the text daily indexes that the raw store holds for the days up to
   2026-12-04 get no reader. An operator deletes them once, outside this repository.

## Options Considered

Measured on 2026-12-12 against `www.sec.gov` with a generic User-Agent, except where a row names
the ticket comment.

| Option | Requests per date | Days it covers | A day without filings | Change to the code |
| ------ | ----------------- | -------------- | --------------------- | ------------------ |
| **A: JSON daily index (chosen)** | 1, plus the listing on a 403 or 404 | Every day: `HEAD` answered 200 for 1998-08-03, 2010-03-02, 2020-03-02, 2024-03-01, 2025-11-28 and 2026-09-30 | Told apart by the listing from 2026 Q4 on. The listing of 2026 Q4 names `index.YYYYMMDD.json` from 2026-10-01 to 2026-12-11. The listings of 2025 Q4, 2026 Q2 and 2026 Q3 name none | New parser and new key. Silver reads the new key only |
| B: quarterly full index `full-index/YYYY/QTRn/form.idx` | 1 per quarter, 47.2 MB for 2026 Q3 | Every day of the quarter. Updated each day, and held 4,083 filings on 2026-12-07 ([STA-814 comment `0ba44d93`](https://linear.app/state-machine/issue/STA-814), accessed 2026-12-12) | Its header line `Last Data Received` | The parser exists, as the catch-up of `backfill` uses it. A daily run downloads about 47 MB in place of about 1 MB |
| C: JSON daily index with a fallback to the text daily index | 1 or 2 | Every day | As A, and as before for the older quarters | A, plus a second download path and a second listing rule |

- A is one request of about 1 MB per date: `index.20261207.json` held 1,006,889 bytes and 4,166
  entries, 96,420 bytes with gzip. Every `cik` was a string.
- B moves about 47 times the bytes per run, and the daily run would store a full index that the
  catch-up stores too.
- C keeps two download paths, and the second one reads a file that the SEC no longer publishes.
- The project lead chose A on 2026-12-12 ([STA-814 comment `8a67cb41`](https://linear.app/state-machine/issue/STA-814),
  accessed 2026-12-12).

## Consequences

- The dates from 2026-12-07 on can run again. An operator reruns the gap with `ARKAD_FROM` and
  `ARKAD_TO` after the merge.
- The raw store holds no daily index for the days up to 2026-12-04 once the operator deletes the
  text daily indexes. A full or date-range rebuild of silver gives no filing for those days. The
  silver rows already written stay. A rerun of `daily-filings` over those days stores their JSON
  daily index, if they are needed again. The daily silver run reads only the last 4 days, so it does
  not touch them.
- The listings of the quarters before 2026 Q4 name no `index.YYYYMMDD.json`. So for a date in those
  quarters, a 403 or 404 always fails with `MissingDailyIndex`, also on a weekend. This touches a
  rerun of an old date and the catch-up of `backfill` for a quarter before 2026 Q4. The catch-up
  still runs the filings of the full index for such a date.
- The JSON daily index and the text daily index do not list the same filings. For 2026-12-04, the
  JSON daily index held 3,587 filings and `master.20261204.idx` held 3,558: 47 only in the JSON
  daily index, 18 only in the master file ([STA-814 comment `0ba44d93`](https://linear.app/state-machine/issue/STA-814),
  accessed 2026-12-12).
- The JSON daily index can order the filers of one filing in another way than the text daily index
  did. `SelectFilings` keeps the first filer, so a filing with several filers can carry another CIK
  than a run on the text daily index gave.

## Open Questions

- Which forms the 18 filings only in `master.20261204.idx` have, and whether one of them is a
  selected form. A check of more days answers it. A selected filing that the JSON daily index
  misses reopens option B as a second source.
- Whether the SEC adds `index.YYYYMMDD.json` to the listings of older quarters. If it does, the
  listing rule covers those quarters with no change to the code.

## Sources

- [STA-814 comment `0ba44d93`](https://linear.app/state-machine/issue/STA-814), accessed
  2026-12-12: the root cause, the fields of the JSON daily index, and the counts of 2026-12-04.
- [STA-814 comment `8a67cb41`](https://linear.app/state-machine/issue/STA-814), accessed
  2026-12-12: the decision of the project lead and the options offered.
- [STA-814 comment `63f79904`](https://linear.app/state-machine/issue/STA-814), accessed
  2026-12-12: the project lead reads one format and deletes the text daily indexes once.
- [Listing of `daily-index/2026/QTR4`](https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.json),
  accessed 2026-12-12: 274 names, `index.YYYYMMDD.json` from 2026-10-01 to 2026-12-11, `form`
  files up to 2026-12-04.
- [`index.20261207.json`](https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.20261207.json),
  accessed 2026-12-12: 1,006,889 bytes, 4,166 entries, `application/octet-stream`.
- `curl -sI` on `index.YYYYMMDD.json` of 1998-08-03, 2010-03-02, 2020-03-02, 2024-03-01, 2025-11-28,
  2026-09-30, 2026-10-01, 2026-10-02 and 2026-11-30: 200. Of 2026-10-03, a Saturday: 403. Run on
  2026-12-12.
- The listings of `daily-index/2025/QTR4`, `2026/QTR2` and `2026/QTR3`, accessed 2026-12-12: no
  name `index.YYYYMMDD.json`.
