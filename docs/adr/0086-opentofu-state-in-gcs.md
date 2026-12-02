# ADR 0086: The OpenTofu State Lives in a GCS Bucket of Each Project

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `1aa35f2e`](https://linear.app/state-machine/issue/STA-320#comment-1aa35f2e), accessed 2026-12-02). The owner accepted the added consequences on 2026-12-02 ([STA-320 comment `9e7d5b88`](https://linear.app/state-machine/issue/STA-320#comment-9e7d5b88), accessed 2026-12-02) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-320](https://linear.app/state-machine/issue/STA-320), accessed 2026-12-02 |

## Context

OpenTofu describes the cloud resources of the environments `development` and `production`. It keeps a state file
that maps each resource of the code to the resource in the cloud. Every plan and apply reads and
locks that file, so it needs a backend that both a person and GitHub Actions reach.

The hosting findings of STA-280 proposed a Cloudflare R2 bucket through the `s3` backend, and
marked that setup as unverified. Facts on 2026-12-02:

- No Cloudflare account exists for the project yet. The GCP project `arkad-dev-516509` exists.
- The `gcs` backend of OpenTofu "supports state locking". Its docs recommend object versioning on
  the bucket "to allow for state recovery in the case of accidental deletions and human error".
- The `s3` backend locks through conditional writes (`use_lockfile`) or a DynamoDB table. Its docs
  do not name R2.

The choice binds the bootstrap, every root configuration of OpenTofu, and the access of CI.
Moving the state later is a migration of each state file.

## Decision

1. **Each GCP project holds its own state bucket, `<project_id>-tofu-state`, with object
   versioning on.** The root configuration of an environment uses the `gcs` backend with that
   bucket.
2. **A script in the repository creates the bucket before the first `tofu init`.** OpenTofu does
   not manage the bucket that holds its own state.

## Options Considered

Compared on 2026-12-02 from the OpenTofu docs at commit `408fcf8c6f1d` of `opentofu/opentofu`.

| Option | Locking | Accounts needed now | Documented backend of OpenTofu |
| ------ | ------- | ------------------- | ---------------------- |
| **A (chosen): GCS bucket per project** | Native in the backend | GCP only | Yes |
| B: Cloudflare R2 through `s3` | `use_lockfile`, if R2 honors `If-None-Match` | GCP and Cloudflare | The `s3` backend is. Its docs do not name R2 |
| C: One GCS bucket for both environments | Native in the backend | GCP only | Yes |

- A uses the login that CI already has for the project, and a lost project takes only its own
  state with it.
- B adds a second vendor to the deploy path before any other part needs Cloudflare, and its
  locking is not checked.
- C puts the state of prod into a bucket that the dev accounts can reach, or the other way round.

## Consequences

- A person who can read the state bucket of a project can read every value in that state. Only
  `planner` (read), `deployer`, and the owner get access. No agent session gets a role on it.
- The state of an environment stays with Google. The hosting findings wanted a copy outside
  Google for the raw store. This decision does not cover a backup of the state.

## Open Questions

- A backup of the state outside Google. The milestone "Backups and restore" of MVP Operations
  decides it.

## Sources

- OpenTofu docs, `website/docs/language/settings/backends/gcs.mdx` and `s3.mdx`, at commit
  `408fcf8c6f1d` of [opentofu/opentofu](https://github.com/opentofu/opentofu), read through
  `raw.githubusercontent.com` on 2026-12-02.
- Linear document "Choosing Hosting for the API, the ETL Run, and the Database: Findings",
  section "Infrastructure as Code", accessed 2026-12-02.
- The answer of the owner:
  [STA-320 comment `3b4300f3`](https://linear.app/state-machine/issue/STA-320#comment-3b4300f3),
  accessed 2026-12-02.
