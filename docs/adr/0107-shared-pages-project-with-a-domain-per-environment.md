# ADR 0107: One Shared Pages Project, One Domain per Environment

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 ([STA-696 comment `4a12b850`](https://linear.app/state-machine/issue/STA-696#comment-4a12b850), accessed 2026-12-04). Amendment 1: Accepted by the owner on 2026-12-04 ([STA-696 comment `e1546260`](https://linear.app/state-machine/issue/STA-696#comment-e1546260), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The owner |
| Ticket | [STA-696](https://linear.app/state-machine/issue/STA-696), accessed 2026-12-04 |

## Context

The frontend must serve at `arkadic.dev` in development and at `arkadic.com` and `arkadic.eu` in
production. The Cloudflare account, read through the API on 2026-12-04, holds:

- One Pages project, `arkad-frontend`, with the host `frontend-3l9.pages.dev`. It builds
  `ironcapitaleu/frontend` through the Git integration of Pages. The production branch is `main`,
  and each other branch gets a preview.
- The zones `arkadic.dev`, `arkadic.com`, and `arkadic.eu`, active, with no DNS record and no
  ruleset.
- The domains `ironcapital.eu` and `ironcapital.app` on the same project. Their apex points to
  `frontend-3l9.pages.dev`. Their `dev` name points to `dev.frontend-3l9.pages.dev`, the alias of
  the branch `dev`.
- No Turnstile widget.

[ADR 0090](0090-one-opentofu-root-for-every-environment.md) gives each environment its own state
and its own values, and Amendment 2 puts Cloudflare into `deploy/tofu/cloudflare/`. One Pages
project serves both environments. So the choice is which state holds the project, and how each
environment reaches its own branch. The choice binds `deploy/tofu/cloudflare/`, the deploy of the
frontend, and each later domain of the frontend.

**Canonical domain**: the one domain of an environment that serves the frontend. Each other host
of the environment redirects to it with a 301.

## Decision

1. **Both environments share the Pages project `arkad-frontend`.** No OpenTofu state manages the
   project. The Git integration of Pages deploys `main` and every other branch, as it does today.
2. **Each environment adds its canonical domain to the project.** `deploy/tofu/cloudflare/`
   creates the custom domain and a CNAME record to `pages_target`. Production points to the
   project host, which serves `main`. Development points to the alias of the branch `dev`.
3. **`arkadic.com` is the canonical domain of production.** `arkadic.eu`, `www.arkadic.com`, and
   `www.arkadic.eu` redirect to it with a 301. In development, `www.arkadic.dev` redirects to
   `arkadic.dev`. The redirect keeps the path and the query string.
4. **`arkadic.dev` is public.** No Cloudflare Access policy protects it.
5. **Each environment has its own Turnstile widget**, which allows only its canonical domain.

## Amendment 1: The pages.dev Host Redirects to the Canonical Domain

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 ([STA-696 comment `e1546260`](https://linear.app/state-machine/issue/STA-696#comment-e1546260), accessed 2026-12-04) |
| Date | 2026-12-04 |

**Reason.** The account holds a Bulk Redirect list, `arkad_frontend`, and an account rule
`http.request.full_uri in $arkad_frontend`, read through the API on 2026-12-04. One item of the
list sends `dev.frontend-3l9.pages.dev` to `https://dev.ironcapital.app`. A `pages.dev` host is in
no zone of the account, so a redirect rule of a zone cannot reach it. Without a redirect, each
`pages.dev` host serves a second copy of the site.

**Decision.** Each environment adds one item to the list `arkad_frontend`: its `pages_target`
redirects to its canonical domain with a 301, with the path and the query string. The item does
not include the subdomains of `pages_target`, because the previews of the branches live there. The
list and its account rule stay outside OpenTofu, as the Pages project does.

**Consequences.**

- `frontend-3l9.pages.dev` redirects to `arkadic.com`, and `dev.frontend-3l9.pages.dev` to
  `arkadic.dev`. The preview of each other branch stays reachable at its own `pages.dev` host.
- The item of `dev.frontend-3l9.pages.dev` that sends it to `dev.ironcapital.app` must go before
  the first apply in development, because the sources collide.

## Options Considered

Compared on 2026-12-04, against the account as the API showed it.

| Option | Who holds the project | Change to the frontend deploy | Parity of the two roots |
| ------ | --------------------- | ----------------------------- | ----------------------- |
| **A (chosen): shared project, a domain per environment** | Nobody. The Git integration holds the build | None | Same code, other values |
| B: a project per environment, created by each root | Each environment | CI uploads with `wrangler pages deploy`, with a token per environment | Same code, other values |
| C: shared project, held by the root of production | Production | None | Production creates a resource that development lacks |

- A keeps the deploy of the frontend as it is, and adds nothing that one environment holds and the
  other lacks.
- B gives each environment its own build settings, but moves the build of the frontend into CI.
  The owner chose A on 2026-12-04.
- C needs a variable that only production sets, and an apply of production can change the build of
  development.

For the canonical domain, the owner chose `arkadic.com` over `arkadic.eu`, and the 301 over a
second custom domain. A second custom domain needs both origins in Supabase Auth, in the sign-in
apps, and in the Turnstile widget. It splits the session of a user between two origins, and it
shows search engines two copies of each page.

## Consequences

- A setting of the build, such as `VITE_TURNSTILE_SITE_KEY`, is a variable of the Pages project.
  Its value for production sits under "Production", and its value for development under
  "Preview". So every preview branch builds with the values of development.
- The branch `dev` of `ironcapitaleu/frontend` must exist, or `arkadic.dev` serves nothing.
- A change of the production branch or of the project name is a change of the values of
  `pages_target` and `pages_project`, not of the code.
- The domains `ironcapital.eu` and `ironcapital.app` stay on the project, outside OpenTofu.

## Open Questions

- If a build setting must differ between a preview branch and development, option B returns. The
  owner decides then.
- The removal of the `ironcapital.*` domains from the project belongs to its own ticket.

## Sources

- The Cloudflare API, read on 2026-12-04 with an account token: `GET /zones`,
  `GET /zones/<zone>/dns_records`, `GET /zones/<zone>/rulesets`,
  `GET /accounts/<account>/pages/projects`, and `GET /accounts/<account>/challenges/widgets`, `GET /accounts/<account>/rules/lists`, and
  `GET /accounts/<account>/rulesets/phases/http_request_redirect/entrypoint`.
- The answers of the owner in the chat of the session of STA-696, 2026-12-04: the canonical domain
  `arkadic.com`, a public `arkadic.dev`, the zones on the account, one shared Pages project, a 301
  for `arkadic.eu`, and Turnstile widgets in code.
- ([Add a custom domain to a branch](https://developers.cloudflare.com/pages/how-to/custom-branch-aliases/),
  accessed 2026-12-04).
- ([Redirect *.pages.dev to a custom domain](https://developers.cloudflare.com/pages/how-to/redirect-to-custom-domain/),
  accessed 2026-12-04).
