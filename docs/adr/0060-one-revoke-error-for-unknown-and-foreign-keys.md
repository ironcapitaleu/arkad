# ADR 0060: One Revoke Error for an Unknown Key and the Key of Another Account

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-11-29 ([STA-572 comment `dcd8194a`](https://linear.app/state-machine/issue/STA-572#comment-dcd8194a), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project lead |
| Ticket | [STA-572](https://linear.app/state-machine/issue/STA-572) |

## Context

STA-572 adds the `ApiKeyRepository` port to `storage`. Its method
`revoke(&AccountId, &ApiKeyId)` revokes one key of one account. A call can name a key ID that the
account does not own. There are two cases:

- **Unknown key:** no stored key has the ID.
- **Foreign key:** a stored key has the ID, but another account owns it.

On 2026-11-29, the sources said this about the two cases:

- The Definition of Done of STA-572: "A key of another account fails with a `WriteError`". It names
  no variant, and it does not name an unknown key.
- The Linear document "Access Control for `/v1`: Tokens, API Keys, and Quotas (Draft)", section
  "Traits": "Returns a [`WriteError`] if the key does not belong to the account, or if the write
  fails."

On `main` at `71fd5043`, `WriteError` has three variants: `ConflictingWrite`,
`FailedIntegrityCheck`, and `Backend`. It has no variant for a missing record.

The choice binds the fake of STA-572, the Postgres adapter of STA-579, and the revoke endpoint of
STA-583, which turns the error into an HTTP response.

## Decision

1. **`revoke` returns `WriteError::FailedIntegrityCheck` for an unknown key and for a foreign
   key.** The two cases get the same variant. A caller cannot tell them apart, so it cannot learn
   whether a key ID exists in another account.
2. **The store changes nothing in both cases.** The foreign key stays as it was.

## Options Considered

Read on 2026-11-29 on `main` at `71fd5043`.

| Option | New `WriteError` variant | Caller learns that a foreign ID exists | Caller learns that the ID is wrong |
| ------ | ------------------------ | -------------------------------------- | ---------------------------------- |
| **A (chosen): `FailedIntegrityCheck` for both** | No | No | Yes |
| B: a new not-found variant for an unknown key, `FailedIntegrityCheck` for a foreign key | Yes | Yes | Yes |
| C: `Ok(())` for both, as for a key that is already revoked | No | No | No |

- A needs no new variant and shows nothing about the keys of other accounts.
- B tells a caller which IDs exist in other accounts.
- C answers a mistyped ID with success, so the account holder believes the key is revoked.

## Consequences

- The fake of STA-572 and the Postgres adapter of STA-579 pass the same contract checks for both
  cases.
- The revoke endpoint of STA-583 gives one response for both cases.
- The decision does not cover `list_by_account`. It returns only the keys of the account, so it has
  no foreign case.
- The decision does not cover the status code of the response. STA-583 chooses it.

## Open Questions

- If `WriteError` gets a variant for a missing record, the decision can move both cases to that
  variant. The lead decides it then.

## Sources

- [STA-572](https://linear.app/state-machine/issue/STA-572), "Definition of Done", accessed
  2026-11-29.
- Linear document "Access Control for `/v1`: Tokens, API Keys, and Quotas (Draft)",
  ([section "Traits"](https://linear.app/state-machine/document/access-control-for-v1-tokens-api-keys-and-quotas-draft-cb51ff9e1a64),
  accessed 2026-11-29).
- `storage/src/error/write_error/mod.rs` on `main` at `71fd5043`.
