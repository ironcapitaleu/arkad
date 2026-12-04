# ADR 0109: The Pages Build Fetches the Gold Files From a Release in GCS

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-04 ([STA-707 comment `39026701`](https://linear.app/state-machine/issue/STA-707#comment-39026701), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) ships the gold files with the frontend
on Cloudflare Pages. It leaves open how the files reach the deploy, and what writes them. On
2026-12-04 the project lead chose a bucket and a deploy hook, and no Pages API token.

[ADR 0107](0107-shared-pages-project-with-a-domain-per-environment.md) keeps one Pages project,
`arkad-frontend`, for both environments. The Git integration of Pages builds it from
`ironcapitaleu/frontend` with `npm run build`: the branch `main` for `arkadic.com`, and `dev` for
`arkadic.dev`. No OpenTofu state manages the project.

The choice binds the export job ([STA-714](https://linear.app/state-machine/issue/STA-714),
accessed 2026-12-04), the daily run (STA-715), the bucket and the secret of STA-708, and the build
of the frontend (STA-720).

Terms:

- **Release**: one archive with all gold files of one build, and its manifest, under
  `releases/<as_of>-<build_id>/` in the bucket.
- **Pointer**: the object `latest.json`, which names the latest good release and its SHA-256.
- **Deploy hook**: a URL of a Pages project. A `POST` to it starts a build of one branch.

## Decision

1. **A Rust binary, `gold-export`, publishes the files.** It reads the table `gold.files` with
   `tabledata.list`, which bills nothing. It checks each file against its schema in
   `gold/contract/`.
2. **The export writes a release and the pointer to a public bucket.** The bucket
   `<project>-gold-files` grants public read. The export writes
   `releases/<as_of>-<build_id>/gold.tar.gz` and `releases/<as_of>-<build_id>/manifest.json`.
   Then it writes `latest.json`, with `Cache-Control: no-store`. A failed check writes no pointer.
   A lifecycle rule deletes each release after 90 days.
3. **The daily run calls the deploy hook of the branch `dev`.** The workflow `daily-run` reads the
   hook URL from the secret `pages-deploy-hook` in Secret Manager. It calls the hook only after
   the export succeeds.
4. **The Pages build downloads the release.** Before `npm run build`, a script of the frontend
   reads the pointer, downloads the archive, checks the SHA-256 and each `schema_version`, and
   unpacks the files. `dev` and each preview read the bucket of dev. `main` uses the fixtures
   until production has a release.

## Options Considered

Compared on 2026-12-04, against the Pages project as the Cloudflare API showed it.

| Option | Secret | New infrastructure | Data change without a frontend build |
| ------ | ------ | ------------------ | ------------------------------------ |
| **A (chosen):** bucket with releases and a pointer, deploy hook | The hook URL, in Secret Manager | A public bucket, a deploy hook, a secret | No |
| B: as A, but the daily run starts the build through the Pages API | An API token with "Pages Write", in Secret Manager | A public bucket, an API token | No |
| C: the export commits the files to the frontend repository | A write token for `ironcapitaleu/frontend` | None | No |
| D: the files in R2 (ADR 0106, option D) | A Cloudflare token for R2 | An R2 bucket, a domain, a copy step | Yes |
| E: as A, but a private bucket, and the Pages build downloads through a V4 signed URL | A key of a service account: in Secret Manager if the daily run signs, in the settings of the Pages project if the build signs | A step that signs the URL | No |
| F: as A, but a private bucket, and a build-only endpoint of `/v1`, such as `GET /v1/internal/gold/latest`, serves the release | A token for the endpoint, in the settings of the Pages project | The API in each environment, the endpoint, the token | No |

| Option for the writer | Checks before publishing | Bytes billed |
| --------------------- | ------------------------ | ------------ |
| **Rust binary that pages through `gold.files` (chosen)** | Each file against its schema | 0 |
| `EXPORT DATA` of `gold.files` | None | The bytes of the query |

Facts behind the tables:

- A deploy hook builds one branch of the project. Its URL holds the secret, and it grants nothing
  else ([Pages deploy hooks](https://developers.cloudflare.com/pages/configuration/deploy-hooks/),
  accessed 2026-12-04).
- An API token with "Pages Write" can create and delete deployments of every Pages project of the
  account
  ([Pages create deployment](https://developers.cloudflare.com/api/resources/pages/subresources/projects/subresources/deployments/methods/create/),
  accessed 2026-12-04).
- The files are public on the site. A public bucket of the same files shows nothing new.
- The company file of Apple is 63 KB, and 15 KB compressed (ADR 0106). The files cover 15,298
  companies on 2026-12-04. If each file compresses to 15 KB at most, the archive holds at most
  about 230 MB.
- Each fetch of the archive is internet egress of GCS. The SKU `22EB-AAE8-FBCD`, "Download
  Worldwide Destinations (excluding Asia & Australia)", bills the first 100 GiB of a month at 0,
  then US$0.12 per GiB.
- A V4 signed URL expires after 604,800 seconds (7 days) at most
  ([Signed URLs](https://docs.cloud.google.com/storage/docs/access-control/signed-urls), accessed
  2026-12-04). The Pages build has no identity in Google Cloud, so it cannot sign a URL without a
  key.
- `deploy/tofu/` holds no service of the API, and the company routes of `/v1` answer
  `not_implemented` (ADR 0106). The settings of the Pages project live outside OpenTofu (ADR 0107).
- Pages on the free plan builds up to 500 times a month. A daily build of `dev` uses about 30
  ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04).

Why A won:

- The project lead chose A over B on 2026-12-04. A hook starts a build of one branch only, but a
  token can change every Pages project of the account.
- C puts about 15,300 changed files into the history of the frontend each day.
- D adds the infrastructure that ADR 0106 rejected below 20,000 files.
- E: if the daily run signs the URL, a build of `dev` or of a preview fails 7 days after the last
  release. If the Pages build signs it, a key of a service account sits outside Google Cloud and
  never expires.
- F needs `/v1` in both environments, which does not run today. A person sets its token by hand,
  and each build sends the archive through the API. The files are public on the site after the
  deploy, so a private bucket keeps nothing secret.
- `EXPORT DATA` writes shards and runs no check before the files are public.

## Consequences

- Each data change starts a build of `dev`. A build takes the minutes of `npm run build`.
- A failed check writes no pointer, so each later build uses the last good release.
- A preview branch of the frontend builds with the data of dev. A failed download makes a preview
  use the fixtures, and fails the build of `dev`.
- The bucket `<project>-gold-files` is the only bucket with public read. Its files are already
  public on the site.
- At about 230 MB an archive, about 400 builds a month stay below the 100 GiB of free egress.
- A person creates the deploy hook in the settings of the Pages project and stores its URL in the
  secret. No OpenTofu state holds the hook.
- `main` builds with the fixtures. No step starts a build of `main` with real data.

## Open Questions

- How production gets its releases and a hook of `main`. A production gold build answers it.
- If the files pass 20,000, or the data must change without a frontend build, option D returns.
- If `/v1` runs in both environments, or a policy forbids a public bucket, option F returns.

## Sources

- The decisions of the lead on 2026-12-04: [STA-707 comment `c8cca06b`](https://linear.app/state-machine/issue/STA-707#comment-c8cca06b-8b7b-4707-9da7-61d9fb7a4cdf)
  (accessed 2026-12-04).
- The Cloudflare API, read on 2026-12-04 with an account token:
  `GET /accounts/<account>/pages/projects/arkad-frontend`. It shows the GitHub source, the build
  command `npm run build`, and the output directory `dist`.
- ([Pages deploy hooks](https://developers.cloudflare.com/pages/configuration/deploy-hooks/),
  accessed 2026-12-04): a hook builds one branch.
- ([Pages create deployment](https://developers.cloudflare.com/api/resources/pages/subresources/projects/subresources/deployments/methods/create/),
  accessed 2026-12-04): the permission "Pages Write".
- The Cloud Billing catalog, service `95FF-2EF5-5EA1` (Cloud Storage), SKU `22EB-AAE8-FBCD`,
  read on 2026-12-04.
- `bq query` in `arkad-dev-516509` on 2026-12-04, job `gold_measure_coverage_1796405516`: the
  count of companies.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the size of the company file of
  Apple.
