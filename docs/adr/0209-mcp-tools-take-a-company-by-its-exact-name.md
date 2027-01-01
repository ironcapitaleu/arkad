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

A short text can fit more than one company. `COKE` is the ticker of Coca-Cola Consolidated, a
bottler, not of The Coca-Cola Company, and `HR` is the ticker of Healthcare Realty, not of H&R Block. A wrong match gives correct figures of the wrong
company, and the user cannot see the error in the figures.

## Assumptions

- AI clients write a ticker in capital letters and a name in mixed case. Logged calls with a ticker
  in lowercase show this to be false.
- The list of companies holds each ticker with the sign before the share class, such as `BRK-B`. A
  search for `BRK-B` that returns `BRKB` shows this to be false.

## Decision

1. **The input has the name `company`.** It takes a ticker, a full name, or a CIK. The name `cik`
   still works, and the schema does not show it.
2. **A ticker matches only in capital letters.** Only `.`, `/`, a space, and `-` before a share class
   are the same sign.
3. **A full name matches without regard to case, signs, and spaces.**
4. **If the text does not name exactly one company, the tool returns no figures.** The error names 5
   candidates of `find_company` at most, each with its CIK and its tickers.

## Amendment 1: An Identifier That No Company Has Gets Its Own Answer

Date: 2027-01-01. Decided by: The owner asked to cover identifiers in general, not only tickers. The
agent of [STA-1197](https://linear.app/state-machine/issue/STA-1197), accessed 2027-01-01, chose the
rules below.

**Reason.** Decision 4 names candidates by name for every text. Two kinds of calls got a misleading
answer on 2027-01-01:

- `SAP` gave Sapient, Sapiens, and Chesapeake Utilities, and `TSM` gave Huntsman. Nothing said that we
  do not cover SAP SE or Taiwan Semiconductor.
- The LEI `HWUPKR0MPOU8FGXBT394` and the ISIN `US0378331005` of Apple gave "No company in our list
  matches the text". We cover Apple, but the list holds only the CIK and the tickers.

**Decision.**

1. **The tools read the kind of an identifier from the form of the text:** CIK, ticker, LEI, FIGI,
   ISIN, or CUSIP.
2. **If the list holds the kind, and no company has the identifier, the answer says that we do not
   cover it.** It also gives the companies with a similar name. If the text is a name, the right
   company can be one of them. Otherwise they are other companies.
3. **If the list does not hold the kind, the answer never says that we lack the company.** It asks for
   the ticker, the full name, or the CIK.

Decision 4 stays for each other text. The tools store no identifier of a call, so
[ADR 0010](0010-identifier-schemes-by-licence.md) does not limit the kinds that they recognize.

**Consequences.**

- The form is a guess. `APPLE` in capital letters has the form of a ticker, so the answer first says
  that we do not cover the ticker, and then names Apple Inc. So the text limits "other companies" to a
  call that is not a name.
- On 2027-01-01, the `companies.json` of the development environment held 16,189 companies and 7,310
  tickers. The pattern `[A-Z]{1,5}|[A-Z0-9]{1,6}[./-][A-Z]{1,3}` matches each ticker and 12 of the
  names. An equal name still counts as a match.
- A CIK and a CUSIP can both have nine digits. The tools first look for a company with this CIK. If no
  company has it, they read a CUSIP, so rule 3 holds.
- If the list gets the LEI, a call by LEI returns figures, and the texts stay.

## Options Considered

| Option | Calls for a known ticker | Can return the wrong company |
| ------ | ------------------------ | ---------------------------- |
| **A (chosen): exact match, else candidates** | 1 | Only if the text is the exact ticker or name of another company |
| B: the best match of `find_company` | 1 | Yes, for each short or common name |
| C: a CIK only | 2 | No |
| D: a tool that searches and returns figures in one answer | 1 | Yes, or it returns figures of more than one company |

- D also breaks the rule of one company per call.

## Consequences

- `COKE` in capital letters returns the figures of the bottler. The answer names the company.
- `Coke` returns the candidates, with the bottler first. The Coca-Cola Company is not among them,
  because the list names it `COCA COLA CO`. A search for `Coca-Cola` finds it, but a search for
  `The Coca-Cola Company` finds nothing.
- `aapl` returns the candidates, so the client needs a second call.
- If we remove the alias `cik`, a client with an older list of the tools fails until it reads the
  list again.

## Open Questions

- How long clients keep the list of the tools is not measured. The answer decides when we can
  remove the alias.

## Sources

- `api/src/routes/mcp/` on `main` at `0322c44`.
- `find_company` of the MCP server in development on 2026-12-28, for the tickers `COKE`, `HR`,
  `HRB`, and `BRK-B`.
