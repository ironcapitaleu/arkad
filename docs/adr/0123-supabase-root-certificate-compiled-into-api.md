# ADR 0123: The Supabase Root Certificate Compiled into `api`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-11 ([STA-826 comment `ff595c3e`](https://linear.app/state-machine/issue/STA-826#comment-ff595c3e), accessed 2026-12-11) |
| Date | 2026-12-11 |
| Deciders | The owner |
| Ticket | [STA-826](https://linear.app/state-machine/issue/STA-826) |

## Context

`api` keeps the API keys and the quota counts in the Postgres database of the Supabase project. It
connects through the shared pooler of Supabase in transaction mode, port 6543
([ADR 0076](0076-tokio-postgres-with-unnamed-statements.md)). The connection crosses the internet
from Cloud Run, so it needs TLS. The client checks the certificate of the server against a set of
trusted root certificates. This ADR decides where that set comes from.

Facts, read on 2026-12-11 with `openssl s_client -starttls postgres -showcerts`:

- The shared poolers of Zürich, `aws-0-eu-central-2.pooler.supabase.com:6543` and
  `aws-1-eu-central-2.pooler.supabase.com:6543`, present the chain `*.pooler.supabase.com`,
  "Supabase Intermediate 2021 CA", "Supabase Root 2021 CA".
- The root signs itself. `openssl` reports verify code 19, "self-signed certificate in
  certificate chain", against the system store. No public root store holds it.
- Supabase publishes the root at
  `https://supabase-downloads.s3-ap-southeast-1.amazonaws.com/prod/ssl/prod-ca-2021.crt`. Its
  SHA-256 fingerprint is
  `80:70:25:AD:50:D4:ED:21:9D:2C:9C:7D:29:9C:00:4F:82:4E:B0:0C:F7:F6:5A:FE:F6:07:D0:7B:72:E6:CA:FA`,
  the same as the root of the chain. With it as the only trusted root, `openssl` verifies the chain
  and the host name with code 0.
- The root expires on 2031-04-26.
- The images of the binaries run on `gcr.io/distroless/static-debian13`, which has no shell
  ([ADR 0002](0002-static-binaries.md)).

## Decision

1. **`api` holds "Supabase Root 2021 CA" compiled in, as the only root it trusts for the
   database.** The file `api/src/config/supabase_root_2021_ca.pem` is a copy of the published root.
   `main` passes it to the Postgres client of `storage`.
2. **The Postgres client of `storage` trusts only the roots that its caller names.** It reads no
   system store and no public root list.

## Options Considered

Compared on 2026-12-11, against the shared poolers of Zürich.

| Option | Verifies the pooler | Values to deploy | Change when Supabase changes the root |
| ------ | ------------------- | ---------------- | ------------------------------------- |
| **A (chosen): the root compiled into `api`** | Yes | None | A PR that replaces the file |
| B: a public root list, such as `webpki-roots`, or the system store | No: verify code 19 | None | None |
| C: the root from a file or a variable at run time | Yes | One secret or file mount per environment | A new value in each environment |
| D: TLS without a check of the certificate | No check | None | None |

- B fails the handshake, because no public store holds the root.
- C adds a value that each environment must carry, and a start fails without it. The distroless
  image has no shell to place a file. The binaries already compile in the data they need, as with
  the zone data of `jiff` ([ADR 0047](0047-jiff-for-dates-and-time-zones.md)).
- D lets a machine between Cloud Run and Supabase read the password and the data. `rustls` has no
  such mode without a custom verifier.

## Consequences

- A connection with `sslmode=require` fails with `invalid peer certificate: UnknownIssuer` if the
  server certificate does not chain to the root. The `api` then answers `500` on each route that
  reads the database.
- Before 2031-04-26, or when Supabase announces a new root, a PR replaces the file. A test of
  `api` checks that the file parses.
- The local stack has no TLS. Its URL sets `sslmode=disable`, so the root plays no part there.
- This ADR does not cover the direct connection on port 5432, nor the dedicated pooler. `api` does
  not use them.

## Open Questions

- Whether Supabase announces a change of the root in advance is not known. A failed TLS handshake
  in the logs of `api` reopens this decision.

## Sources

- `openssl s_client -starttls postgres -connect aws-0-eu-central-2.pooler.supabase.com:6543
  -showcerts`, and the same for `aws-1`, run on 2026-12-11: the chain and verify code 19.
- `openssl s_client … -CAfile prod-ca-2021.crt -verify_hostname
  aws-0-eu-central-2.pooler.supabase.com`, run on 2026-12-11: verify code 0.
- ([Supabase Root 2021 CA](https://supabase-downloads.s3-ap-southeast-1.amazonaws.com/prod/ssl/prod-ca-2021.crt),
  accessed 2026-12-11): the published root, and `openssl x509 -noout -fingerprint -sha256
  -enddate` on it.
- [ADR 0076](0076-tokio-postgres-with-unnamed-statements.md), accepted: `tokio-postgres-rustls` for
  TLS, and the shared pooler on port 6543.
- [ADR 0002](0002-static-binaries.md), accepted: the distroless runtime base.
- [ADR 0047](0047-jiff-for-dates-and-time-zones.md), accepted: zone data compiled into the
  binaries.
