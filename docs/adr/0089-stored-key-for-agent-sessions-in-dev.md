# ADR 0089: Agent Sessions Reach Dev Through a Stored Key, in Dev Only

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `9e7d5b88`](https://linear.app/state-machine/issue/STA-320#comment-9e7d5b88), accessed 2026-12-02) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-320](https://linear.app/state-machine/issue/STA-320), accessed 2026-12-02 |

## Context

GitHub Actions reaches GCP through Workload Identity Federation, with no stored key. Agent
sessions run in a cloud container of the environment `arkad`. They have no GitHub identity, so
federation does not reach them. To inspect buckets, run a job, or test a change against dev, a
session needs its own identity.

Facts on 2026-12-02:

- The organization of the project enforced `iam.disableServiceAccountKeyCreation`, so no key could
  be created.
- The cloud environment can hold a network secret of the kind "GCP access token". The proxy of the
  environment adds a token from that key to each request to the hosts it names. A session never
  sees the key.

## Decision

1. **The service account `arkad-dev-agent` of `arkad-dev-516509` has one key, held only as the
   network secret "GCP access token" of the cloud environment `arkad`.** Sessions give `gcloud` a
   placeholder token, and the proxy replaces it.
2. **The policy `iam.disableServiceAccountKeyCreation` is off for `arkad-dev-516509` only.** It
   stays on for every other project, prod included.
3. **`arkad-dev-agent` has `roles/storage.objectAdmin` on the raw store, the datasets, and the
   control store of dev, and no role on the state bucket of OpenTofu.** It cannot read or change
   the state, and it cannot create or delete a bucket. A wider role needs an amendment.

## Options Considered

Compared on 2026-12-02.

| Option | A session reaches dev | Stored key |
| ------ | --------------------- | ---------- |
| **A (chosen): key in the network secret of the environment** | Yes, in every session | One, in dev, outside the container |
| B: no key | No. Changes go through pull requests only | None |
| C: a short-lived token, pasted per session | For one hour | None, but a person pastes a token each hour |
| D: as A, with an expiry set by the org policy `iam.serviceAccountKeyExpiryHours` | Yes, until the key expires | One, in dev, renewed by a person at each expiry |

- A lets a session check its own work against dev, and the key never enters the container.
- B keeps the rule of no stored key, but every check of dev waits for a person.
- C does not work for unattended sessions.
- D bounds the damage of a leak in time, but every expiry stops all sessions until a person
  creates a new key and stores it in the environment. The policy applies to every key of the
  organization, not only to this one.

## Consequences

- A leak of the key gives the roles of `arkad-dev-agent` in dev until someone deletes the key.
  `gcloud iam service-accounts keys list` shows it, and deleting it stops all sessions at once.
- The owner granted `roles/storage.admin` on the project on 2026-12-02. The owner removes it with
  `gcloud projects remove-iam-policy-binding` before the bootstrap creates the state bucket. Until
  the first apply grants the bucket roles, agent sessions have no access to dev.
- Prod has no such key. Agent sessions change prod only through pull requests and CI.
- The key does not expire by itself. A rotation by hand bounds its life instead (see "Open
  Questions").

## Open Questions

- A rotation of the key, for example every 90 days. MVP Operations decides it.

## Sources

- The output of `gcloud iam service-accounts keys create` on the owner's computer, 2026-12-02: the
  first attempt failed with the constraint `iam.disableServiceAccountKeyCreation`, the attempt
  after `gcloud resource-manager org-policies disable-enforce` succeeded.
- `gcloud org-policies describe iam.disableServiceAccountKeyCreation --project=arkad-dev-516509
  --effective`, run by the owner on 2026-12-02: `enforce: false`.
- A request from a session to `storage.googleapis.com/storage/v1/b?project=arkad-dev-516509` with
  no credential in the container, 2026-12-02: HTTP 200.
- The answer of the owner:
  [STA-320 comment `3b4300f3`](https://linear.app/state-machine/issue/STA-320#comment-3b4300f3),
  accessed 2026-12-02.
