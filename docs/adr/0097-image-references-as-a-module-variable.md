# ADR 0097: The Module Takes the Full Image Reference of Each Binary as a Variable

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-674 comment `143a6947`](https://linear.app/state-machine/issue/STA-674#comment-143a6947), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-674](https://linear.app/state-machine/issue/STA-674), accessed 2026-12-03 |

## Context

Each Cloud Run job of the data path pins the image of its binary by digest
([ADR 0087](0087-images-in-artifact-registry.md)). The OpenTofu module of
[ADR 0090](0090-one-opentofu-root-for-every-environment.md) defines the jobs, so it needs the
digest of four images: `backfill`, `daily-filings`, `transform`, and `series`.

A digest changes with every build, so it cannot live in a file of the repository. It comes in
through a variable of the module. The shape of that variable binds each later step that applies
the module: the first apply by hand, and the apply of a later CD workflow.

In development, `cd.yaml` pushes each image and lists its reference, `<repository>/<image>@sha256:<digest>`,
in the job summary (ironcapitaleu/arkad#811). In production, a tag copies the same digests to the
repository of production ([ADR 0087](0087-images-in-artifact-registry.md)).

## Decision

1. **The variable `images` maps each image name to its full reference,
   `<repository>/<image>@sha256:<digest>`.** The keys are the four image names. A job reads
   `var.images[<image name>]` and adds nothing to it.
2. **The variable has no default and two validations.** The keys must be the four image names. Each
   value must end in `/<key>@sha256:` and 64 hex digits. So a tag, a missing binary, or the image
   of another binary fails the plan.

## Options Considered

| Option | Inputs of an apply | The module knows the repository |
| ------ | ------------------ | ------------------------------- |
| **A (chosen): a map from image name to full reference** | One variable, copied from the job summary of `cd.yaml` | No |
| B: a map from image name to digest, with the repository from the module | One variable of digests. The module builds the path | Yes, from the Docker repository that the module creates |
| C: one variable per binary | Four variables | No |

- A takes the reference as `cd.yaml` prints it, so the apply copies one value per image.
- B needs the Docker repository in the module. On 2026-12-03 `registry.tf` was in an open PR
  (ironcapitaleu/arkad#811), so the jobs could not depend on it. To check a reference by hand
  with B, a person also needs the repository path.
- C adds a variable for each new binary, and an apply can set three of four.

## Consequences

- A new binary adds one key to the validation and one job to `jobs.tf`.
- A reference can name any registry. The validation checks the shape, not the repository.
- Each apply needs the four references. A later CD workflow builds the map from its build output.

## Open Questions

- The apply in CD, and where it reads the references from. The ticket of the CD apply answers
  this. If it reads digests only, this decision reopens.

## Sources

- The job summary of `cd.yaml` in ironcapitaleu/arkad#811, "Description"
  ([ironcapitaleu/arkad#811](https://github.com/ironcapitaleu/arkad/pull/811), accessed
  2026-12-03).
- [ADR 0087](0087-images-in-artifact-registry.md) and
  [ADR 0090](0090-one-opentofu-root-for-every-environment.md), both accepted.
