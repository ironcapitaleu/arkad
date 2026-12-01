# ADR 0075: A Port With One User Lives in That Crate

| Field | Value |
| ----- | ----- |
| Status | Proposed. The project lead confirms |
| Date | 2026-12-01 |
| Deciders | The project lead |
| Ticket | [STA-653](https://linear.app/state-machine/issue/STA-653) |

## Context

On 2026-10-25 the lead decided that the persistence ports and their Postgres backend live in
`storage`, and that `TokenVerifier` lives in `api`. [ADR 0031](0031-account-id-in-storage.md)
followed that decision for `AccountId`. STA-570, STA-572, and STA-574 then added the other access
types and ports to `storage`:

- The value types `AccountId`, `AccountPlan`, `ApiKeyId`, `ApiKeyName`, `KeyEnvironment`,
  `Channel`, `Window`, and `UsageKey`, each with its error.
- The records `ApiKeyRecord`, `DailyUsage`, `QuotaRequest`, `QuotaDecision`, and `QuotaState`.
- The ports `ApiKeyRepository`, `QuotaStore`, and `AccountPlanRepository`, with their fakes and
  contract checks.

So `storage` held the rules of the API: the length of a key name, the limit of 10 active keys, the
four plans, and the quota windows.

`sec` keeps its own domain. It owns `RawDocument` and the port `RawRepository`, a bound on the
generic `WriteRepository` that `FilesystemRepository` of `storage` implements. `storage` does not
know what a raw SEC document is.

Facts on `main` at `9ae8add0`, from `grep -rlw <name> <crate> --include=*.rs`, read on 2026-12-01:

| Item | Used by `sec` | Used by `xbrl` | Used by `api` |
| ---- | ------------- | -------------- | ------------- |
| The access types, records, and ports above | No | No | Yes, `AccountId`, `AccountPlan`, `Channel`, and `KeyEnvironment` |
| `ReadRepository`, `WriteRepository` | Yes | No | Yes |
| `ListRepository`, `LeaseRepository`, `FilesystemRepository` | Yes | No | No |
| `Sha256Digest` | Yes | No | Yes |

`storage` itself used the access items only in its module lists and re-exports.

## Decision

1. **A port lives in `storage` only if more than one crate uses it.** A port with one user lives
   in the crate of that user, with its key types, its records, its fakes, and its contract checks.
   The generic ports, such as `ReadRepository` and `WriteRepository`, the error types, and the
   types that several crates use, such as `Sha256Digest`, stay in `storage`.
2. **The access domain lives in `api`.** The access types, records, and ports above move from
   `storage` to `api`, under `api::shared` and `api::traits`. They stay subtraits of the generic
   ports of `storage`. `api` depends on `storage`, and `storage` never depends on `api`.
3. **The Postgres adapter of a port lives in the crate of the port.** It holds its own SQL. It
   uses the generic Postgres client of `storage-postgres`, as `RawRepository` of `sec` uses the
   generic `FilesystemRepository` of `storage`. `storage-postgres` holds no table and no SQL of a
   single crate.

This ADR supersedes ADR 0031, and it replaces the lead decision of 2026-10-25 for every port that
one crate uses.

## Options Considered

Read on 2026-12-01 on `main` at `9ae8add0`.

| Option | Where the access domain lives | `storage` knows the rules of the API | New crate |
| ------ | ----------------------------- | ------------------------------------ | --------- |
| **A (chosen): in `api`** | `api` | No | No |
| B: in `storage`, as before | `storage` | Yes | No |
| C: in a new crate `access` | `access` | No | Yes |

- A keeps each domain in the crate that uses it, as `sec` does. It needs no new crate.
- B lets `storage` grow with the rules of every crate that stores something.
- C splits a domain with one user into a crate of its own. `api` would be its only user.

## Consequences

- `storage` names no account, API key, plan, or quota. It depends on no crate of the workspace.
- The fakes of the access ports compile under the feature `test-fixtures` of `api`, so the
  integration tests of `api` can use them. The contract checks compile for the unit tests only,
  because they need the dev-dependency `pretty_assertions`.
- `WriteError` is `#[non_exhaustive]`. Code in `api` that matches on it needs a wildcard arm, which
  code inside `storage` did not need.
- ADRs 0045, 0046, and 0060 to 0062 keep their decisions. Their "Context" names `storage` as the
  crate of the types at their date.
- The decision does not move the resolver ports or their key types. ADR 0017 keeps them in
  `storage`.

## Open Questions

- ADR 0005, Decision 3, says that only a composition root names `storage-postgres`. The Postgres
  adapters of Decision 3 above live in the library of `api`, so that library names
  `storage-postgres`. STA-565 designs `storage-postgres` and decides whether ADR 0005 needs an
  amendment.

## Sources

- `grep -rlw <name> sec xbrl api --include=*.rs` for each item of the table, on `main` at
  `9ae8add0`, run on 2026-12-01.
- `sec/src/lib/shared/raw_repository/traits/raw_repository.rs` on `main` at `9ae8add0`.
- [ADR 0005](0005-storage-ports-crate.md), [ADR 0017](0017-resolver-ports-in-storage.md), and
  [ADR 0031](0031-account-id-in-storage.md).
- ([STA-653](https://linear.app/state-machine/issue/STA-653), accessed 2026-12-01), "Description".
