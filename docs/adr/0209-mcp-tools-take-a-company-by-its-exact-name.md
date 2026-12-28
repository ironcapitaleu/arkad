# ADR 0209: The MCP Tools Take a Company by Its Ticker, Full Name, or CIK, and Never Guess

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The owner asked for figures without a search first. The agent of STA-1176 chose the rules below |
| Ticket | [STA-1176](https://linear.app/state-machine/issue/STA-1176), accessed 2026-12-28 |

## Context

`get_financials` and `get_segments` took a CIK only. An AI client knows the ticker of many companies,
but seldom the CIK, so it called `find_company` first. Each call costs the user time, tokens, and one
call of the daily limit.

A client reads the list of the tools when it connects, and can keep it. So the names of the inputs
are a public interface.

A short text can fit more than one company. `FORD` is the ticker of Forward Industries, and `HR` is
the ticker of Healthcare Realty, not of H&R Block. A wrong match gives correct figures of the wrong
company, and the user cannot see the error in the figures.

## Assumptions

- AI clients write a ticker in capital letters and a name in mixed case.
- The list of companies holds each ticker with the sign before the share class, such as `BRK-B`.

## Decision

1. **The input has the name `company`.** It takes a ticker, a full name, or a CIK. The name `cik`
   still works, and the schema does not show it.
2. **A ticker matches only in capital letters.** Only `.`, `/`, a space, and `-` before a share class
   are the same sign.
3. **A full name matches without regard to case, signs, and spaces.**
4. **If the text does not name exactly one company, the tool returns no figures.** The error names 5
   candidates of `find_company` at most, each with its CIK and its tickers.

## Options Considered

| Option | Calls for a known ticker | Can return the wrong company |
| ------ | ------------------------ | ---------------------------- |
| **A (chosen): exact match, else candidates** | 1 | Only if the text is the exact ticker or name of another company |
| B: the best match of `find_company` | 1 | Yes, for each short or common name |
| C: a CIK only | 2 | No |
| D: a tool that searches and returns figures in one answer | 1 | Yes, or it returns figures of more than one company |

- D also breaks the rule of one company per call.

## Consequences

- `FORD` in capital letters returns the figures of Forward Industries. The answer names the company.
- `aapl` returns the candidates, so the client needs a second call.
- If the alias `cik` goes away, a client with an older list of the tools fails until it reads the
  list again.

## Open Questions

- How long clients keep the list of the tools is not measured. The answer decides when the alias can
  go away.

## Sources

- `api/src/routes/mcp/` on `main` at `0322c44`.
- The review of [arkad#1174](https://github.com/ironcapitaleu/arkad/pull/1174), accessed 2026-12-28,
  for the case `H&R`.
