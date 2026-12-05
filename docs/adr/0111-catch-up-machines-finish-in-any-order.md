# ADR 0111: The Machines of a Date Finish in Any Order, 16 at Once

| Field | Value |
| ----- | ----- |
| Status | Proposed. The owner confirms |
| Date | 2026-12-04 |
| Deciders | The owner |
| Ticket | [STA-722](https://linear.app/state-machine/issue/STA-722), accessed 2026-12-04 |

## Context

The new-filing path of `sec` runs the dates in order. For each date, it runs one filing machine
per filing, then one `submissions` machine per company. `DailyFilingsBuilder::in_flight` caps the
machines that run at once. The default cap binds the catch-up of `backfill` and the
`daily_filings` binary.

A slot is one place under that cap. A machine holds its slot from its first state to its end,
including its writes to the store and the skip check before it.

The rate limiter of `SecClient` spaces the SEC requests 110 ms apart, a cap of 9.09 per second.
It holds this cap whatever the number of slots.

[STA-509](https://linear.app/state-machine/issue/STA-509) set the default to 8 on 2026-11-13. It
measured one date in a cloud container with a store on the local filesystem. 8 slots reached 9.0
requests per second. 12 added no speed. One of the two runs with 16 took 76.8 s at 5.1 requests
per second, against 43 s for both runs with 8. The peak memory of the `daily_filings` binary was
50 to 82 MB at every value.

[STA-689](https://linear.app/state-machine/issue/STA-689) read the logs of the Cloud Run execution
`backfill-lqcn4` of 2026-12-03, with the store on a mounted bucket:

- The catch-up ran 40 dates with 5,045 filings in 3,549 s and sent 19,262 requests, 5.4 per
  second. No 10-second window reached 8.5 per second.
- A filing machine held its slot for 3.26 s on average for 2.81 requests. The writes to the mount
  took 1.44 s of that.
- The slots were busy 78 % of the time. The stream `buffered` frees a slot only when every earlier
  machine of the date has ended. This left 15 % of the slot time idle. A 60-second retry wait of
  one filing stopped its whole date, which cost another 5 %.
- While the Notes step ran in parallel, a filing machine took 4.57 s instead of 2.85 s.

## Decision

1. **A slot frees as soon as its machine ends.** `extract_filings` and `extract_companies` use
   `buffer_unordered`. Each outcome keeps its index, and the outcomes return sorted by index, so
   the summary lists them in input order.
2. **`DEFAULT_MACHINES_IN_FLIGHT` is 16.** To fill 9.09 requests per second at 2.81 requests per
   filing, 3.2 filings per second must run. At 3.26 s per machine, that needs about 11 busy
   slots. At 4.57 s, while the Notes step runs, it needs about 15.

## Options Considered

Estimated on 2026-12-04 by a replay of the logged machines of `backfill-lqcn4`. The replay keeps
the logged write time and SEC answer of each machine and passes each request through a 110 ms
gate. It gives 3,396 s for the real setup, 4 % under the real 3,549 s. The times are for the 40
dates without `submissions` requests, as
[ADR 0104](0104-no-submissions-in-the-scheduled-runs.md) sets.

| Option | Catch-up time | Share of the limit |
| ------ | ------------- | ------------------ |
| `buffered`, 8 (the code before) | 2,607 s | 60 % |
| `buffered`, 12 | 2,177 s | 72 % |
| `buffered`, 16 | 1,962 s | 80 % |
| `buffer_unordered`, 8 | 1,988 s | 79 % |
| `buffer_unordered`, 12 | 1,709 s | 92 % |
| **`buffer_unordered`, 16 (chosen)** | **1,660 s** | **94 %** |
| Limit: 14,231 requests at 110 ms | 1,565 s | 100 % |

- `buffer_unordered` with 16 slots comes closest to the limit.
- `buffered` with any cap keeps the stop behind a retry wait.
- Above 16, the gate holds the requests, and the replay has less than 100 s left to gain.
- Running filings and `submissions` at once has no target, because no scheduled run sends
  `submissions` requests.

## Consequences

- The catch-up of 30 days in the 10-Q season drops from about 33 to about 21 minutes, by the
  replay.
- The load at the SEC stays at 9.09 requests per second or less. Up to 16 connections are open
  for the machines, plus the Notes files in flight.
- Twice as many writes reach the mounted bucket at once. The replay holds the write time fixed, so
  it does not show a slower mount.
- The `daily_filings` binary gets the same default, because it uses the same builder.
- The observer gets the events of a date in completion order, not in input order. The summary
  keeps input order.

## Open Questions

- A run on Cloud Run with 16 slots must confirm the replay: the run time, requests per second,
  peak memory, and the 429 and 503 answers. [STA-722](https://linear.app/state-machine/issue/STA-722)
  holds this run. A run below 85 % of the limit reopens the cap.
- The `daily-filings` job runs with 1 GiB of memory. Each machine holds the documents it
  downloads, so 16 machines hold about twice the bodies of 8. STA-509 measured 50 to 82 MB on a
  local store, but no run measured the job on Cloud Run with 16. Its first scheduled run after the
  merge answers this. An out-of-memory exit of that job reopens the cap.
- A change of the store, such as a store that writes without a rename, changes the time per
  machine and reopens the cap.

## Sources

- Logs, execution record, and metrics of the Cloud Run execution `backfill-lqcn4` in project
  `arkad-dev-516509`, read with `gcloud logging read` and `gcloud run jobs executions describe` on
  2026-12-04.
- [STA-509 comment `0ce66aab`](https://linear.app/state-machine/issue/STA-509), accessed
  2026-12-04: the measurement of 4, 8, 12, and 16 machines on a local filesystem store.
- Linear document "Findings: Where the Time of the `backfill` Catch-Up Goes on Cloud Run"
  ([link](https://linear.app/state-machine/document/findings-where-the-time-of-the-backfill-catch-up-goes-on-cloud-run-aeb87944c03d),
  accessed 2026-12-04): the replay model and its results.
- `sec/src/lib/implementations/extraction/daily_filings/mod.rs` at commit `e25adff`: the stream
  `buffered` and the cap of 8.
