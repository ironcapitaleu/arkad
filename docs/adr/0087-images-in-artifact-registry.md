# ADR 0087: The Images of the Binaries Live in Artifact Registry

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `1aa35f2e`](https://linear.app/state-machine/issue/STA-320#comment-1aa35f2e), accessed 2026-12-02). The owner accepted the added consequences on 2026-12-02 ([STA-320 comment `9e7d5b88`](https://linear.app/state-machine/issue/STA-320#comment-9e7d5b88), accessed 2026-12-02) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-320](https://linear.app/state-machine/issue/STA-320), accessed 2026-12-02 |

## Context

The root `Dockerfile` builds one image per binary
([ADR 0002](0002-static-binaries.md)). The Cloud Run jobs of `development` and `production` pull these images.
`cd.yaml` logs in to GHCR, and its build step is commented out, so no image is pushed anywhere
today.

The hosting findings of STA-280 named two ways: a public image on GHCR, which Cloud Run pulls
directly, or a private image through an Artifact Registry remote repository in front of GHCR.

The choice binds `cd.yaml`, the module of each environment, and the identity that pushes.

## Decision

1. **Each environment has a private Docker repository of Artifact Registry in `europe-west6`.**
   The module of the environment defines it.
2. **`cd.yaml` pushes each image to the repository of dev, through Workload Identity Federation.**
   A tag copies the same digests to the repository of prod. Each job pins its image by digest.

## Options Considered

Prices from the hosting findings, read on 2026-10-24.

| Option | Images public | Registries | Cost |
| ------ | ------------- | ---------- | ---- |
| **A (chosen): Artifact Registry, standard repository** | No | One per environment | $0.10 per GiB a month after 0.5 GiB free |
| B: GHCR, public | Yes | One | $0 |
| C: GHCR, with an Artifact Registry remote repository | No | Two to keep in step | As A, plus GHCR |

- A keeps the images private and next to the jobs, and uses the login that CI already has for
  the project.
- B publishes every image of the pipeline.
- C needs a GHCR token in GCP and a second registry for the same bytes.

## Consequences

- The copy to prod keeps the digest, so prod runs the bytes that ran in dev.
- `deployer` needs the role to write to Artifact Registry in each project. To copy the digests, the
  `deployer` of prod also reads the repository of dev. This is the one grant that crosses the two
  projects, and it reads only.
- The size of the images is not measured. The cost grows with the number of digests kept. A
  cleanup policy of the repository bounds it.

## Open Questions

- How long the repository keeps old digests. The first month of pushes shows the size.

## Sources

- Linear document "Choosing Hosting for the API, the ETL Run, and the Database: Findings",
  sections "A. Google Cloud Run" and "Deployment Path", accessed 2026-12-02.
- `.github/workflows/cd.yaml` on `main` at commit `c1437e0`: the build step is commented out.
- The answer of the owner:
  [STA-320 comment `3b4300f3`](https://linear.app/state-machine/issue/STA-320#comment-3b4300f3),
  accessed 2026-12-02.
