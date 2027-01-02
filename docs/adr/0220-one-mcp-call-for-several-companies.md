# ADR 0220: One MCP Call Returns the Financials of Up to 10 Companies

| Field | Value |
| ----- | ----- |
| Date | 2027-01-02 |
| Decided by | The owner (Decisions 1 and 2), the agent of STA-1237 (the others) |
| Ticket | [STA-1237](https://linear.app/state-machine/issue/STA-1237), accessed 2027-01-02 |

## Context

`get_financials` returned one company per call. A comparison of five companies took five calls. The
rule of one company per call made it slower to copy our data. The owner asked for a call that returns
several companies, and that still returns the others if one company fails.

The quota counts a message before a tool runs
([ADR 0199](0199-only-tool-calls-count-toward-the-quota.md)). So at the time of the count, nobody knows
which companies have figures.

## Assumptions

- An AI client corrects a wrong ticker if the answer names it and gives the reason.
- An AI client can read an answer with 600 figures. No test measured the limit.

## Decision

1. **`get_financials` takes a list of 1 to 10 companies.** `get_segments` still takes one company.
2. **Each company of the list counts as one call.**
3. **A company that fails counts too**, as a call for this company alone does.
4. **A company that fails does not stop the others.** The answer lists it in `failed`, with the error
   that a call for this company alone gives.
5. **The tool refuses a list that is longer than the count.** The count and the tool read the message
   with different code. If they disagree, the client gets an error and no figures.
6. **One call for a list asks for 600 figures at most:** companies times lines times periods.

## Options Considered

| Option | Count of a failed company | Limits hold for calls at the same time | Change of the quota store |
| ------ | ------------------------- | -------------------------------------- | ------------------------- |
| **A (chosen): count the list before the tool runs** | 1 | Yes | None |
| B: count after the tool runs | 0 | No, the server already read the files | None |
| C: count before, then give back the failed ones | 0 | Yes | A new method, and a second write |

- B lets a caller without calls left make the server work.
- C makes a search for valid tickers free.

## Consequences

- A list saves steps of the client, and no calls of the quota.
- A caller can copy our data with fewer messages. The limits per day and per minute still hold per
  company.
- A list that is longer than the limit per minute or per day can never succeed. The client gets `400`
  and not `429`, so it does not wait. A list that is longer than the calls left gets `400` too, if a
  shorter list can succeed now ([ADR 0061](0061-day-window-when-both-quota-limits-reject.md),
  Amendment 1).
- A list with an error for the whole call, such as 13 periods, costs one call per company.

## Open Questions

- How much time and how many tokens a list saves. A measurement after the deploy answers it.
- Whether `get_segments` needs a list. Its answers are longer.

## Sources

- `api/src/middleware/quota/mod.rs` and `api/src/routes/mcp/` on `main` at `586961a`.
