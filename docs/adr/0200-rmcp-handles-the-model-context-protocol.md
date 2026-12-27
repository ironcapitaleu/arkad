# ADR 0200: `rmcp` Handles the Model Context Protocol

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent of STA-1148 |
| Ticket | [STA-1148](https://linear.app/state-machine/issue/STA-1148), accessed 2026-12-27 |

## Context

The route `/mcp` of `api` speaks the Model Context Protocol (MCP)
([ADR 0198](0198-mcp-server-as-a-route-of-api.md)). The protocol has five revisions, and a client
picks one of them. The revisions differ in the start of a connection, the headers, and the HTTP
statuses of an error.

The choice binds STA-1150 and STA-1151.

## Assumptions

- Clients of an older revision stay in use after a new revision appears.
- `rmcp` follows a new revision. If it does not, the server cannot answer clients of that revision.

## Decision

1. **The library `rmcp`, version 3.17, handles the protocol.** Its repository belongs to the
   organization `modelcontextprotocol` on GitHub, as its `Cargo.toml` names it.
2. **`api` turns the default features of `rmcp` off.** It turns on `base64`, `macros`, `server`, and
   `transport-streamable-http-server`, which needs `base64`. The default feature `chrono` needs the crate `chrono`, which
   is unmaintained (RUSTSEC-2026-0543). `api` uses `jiff` for dates
   ([ADR 0047](0047-jiff-for-dates-and-time-zones.md)).

## Options Considered

| Option | Revisions of MCP | Code of our own | Links OpenSSL |
| ------ | ---------------- | --------------- | ------------- |
| **`rmcp` 3.17 (chosen)** | 2024-11-05 to 2026-07-28 | The tools | No |
| Our own code | The ones we write | The tools, the start of a connection, the headers, and the errors of each revision | No |

## Consequences

- A new revision of MCP costs an update of `rmcp`. If the revision adds a protocol method, the list of
  free methods in [ADR 0199](0199-only-tool-calls-count-toward-the-quota.md) needs the method too.
- The statuses and the error codes of a wrong message are the ones of `rmcp`. The tests of the route
  check the ones that a client depends on.
- `rmcp` refuses an array of messages, which revision 2025-03-26 allows.

## Sources

- Source of `rmcp` 3.17.0 on crates.io, read on 2026-12-27: `Cargo.toml` for the features,
  `KNOWN_VERSIONS` in `src/model.rs` for the revisions, and
  `src/transport/streamable_http_server/tower.rs` for the statuses.
- `cargo tree -i openssl-sys` on a build of `api` with `rmcp`, run on 2026-12-27: no package matches.
