# ADR 0199: Only Tool Calls of `/mcp` Count Toward the Quota

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent of STA-1148 |
| Ticket | [STA-1148](https://linear.app/state-machine/issue/STA-1148), accessed 2026-12-27 |

## Context

A plan gives an account a number of calls per day and per minute. `enforce_quota` counts them.

An AI client sends more than tool calls to the MCP server of
[ADR 0198](0198-mcp-server-as-a-route-of-api.md). It starts the connection and asks for the list of
tools on its own, so the user does not see these calls. This document names them protocol calls.

## Assumptions

- A protocol call reads no company file and returns a short, fixed text.
- An AI client sends a few protocol calls per connection, not a stream of them.

## Decision

1. **A tool call counts as one call.** It counts toward the same numbers as a call to `/v1`.
2. **A protocol call needs a valid API key and costs nothing.** The list of free methods is fixed:
   `initialize`, `ping`, `tools/list`, `server/discover`, and the notifications.
3. **Every other message counts, including one that the server cannot read.** So a new method is
   never free by accident. One `POST` holds one message. An array of messages costs one call and
   runs nothing.

## Amendment 1: A List of Companies Counts Once per Company

Date: 2027-01-02. Decided by: The owner.

**Reason.** `get_financials` takes a list of companies. With Decision 1 alone, a list of 10 would cost
one call ([ADR 0220](0220-one-mcp-call-for-several-companies.md)).

**Decision.** A call of `get_financials` for a list counts once for each company of the list. Decision 1
holds for every other tool call.

**Consequences.** The count reads the name of the tool and the length of the list.

## Options Considered

| Option | Cost of a connection | Cost of a question | Limit on protocol calls |
| ------ | -------------------- | ------------------ | ----------------------- |
| **A (chosen): only tool calls count** | 0 calls | The tool calls | None |
| B: every message counts | 2 calls or more, the client decides | The tool calls | The quota |

- A charges the user for what they ask.
- B can use up the limit per minute before the first question.

## Consequences

- A caller with a valid key can send protocol calls without a limit from the quota.
- `/mcp` reads the body of a message before it counts the call, so the body needs a maximum size.

## Open Questions

- Whether protocol calls need their own limit. A load of them that slows `/v1` reopens Decision 2.

## Sources

- `api/src/middleware/quota/mod.rs` on `main` at `12d41cf`.
- ([Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http),
  accessed 2026-12-27).
