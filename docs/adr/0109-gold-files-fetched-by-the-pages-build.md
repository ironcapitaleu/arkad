# ADR 0109: The Pages Build Fetches the Gold Files From a Release in GCS

| Field | Value |
| ----- | ----- |
| Status | Proposed. The project lead confirms |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) ships the gold files with the frontend
on Cloudflare Pages. It leaves open how the files reach the deploy, and what writes them.

[ADR 0107](0107-shared-pages-project-with-a-domain-per-environment.md) keeps one Pages project,
`arkad-frontend`, for both environments. The Git integration of Pages builds it from
`ironcapitaleu/frontend` with `npm run build`: the branch `main` for `arkadic.com`, and `dev` for
`arkadic.dev`. No OpenTofu state manages the project.

The choice binds the export job ([STA-714](https://linear.app/state-machine/issue/STA-714),
accessed 2026-12-04), the daily run (STA-715), and the build of the frontend.

Terms:

- **Release**: one archive with all gold files of one build, at a fixed path in GCS.
- **Manifest**: the object `manifest.json`, which names the latest good release and its SHA-256.

## Decision

1. **A Rust binary, `gold-export`, writes the files.** It reads free BigQuery extracts of the
   gold tables as Parquet, writes the files, and checks each against its schema.
2. **The export publishes a release to a public bucket.** The bucket `<project>-gold-files` holds
   the releases and the manifest. The export writes the manifest last, and only after every check
   passed.
3. **The Pages build fetches the release.** A script of the frontend reads the manifest, checks
   the SHA-256, and unpacks the files before the build of the app. The branch `main` reads the
   bucket of production, and each other branch reads the bucket of development.
4. **The daily run starts the Pages build.** After the export, the workflow asks the Pages API for
   a new deployment of `dev` or `main`, with a token from Secret Manager.

## Options Considered

Compared on 2026-12-04, against the Pages project as the Cloudflare API showed it.

| Option | Pages project | Secret in Cloudflare | New infrastructure | Data change without a frontend build |
| ------ | ------------- | -------------------- | ------------------ | ------------------------------------ |
| **A (chosen):** the Pages build fetches a release from a public bucket | Unchanged | None | Two buckets, an API token in Secret Manager | No |
| B: the export uploads to a second Pages project for data, by Direct Upload | A second project, `data.arkadic.dev` | None | A project, a domain, CORS, the upload tool in the job | Yes |
| C: the export commits the files to the frontend repository | Unchanged | None | A write token for the frontend repository | No |
| D: the files in R2 (ADR 0106, option D) | Unchanged | None | A bucket, a domain, a copy step | Yes |
| E: the Pages build reads a private bucket with a key | Unchanged | A key of a service account | Two buckets, a long-lived key | No |

| Option for the writer | Keeps `null` in a column | One file per company | Bytes billed |
| --------------------- | ------------------------ | -------------------- | ------------ |
| **Rust binary on extracts (chosen)** | Yes | Yes | 0, an extract job bills nothing |
| `EXPORT DATA` of JSON built in SQL | No: a BigQuery array holds no `NULL` | No: it writes shards | The bytes of the query |

Facts behind the tables:

- `wrangler pages deploy` can deploy to a project with a Git source. But each deployment holds the
  whole site, so an upload of the data alone to `arkad-frontend` serves no app. B needs a second
  project.
- The files are public on the site. A public bucket of the same files shows nothing new.
- The company file of Apple is 63 KB, and 15 KB compressed (ADR 0106). About 6,500 company files
  give an archive of an estimated 50 to 100 MB.
- A daily deploy of both branches uses about 60 of the 500 builds a month of the free plan
  ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04).
- Each fetch of the archive is internet egress of GCS. The SKU `22EB-AAE8-FBCD`, "Download
  Worldwide Destinations (excluding Asia & Australia)", bills the first 100 GiB of a month at 0,
  then US$0.12 per GiB. About 100 builds a month fetch about 10 GB.

Why A won:

- A changes neither the Pages project nor its settings, and keeps no secret in Cloudflare.
- B moves the data to another origin and needs an upload tool, which no static binary of this
  workspace holds.
- C puts about 6,500 changed files into the history of the frontend each day.
- D adds the infrastructure that ADR 0106 rejected below 20,000 files.
- E stores a key with no expiry outside GCP.

## Consequences

- Each data change starts a frontend build. A build takes the minutes of `npm run build`.
- A failed check writes no manifest, so each later build uses the last good release.
- A preview branch of the frontend builds with the data of development.
- The bucket `<project>-gold-files` is the only bucket with public read. Its files are already
  public on the site.
- The egress of the archive stays below the 100 GiB a month that GCS bills at 0, up to about
  1,000 builds a month.
- The token of the Pages API must come from OpenTofu or from the owner. `deploy/tofu/cloudflare/`
  has no CD yet.

## Open Questions

- The Pages API documents the field `branch` on a new deployment of a project with a Git source.
  No run has checked it. STA-715 checks it, and a deploy hook of the project replaces it if it
  fails.
- The files pass 20,000, or the data must change without a frontend build: option D returns.

## Sources

- The Cloudflare API, read on 2026-12-04 with an account token:
  `GET /accounts/<account>/pages/projects/arkad-frontend`. It shows the GitHub source, the build
  command `npm run build`, and the output directory `dist`.
- ([Pages Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/),
  accessed 2026-12-04): `wrangler pages deploy` on a project with a Git source.
- ([Pages create deployment](https://developers.cloudflare.com/api/resources/pages/subresources/projects/subresources/deployments/methods/create/),
  accessed 2026-12-04): the field `branch`, which deploys the `HEAD` of the branch, and the
  permission "Pages Write".
- The Cloud Billing catalog, service `95FF-2EF5-5EA1` (Cloud Storage), SKU `22EB-AAE8-FBCD`,
  read on 2026-12-04.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the size of the company file of
  Apple.
