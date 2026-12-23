# ADR 0147: The Unit Reader Reads 16 List Files at Once

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent that wrote the change |
| Ticket | [STA-647](https://linear.app/state-machine/issue/STA-647), accessed 2026-12-23: one read of the list files per task |

## Context

Each task that writes a unit adds one list file below `unit_manifests/`. Nothing merges the files.
The unit reader reads all of them to find the current units of a dataset. It read one file at a
time.

Measured on 2026-12-23 in `arkad-dev-516509`:

- The store held 1,799 list files with 56 MB. The mean size is 31 KB, and the largest file has
  115 KB.
- The fastest filing day of a run took 52 s with 481 list files, and 277 s with 1,798. A filing day
  task reads all files 7 times. Its whole time divided by its reads gives about 20 ms per read.
- The plan step of the series took 165 s with 482 list files, and 513 s with 1,798. Its limit is
  600 s.

The GCS client of `storage` retries no request. Google names about 5,000 object reads per second as
the capacity of a bucket before it scales
([Request Rate and Access Distribution Guidelines](https://cloud.google.com/storage/docs/request-rate),
accessed 2026-12-23).

## Assumptions

- A list file has at most about 115 KB. If the files grow, 16 of them take more than 2 MB.
- At most 4 tasks of `transform-daily-work`, 4 tasks of `series-work`, and 8 tasks of
  `transform-notes-work` run at once.
- The bucket serves about 5,000 object reads per second before it scales.

## Decision

1. **The unit reader reads up to 16 list files at once.** The constant is `LIST_FILES_IN_FLIGHT`.
2. **It decodes one list file at a time, in key order.** Decision 4 of
   [ADR 0130](0130-memory-of-the-series-plan-step.md) stands.

## Options Considered

The times are for 200 list files, read on 2026-12-23 from a cloud container outside the region of
the bucket. The load is an estimate for the 4 parallel tasks of `transform-daily-work`, at 20 ms per
read. The 20 ms include the decode, so a read alone is faster and the load can be higher.

| Files at once | Time | Reads per second of 4 tasks |
| ------------- | ---- | --------------------------- |
| 1 (the code before) | 49 s | 200 |
| 8 | 9 s | 1,600 |
| **16 (chosen)** | **5 s** | **3,200** |
| 32 | 3 s | 6,400 |
| 64 | 2.5 s | 12,800 |

- 16 is the largest of these values that stays below 5,000 reads per second for 4 tasks.
- 32 and 64 save little time, and a single refused read fails the attempt of its task.

## Consequences

- A read holds the bytes of up to 16 list files, at most 2 MB at the sizes above.
- By the same estimate, the 8 parallel tasks of `transform-notes-work` reach 6,400 reads per second.
  This is accepted: a refused read fails one attempt, and each task has 2. `series-plan` has 1
  attempt, but its one task reaches only 800 reads per second.
- The time still grows with the count of list files. In the measurement above, 16 files at once take
  about a tenth of the time. Only a merge of old list files stops the growth.

## Open Questions

- The first runs of `transform-daily-work` and `transform-notes-work` show whether GCS answers 429
  or 503 at this load. If it does, lower the value or add a retry to the client.

## Sources

- The times of the options: `curl --parallel --parallel-max <n>` on the same 200 objects below
  `unit_manifests/`, 2 runs per value. The time for 1 file at a time comes from one run.
- The parallel tasks and the attempts:
  [`deploy/tofu/locals.tf`](https://github.com/ironcapitaleu/arkad/blob/112074d/deploy/tofu/locals.tf)
  at commit `112074d`, accessed 2026-12-23.
- [ADR 0130](0130-memory-of-the-series-plan-step.md): the decode of one list file at a time.
- The times of the runs are the field `slowest_unit_seconds` of the event `task_summary` of
  `transform-daily-work`, and the run time of the executions of `series-plan`. The count of list
  files is the count of objects below `unit_manifests/` with an earlier creation time.
