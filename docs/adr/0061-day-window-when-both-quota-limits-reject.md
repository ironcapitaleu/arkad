# ADR 0061: A Call That Both Quota Limits Reject Gets the Day Window

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-11-29 ([STA-574 comment `fc68ec0d`](https://linear.app/state-machine/issue/STA-574#comment-fc68ec0d), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project lead |
| Ticket | [STA-574](https://linear.app/state-machine/issue/STA-574), accessed 2026-11-29 |

## Context

STA-574 adds the `QuotaStore` port to `storage`. Its method `consume` counts one `/v1` call
against two limits of the plan: a daily limit per UTC day and a limit per clock minute. If a limit
does not allow the call, `consume` returns `QuotaDecision::Rejected { window, state }`, and the
call does not count. `window` is `Window::Day` or `Window::Minute`.

A call can pass both limits at once. Then `consume` must name one window.

On 2026-11-29, before STA-574 changed it, the Linear document "Access Control for `/v1`: Tokens,
API Keys, and Quotas (Draft)" and the ticket said this:

- Section "Headers From the Result": "`Retry-After` on `429`: The `t` of the window that rejected the
  call". `t` is the seconds to the end of the window: to the next 00:00 UTC for the day, and to
  the next full minute for the minute.
- Section "One `/v1` Call": `429` `quota_exceeded` for the daily limit, and
  `429` `rate_limited` for the per-minute limit.
- The Definition of Done of STA-574 asks that the fake "rejects a call that passes the daily or
  the per-minute limit, names the `Window`". It does not say which window a call that passes both
  limits gets.

The choice binds the fake of STA-574, the Postgres adapter of STA-580, and the quota step of the
access middleware in STA-585. A client sees the choice in the error code and in `Retry-After`.

## Decision

1. **If both limits reject a call, `consume` names `Window::Day`.** The middleware then answers
   `quota_exceeded` with a `Retry-After` to the next 00:00 UTC.
2. **A call that only one limit rejects gets the window of that limit.**

## Amendment 1: A List With Calls Left Gets Another Answer

Date: 2027-01-02. Decided by: The agent of
[STA-1237](https://linear.app/state-machine/issue/STA-1237), accessed 2027-01-02.

**Reason.** A list of companies counts more than 1, so a limit can reject it while calls are left
([ADR 0220](0220-one-mcp-call-for-several-companies.md)).

**Decision.** `consume` still names `Window::Day`. If both windows have calls left, the middleware
answers `400`. If only the minute has no call left, it answers `rate_limited`.

**Consequences.** Decision 1 holds for every call that counts 1, and for a list if no call is
left today.

## Options Considered

The facts of the table come from the quotes in "Context".

| Option | Error code | `Retry-After` | What a client that waits for `Retry-After` gets |
| ------ | ---------- | ------------- | ----------------------------------------------- |
| **A (chosen): `Day`** | `quota_exceeded` | Seconds to the next 00:00 UTC | A call that the new day counts |
| B: `Minute` | `rate_limited` | Seconds to the next full minute, at most 60 | A second `429`, because the daily limit still rejects the call |

- A gives the wait after which the call can pass.
- B sends the client into the same daily limit again, once per minute, until the day ends.

## Consequences

- The fake of STA-574 checks the daily limit first. The contract check
  `should_reject_with_the_day_window_when_both_limits_do_not_allow_the_call` holds every
  implementor to it.
- The Postgres statement of the design returns no row for a rejected call. Its adapter reads the
  counts to choose the window, so it must compare the daily count first.
- The decision does not cover the `RateLimit` headers. They report both windows in every case.

## Open Questions

- None.

## Sources

- [STA-574](https://linear.app/state-machine/issue/STA-574), "Definition of Done", accessed
  2026-11-29.
