# ADR 0104: The Scheduled Runs Fetch No `submissions` Files

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 ([STA-686 comment `679c2ee6`](https://linear.app/state-machine/issue/STA-686), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The owner |
| Ticket | [STA-686](https://linear.app/state-machine/issue/STA-686), accessed 2026-12-04 |

## Context

The catch-up of `backfill` and each `daily_filings` run fetch one `submissions` file per distinct
CIK of each date. The SEC client caps all requests at one rate limit, so each `submissions`
request delays the requests for filings.

Silver reads one field of a `submissions` file: `sic`, the industry code of a new filing. Silver
writes it to `industry_code` and the three `sic_*` columns of `filings`. A null industry code is
valid. The transform writes null if the store holds no `submissions` file for the CIK. No other
code reads a `submissions` file.

Measured on 2026-12-04 in the Cloud Run logs of `arkad-dev-516509`:

- The catch-up of execution `backfill-lqcn4` sent 15,219 requests. 5,068 of them were
  `submissions` requests, 33% of the total.
- The catch-up sent 4.3 requests per second.
- The retry of the failed task of `backfill-lqcn4` took 1,050 s. Almost all of it fetched
  `submissions` files again, because a run fetches them again even if the store holds them.

## Decision

1. **The `backfill` and `daily_filings` binaries set `SubmissionsMode::Skip`.** They send no
   `submissions` request.
2. **The facade keeps the `submissions` step, with `SubmissionsMode::Fetch` as its default.**
   `DailyFilingsBuilder::submissions` and `AllBatchBuilder::submissions` set the mode. A binary
   turns the step on again with a change of one line.
3. **Silver keeps its `submissions` reader.** It reads each file that an earlier run stored.

## Amendment 1: A Notes Filing Can Give the Industry Code

Date: 2026-12-22. Decided by: the agent of STA-914. Ticket:
[STA-914](https://linear.app/state-machine/issue/STA-914), accessed 2026-12-22.

### Reason

The template rules of [ADR 0142](0142-industry-template-per-filing.md) read the industry code of a new
filing. So a consumer needs it.

### Decision

The scheduled runs still fetch no `submissions` file. If the store holds no file with a SIC, a new
filing takes the SIC of the latest Notes filing of its company
([ADR 0146](0146-sic-of-a-new-filing-from-its-notes-filings.md)).

### Consequences

If neither the `submissions` file nor an earlier Notes filing has a SIC, the industry code is null.
It is also null if only a Notes filing has a SIC, and the day ran before its Notes unit existed. A
scheduled run corrects the last four days. An older day needs a replay.

## Options Considered

| Option | `submissions` requests of the catch-up | Code removed | Industry code of a new filing |
| ------ | -------------------------------------- | ------------ | ----------------------------- |
| **A (chosen): a mode, `Skip` in the binaries** | 0 | None | Null, unless a file is stored |
| B: fetch as before | 5,068 of 15,219 | None | Set |
| C: delete the `submissions` step | 0 | The step, its tests, its silver reader | Always null |
| D: fetch only a file the store does not hold | 5,068 on the first run, fewer on a repeat | None | Set |

- A removes a third of the requests and keeps the code, so the step returns with one line.
- B keeps the cost for one column that no consumer reads today.
- C costs the same as A, and a return of the step needs the code again.
- D still sends one request per new company, and needs a rule for when a stored file is stale.

## Consequences

- A catch-up and a daily run send about a third fewer requests, so they finish sooner at the same
  rate limit.
- A new filing has a null industry code, unless an earlier run stored the `submissions` file of
  its company. The `filings` rows that silver already wrote keep their industry code.
- A new filing whose company has a stored `submissions` file takes the SIC of the day of that
  fetch, which can be months old. `sic_retrieved_at` names that day.
- The screener cannot filter new filings by industry code.
- `backfill().submissions()` still fetches the files of a list of CIKs on request.

## Open Questions

- A consumer that needs the industry code of new filings reopens this decision. Options are A
  with `Fetch` again, or D.

## Sources

- Cloud Run logs of `backfill-lqcn4` in `arkad-dev-516509`, read on 2026-12-04: the count of
  request events per URL kind, and the start and end of the retried task.
- [STA-686 comment `0dac9dee`](https://linear.app/state-machine/issue/STA-686), accessed
  2026-12-04: the request counts and the rate of the catch-up.
- `sec/src/lib/implementations/extraction/daily_filings/mod.rs` and the transform reader of
  `submissions` at commit `c118a08b`.
