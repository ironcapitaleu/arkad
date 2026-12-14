# ADR 0125: A Daily File in Another Format Fails the Run

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-14 ([STA-814 comment `e801deb6`](https://linear.app/state-machine/issue/STA-814#comment-e801deb6), accessed 2026-12-14) |
| Date | 2026-12-14 |
| Deciders | The project lead |
| Ticket | [STA-814](https://linear.app/state-machine/issue/STA-814) (accessed 2026-12-14) |

## Context

`daily-filings` reads the JSON daily index `index.YYYYMMDD.json` of each date
([ADR 0124](0124-daily-index-from-index-json.md)). If the SEC answers 403 or 404, the state
`DownloadDailyIndex` reads the quarter listing `daily-index/YYYY/QTRn/index.json`. Before this
decision, a listing with a later `index.YYYYMMDD.json` meant that the day had no filings.

On 2026-12-07 the SEC changed the format of its daily files. Under the rule above, a day that has
only files of a format the job does not read can pass as a day without filings, once a later JSON
file exists. No error and no gap in silver would show it.

These terms have a narrow sense here:

- **Other daily file**: a listing name `<kind>.YYYYMMDD.<extension>` of the date, other than
  `index.YYYYMMDD.json`, for example `company.YYYYMMDD.idx`.
- **JSON listing**: a quarter listing that names at least one `index.YYYYMMDD.json`.
- **Pending**: a recent date, not the first of the run, that failed with `MissingDailyIndex` or
  `MissingFullIndexDate`. It does not fail the run, and a later run reads it again.

The choice binds `DownloadDailyIndex`, the exit code of `daily-filings`, and so the steps of
`daily-run`: a step fails the run on exit code 1.

## Decision

1. **An other daily file without `index.YYYYMMDD.json` raises `UnexpectedDailyIndexFormat`.**
   The state checks this after a 403 or 404, and before the rule of a later date. So a change of
   format cannot pass as a day without filings.
2. **`UnexpectedDailyIndexFormat` is never pending.** `daily-filings` exits with code 1, and
   `daily-run` fails before silver. A rerun reads the same files, so a retry cannot fix it.
3. **The check runs only on a JSON listing.** The listings of the quarters before 2026 Q4 name
   `form.YYYYMMDD.idx` and never `index.YYYYMMDD.json`, although the SEC serves the JSON file for
   those days. On such a listing, a 403 or 404 gives `MissingDailyIndex`.
4. **`MissingDailyIndex` covers every other 403 or 404**: a date with no daily file in the
   listing, a refused request for a JSON index the listing names, and every date whose listing
   names no JSON index.

## Options Considered

Measured on 2026-12-14 from the `last-modified` field of the
[listing of `daily-index/2026/QTR4`](https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.json)
(accessed 2026-12-14).

| Option | A change of format | A throttled 403 on a date before 2026 Q4 | A run between two files of one day |
| ------ | ------------------ | ---------------------------------------- | ---------------------------------- |
| **A: hard error, JSON listings only (chosen)** | Fails the run at once, except in the first days of a quarter | `MissingDailyIndex` | Fails, but no such window was seen: the files of a day came within 1 second |
| B: hard error on every listing | Fails the run at once | `UnexpectedDailyIndexFormat`, though the JSON file exists | As A |
| C: pending error | Passes for up to 3 days, then fails | `MissingDailyIndex` | Passes, and a later run reads the day |
| D: no check | Passes as a day without filings once a later JSON file exists | `MissingDailyIndex` | Passes |

- From 2026-12-07 to 2026-12-11, the listing named two daily files per day,
  `company.YYYYMMDD.idx` and `index.YYYYMMDD.json`. Each pair was written within 1 second, at about
  22:07 Eastern time. `daily-run` starts at 07:13 UTC, about 4 hours later.
- The SEC wrote `index.YYYYMMDD.json` of 45 days, 2026-10-01 to 2026-12-04, in one batch on
  2026-12-10. The other files of those days came on the day itself. From 2026-12-07 to
  2026-12-10 the listing was a JSON listing, so under option A a 403 or 404 on one of those 45
  days gave `UnexpectedDailyIndexFormat` until its JSON file appeared. The scheduled run of
  2026-12-08 read 2026-12-04, so it would have failed until 2026-12-10. No run of the job read
  `index.YYYYMMDD.json` before 2026-12-12.
- B reports a format change where a rate limit refused the request. C hides a format change for
  3 days. D hides it for good. The project lead chose a hard error on 2026-12-13
  ([STA-814 comment `dcbc3b1f`](https://linear.app/state-machine/issue/STA-814#comment-dcbc3b1f), accessed
  2026-12-14). A narrows the scope of the check to JSON listings, so that a rate limit is not
  reported as a change of format.

## Consequences

- A change of format fails `daily-run` on the first run that sees it. The site keeps its last
  release until a person changes the reader.
- In the first days of a quarter, before its listing names any `index.YYYYMMDD.json`, a change of
  format gives `MissingDailyIndex`. It is pending for up to 3 days, and then fails the run.
- If the SEC writes an other daily file of a date hours before `index.YYYYMMDD.json`, a run in
  that window fails, and a rerun after it succeeds.
- If the SEC again writes the JSON files of past days in a batch, a run that reads such a day
  fails with `UnexpectedDailyIndexFormat` until the batch appears. This holds for the scheduled
  run if the day is in its last 4 days. The batch of
  2026-12-10 does not reopen this decision: it covered days before the change of format, while
  every day from the change on got both files within 1 second.

## Open Questions

- Whether the SEC keeps writing the daily files of a date together. Two events reopen the
  decision: a run that fails with `UnexpectedDailyIndexFormat` while a rerun minutes later
  succeeds, or a listing that shows the files of a day from 2026-12-07 on written hours apart. Option C then fits
  better.

## Sources

- [Listing of `daily-index/2026/QTR4`](https://www.sec.gov/Archives/edgar/daily-index/2026/QTR4/index.json),
  accessed 2026-12-14: the names and the `last-modified` of the daily files from 2026-10-01 to
  2026-12-11.
- [STA-814 comment `dcbc3b1f`](https://linear.app/state-machine/issue/STA-814#comment-dcbc3b1f), accessed
  2026-12-14: the decision of the project lead for a hard error.
- [STA-814 comment `e801deb6`](https://linear.app/state-machine/issue/STA-814#comment-e801deb6), accessed
  2026-12-14: the project lead accepts this ADR in its current text.
- [ADR 0124](0124-daily-index-from-index-json.md): the job reads `index.YYYYMMDD.json`.
