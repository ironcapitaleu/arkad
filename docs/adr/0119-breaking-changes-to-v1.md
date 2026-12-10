# ADR 0119: A Break of `/v1` Is an `oasdiff` Finding of Level `WARN` or `ERR`, and a PR Marks It

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-09 ([STA-587 comment `bad43416`](https://linear.app/state-machine/issue/STA-587#comment-bad43416), accessed 2026-12-09) |
| Date | 2026-12-09 |
| Deciders | The project lead |
| Ticket | [STA-587](https://linear.app/state-machine/issue/STA-587), accessed 2026-12-08 |

## Context

The version `/v1` promises a client that its paths, fields, and enum values stay. Before STA-587,
a test only compared the generated spec with `api/openapi.json`. Nothing failed a PR that removed a
path or a field of `/v1`.

STA-587 asks for a CI step that fails on a breaking change to a `/v1` path. It also asks that a PR
can pass with a breaking change only when its title or a label marks it.

This decision binds every later PR that changes a route under `/v1`. ADR 0080 puts the key routes
under `/v1/account`, so a breaking change to them follows the same rule.

Terms:

- A **break** is a change of the spec that `oasdiff breaking` reports at level `WARN` or `ERR`.
- A **marked PR** has the label `breaking-change`, or a `!` before the colon of its title, as in
  `feat(api)!: remove the field X`.

## Decision

1. **A break of a path under `/v1` fails the job `breaking-changes`.** The job compares the spec of
   the base with the spec of the merge of the PR, with `oasdiff breaking --fail-on WARN`.
2. **A marked PR passes the job.** The log still names each break.
3. **The `!` follows Conventional Commits.** A PR title has the shape of a commit summary, so the
   marker needs no new syntax.

## Options Considered

Measured on 2026-12-08 and 2026-12-09 with `tufin/oasdiff:v1.42.0` on `api/openapi.json` of commit
`faf8e486`. Each column is one change to a copy of the spec. The level in brackets is the level
that `oasdiff` gave.

| Option | Removed required field (`ERR`) | New value of a response enum (`ERR`) | Removed query parameter (`WARN`) | Removed optional field (`INFO`) |
| ------ | ------------------------------ | ------------------------------------ | -------------------------------- | ------------------------------- |
| **A (chosen): fail on `WARN`** | Fails | Fails | Fails | Passes |
| B: fail on `ERR` only | Fails | Fails | Passes | Passes |
| C: no check | Passes | Passes | Passes | Passes |

- A fails on each finding that `oasdiff` marks as a possible break. A false alarm costs one label.
- B passes a removed query parameter. No extractor of `api` rejects an unknown query parameter, so
  a client that still sends `limit=10` gets no error, and the server does not apply the limit.
- C leaves `/v1` to the review of each PR.

For the marker, a label alone needs a person with the right to label. A title marker alone hides
the mark in a long title. The job accepts both.

## Consequences

- A PR that breaks `/v1` and has no mark fails, and its log names each break.
- A marked PR passes. The check does not decide whether a break is allowed. The review of the PR
  decides.
- `oasdiff` reports the removal of an optional response field as `INFO`, so it passes. A client
  that reads such a field breaks without a failed job.
- A path outside `/v1` is not checked.

## Open Questions

- Which breaks are allowed on `/v1` at all, and when a `/v2` starts. The project lead answers this.
  A first paying customer reopens this decision.

## Sources

- `.github/workflows/openapi.yaml` at commit `faf8e486`.
- `docker run tufin/oasdiff:v1.42.0 breaking base.json changed.json --match-path '^/v1/' --fail-on WARN`,
  with `base.json` the file `api/openapi.json` at `faf8e486` and `changed.json` a changed copy:
  - Without the required field `name` of `Concept`, on 2026-12-08: exit 1,
    `response-required-property-removed` on `GET /v1/concepts`.
  - Without the optional field `lineage` of `Fact`, on 2026-12-08: exit 0.
  - With the value `merged` added to `CompanyStatus`, on 2026-12-09: exit 1,
    `response-property-enum-value-added` on `GET /v1/companies` and `GET /v1/companies/{company_id}`.
  - Without the query parameter `limit` of `GET /v1/companies`, on 2026-12-09: exit 1 with
    `--fail-on WARN`, exit 0 with `--fail-on ERR`, `request-parameter-removed` at level `WARN`.
- ([Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/), accessed 2026-12-09)
- [ADR 0080](0080-key-routes-under-v1-account.md)
