# ADR 0109: The Pages Build Fetches the Gold Files From a Release in GCS

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-04 ([STA-707 comment `39026701`](https://linear.app/state-machine/issue/STA-707#comment-39026701), accessed 2026-12-04). [Amendment 1](#amendment-1-two-more-rejected-options): Accepted by the project lead on 2026-12-05 ([STA-707 comment `fd248f21`](https://linear.app/state-machine/issue/STA-707#comment-fd248f21), accessed 2026-12-05) |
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

## Amendment 1: Two More Rejected Options

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-707 comment `fd248f21`](https://linear.app/state-machine/issue/STA-707#comment-fd248f21), accessed 2026-12-05) |
| Date | 2026-12-05 |

**Reason.** The section "Options Considered" does not name two options that keep the bucket
private. The repository facts below hold at commit `7557ec79` on 2026-12-05.

**Decision.** The decision stays as it is. Options E and F join the options that lost to A.

| Option | Secret | New infrastructure | Data change without a frontend build |
| ------ | ------ | ------------------ | ------------------------------------ |
| E: a private bucket, and the public pointer holds a signed URL of each release | None: the public pointer shows the signed URL | A signing step, an IAM grant to sign | No |
| F: a private bucket, read by a build-only endpoint of `/v1` | A token of the endpoint, as a secret of the Pages project | A deployed `/v1` service, the endpoint, the token | No |

Facts behind the table:

- The Pages build runs on Cloudflare and has no identity in Google Cloud. The only workload
  identity provider of the project trusts GitHub Actions of `ironcapitaleu/arkad`
  (`deploy/tofu/workload_identity.tf`). So the build cannot sign a URL, and the export must sign
  it when it writes the release. The export has no key, so it signs through IAM and needs the
  permission `iam.serviceAccounts.signBlob` on its own service account.
- A deploy hook takes no parameters. So the build reads the signed URL from a fixed place: the
  pointer. If the pointer is public, anyone who reads it can fetch the archive. If the pointer is
  private, the build cannot read it.
- A V4 signed URL expires after 604,800 seconds, 7 days, at most
  ([Signed URLs](https://docs.cloud.google.com/storage/docs/access-control/signed-urls), accessed
  2026-12-05).
- In F, an endpoint such as `GET /v1/internal/gold/latest` returns the manifest and the archive.
  The service account of the API reads the bucket. The Pages build calls the endpoint with the
  token.
- `/v1` is not deployed. `deploy/tofu/` holds a Cloud Run job, `etl`, and no Cloud Run service.
  The company routes of `/v1` answer `not_implemented`
  ([ADR 0106](0106-gold-in-bigquery-served-as-static-files.md)).
- No OpenTofu state manages the Pages project
  ([ADR 0107](0107-shared-pages-project-with-a-domain-per-environment.md)). So a person sets the
  token of F in the settings of the project.

Why E and F lose to A:

- E hides only the older releases. The pointer shows the URL of the latest release, and the site
  shows its files.
- E: if no export runs for 7 days, the signed URL in the pointer expires. Each later Pages build
  then fails to fetch the files. Under A, the Pages build uses the last good release for 90 days,
  until the lifecycle rule deletes it.
- F gains a private bucket, a token that reads one endpoint and that a person can revoke, and a
  log of each fetch. It costs a deploy of `/v1`, a token that a person sets, and a pass of the
  archive through the API on each Pages build. It hides nothing new, because each deploy makes the
  same files public on the site.

**Consequences.**

- Nothing in the code or the infrastructure changes.

**Open Questions.**

- F returns when `/v1` runs in both environments, or when a policy forbids a public bucket.

**Sources.**

- `deploy/tofu/workload_identity.tf` and `deploy/tofu/jobs.tf` at commit `7557ec79`.
- ([Signed URLs](https://docs.cloud.google.com/storage/docs/access-control/signed-urls), accessed
  2026-12-05): the longest expiration of a V4 signed URL.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the company routes of `/v1`.
- [ADR 0107](0107-shared-pages-project-with-a-domain-per-environment.md): the Pages project
  outside OpenTofu.

## Amendment 2: `main` Reads the Bucket of Development

Date: 2026-12-22. Decided by: the agent of
[STA-918](https://linear.app/state-machine/issue/STA-918), accessed 2026-12-22. The project lead
asked in the chat to "sort out main data", and the agent chose the option. Reason: production has no gold build, and the
fixtures hold six companies without the filed share counts. So `arkadic.com` cannot show what
`arkadic.dev` shows.

1. **A build of `main` reads the latest release in the bucket of development.** This replaces the
   last sentence of decision 4 and the last bullet of the section "Consequences". A failed download
   or check fails the build, and Pages keeps the last good deployment.
2. **The rule holds until production has a release.** Then `main` reads the bucket of production.

| Option | Companies on `arkadic.com` | Cost |
| ------ | -------------------------- | ---- |
| **The bucket of development (chosen)** | 15,311 | One archive of 76 MB for each build of `main` |
| New fixtures | Six | A new copy of the files after each change of the format |
| A gold build in production first | Every filer in the silver of production | The pipeline of production, which does not exist |

The first row is the release `2026-12-22-49fb6936-3fd7-41d8-b323-4ac5838e0059` of development, read
on 2026-12-22. The `Content-Length` of a `HEAD` request for its archive is 75,586,727 bytes. Its
folder `companies/` holds 15,311 files.

Consequences:

- The data of `main` has the date of its last build. The daily run calls only the hook of `dev`.
- A wrong value in the gold files of development reaches `arkadic.com` with the next build of `main`.
- `main` depends on the bucket of development. If the bucket fails, no build of `main` succeeds. This
  also blocks an urgent fix that has nothing to do with the data.
- A new schema version reaches `main` at its next build. If the frontend on `main` does not read the
  version, the build fails. So `main` must read the old and the new version before gold writes the
  new one, as [ADR 0122](0122-company-file-version-3-with-products-and-parts.md) decides for
  version 3.
- The gold files cover every filer in silver
  ([ADR 0110](0110-gold-files-cover-every-10-k-and-10-q-filer.md)). If production writes its first
  release before its backfill is complete, the switch of decision 2 removes companies from
  `arkadic.com`.

Open questions. The first one narrows the question on a hook of `main` in the section "Open
Questions":

- Whether the daily run also calls a hook of `main`. A person must create that hook.
- Whether the switch to the bucket of production waits until it covers the same companies.

## Amendment 3: A Workflow of the Frontend Calls the Hook of `main`

Date: 2026-12-25. Decided by: the project lead, who approved the data update of `arkadic.com` in the
chat, and the agent of [STA-1054](https://linear.app/state-machine/issue/STA-1054), accessed
2026-12-25, who chose the caller. Reason: Amendment 2 left open whether the daily run also calls a
hook of `main`. The project lead then asked for both hooks in one place.

1. **The daily run calls only the hook of `dev`.** The GitHub workflow `production-data.yaml` of
   `ironcapitaleu/frontend` calls the hook of `main`. It runs three times a day, and it calls the
   hook only if `arkadic.dev` serves newer data than `arkadic.com`.
2. **Each URL lives where its caller reads it.** The URL of `main` is the secret
   `PRODUCTION_DEPLOY_HOOK_URL` of the repository `ironcapitaleu/frontend`. The URL of `dev` stays in
   `pages-deploy-hook`. So one place, the settings of the Pages project in Cloudflare, lists both
   hooks, and the URLs stay apart, because each caller reads its own store.

| Option for the URL of `main` | Change |
| ---------------------------- | ------ |
| **A secret of the repository of the caller (chosen)** | None in this repository |
| A new version of `pages-deploy-hook` | `daily-run` reads the latest version, so it builds `main`, and `arkadic.dev` gets no new data |
| A second secret in Secret Manager | A secret and a grant in OpenTofu, and a login to Google Cloud in the workflow of the frontend |

Consequences:

- New data reaches `arkadic.dev` first. `arkadic.com` follows a few hours later.
- A wrong value in the gold files of development reaches `arkadic.com` within hours, with no release
  and no person between them.
- If a build of `main` fails, `arkadic.com` stays older, so each later run calls the hook again.
- GitHub starts the schedule only after a release puts the workflow on `main` of the frontend. Until
  then, `arkadic.com` gets new data only with a release.

Open question: what starts a build of `main` after it reads the bucket of production (Amendment 2,
decision 2). The comparison with `arkadic.dev` no longer fits then.

Sources: `production-data.yaml`, `scripts/production-data/`, and ADR 0075 of
`ironcapitaleu/frontend` at commit `60e955c`, and `deploy/workflows/daily-run.yaml` at commit
`57ef5b8`.

## Options Considered

Compared on 2026-12-04, against the Pages project as the Cloudflare API showed it.

| Option | Secret | New infrastructure | Data change without a frontend build |
| ------ | ------ | ------------------ | ------------------------------------ |
| **A (chosen):** bucket with releases and a pointer, deploy hook | The hook URL, in Secret Manager | A public bucket, a deploy hook, a secret | No |
| B: as A, but the daily run starts the build through the Pages API | An API token with "Pages Write", in Secret Manager | A public bucket, an API token | No |
| C: the export commits the files to the frontend repository | A write token for `ironcapitaleu/frontend` | None | No |
| D: the files in R2 (ADR 0106, option D) | A Cloudflare token for R2 | An R2 bucket, a domain, a copy step | Yes |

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
- Pages on the free plan builds up to 500 times a month. A daily build of `dev` uses about 30
  ([Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits), accessed
  2026-12-04).

Why A won:

- The project lead chose A over B on 2026-12-04. A hook starts a build of one branch only, but a
  token can change every Pages project of the account.
- C puts about 15,300 changed files into the history of the frontend each day.
- D adds the infrastructure that ADR 0106 rejected below 20,000 files.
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
