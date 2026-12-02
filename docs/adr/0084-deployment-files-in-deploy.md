# ADR 0084: Deployment Files Live in `deploy/`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-01 ([STA-645 comment `5f7e340f`](https://linear.app/state-machine/issue/STA-645#comment-5f7e340f), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The owner |
| Ticket | [STA-645](https://linear.app/state-machine/issue/STA-645), accessed 2026-12-01 |

## Context

The transform and series jobs run as Cloud Run jobs that a Cloud Workflows workflow chains
([ADR 0034](0034-transform-jobs-chained-by-a-workflow.md)). The first workflow files need a place.
On 2026-12-01 the owner decided that the workflow files live in `arkad`, in a new folder, and left
the name of the folder open.

Facts that bound the choice, on `main` at commit `4aa81a8`:

- The repository has no deployment file. `.github/workflows/` holds the CI and CD of GitHub
  Actions, not Cloud Workflows.
- The root `Dockerfile` builds one image per binary
  ([ADR 0002](0002-static-binaries.md), Decision 3). Its place stays.
- Later work adds more files of the same kind: the workflows of the checks and of load, and the
  definitions of the Cloud Run jobs.

The choice binds each later ticket that adds a deployment file, and each tool that deploys them.

## Decision

1. **Deployment files live in `deploy/` at the root.** Each kind of resource gets one subfolder.
   The Cloud Workflows workflows live in `deploy/workflows/`, one file per workflow, named after
   the workflow.
2. **A deployment file holds no project ID, secret, or key.** A workflow reads the project and the
   region from the built-in variables of Cloud Workflows. It reads every other value, such as a
   bucket name, from an environment variable set at deploy time.
3. **`deploy/README.md` lists the files, the variables, and the deploy commands.**

## Options Considered

Compared on 2026-12-01.

| Option | Name says what the files are for | Room for job definitions | Clash with an existing folder |
| ------ | -------------------------------- | ------------------------ | ----------------------------- |
| **A (chosen): `deploy/workflows/`** | Yes | `deploy/jobs/` | None |
| B: `workflows/` at the root | Only for workflows | A second root folder | The name reads like `.github/workflows/` |
| C: `sec/deploy/` | Yes | Yes | None, but the files serve the workspace, not one crate |
| D: `infra/` with Terraform | Yes | Yes | None, but it adds a tool no ticket asks for |

- A keeps every deployment file under one root folder and leaves room for more kinds.
- B mixes two meanings of "workflow" in two root folders.
- C ties the files to the crate `sec`. The workflows later also run the checks and load.
- D decides a tool for the whole deployment. That is a separate choice.

## Consequences

- A later ticket adds its deployment files under `deploy/`, in the subfolder of their kind.
- The deploy commands take the variables of `deploy/README.md`. No file needs an edit per project.
- This decision does not choose a tool such as Terraform, and does not add a CD job that deploys
  the files.

## Open Questions

- Which tool deploys the files, and whether a CD job does it. The deployment of MVP Operations
  decides.

## Sources

- The decision of the owner on 2026-12-01 that the workflow files live in `arkad`:
  [STA-645 comment `014d8b1f`](https://linear.app/state-machine/issue/STA-645#comment-014d8b1f),
  accessed 2026-12-01.
- `git ls-tree origin/main` at commit `4aa81a8`, run on 2026-12-01: no deployment folder.
- [ADR 0034](0034-transform-jobs-chained-by-a-workflow.md) and [ADR 0002](0002-static-binaries.md).
