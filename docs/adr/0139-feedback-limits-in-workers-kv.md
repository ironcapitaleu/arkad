# ADR 0139: Limit the Feedback Reports in Workers KV

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The owner, in the chat: a Turnstile check and a limit per IP in KV, on the free tier. Claude, within its task: the HMAC key and the expiry of each key |
| Ticket | None |

## Context

The frontend gets an in-app feedback panel. A Cloudflare Pages Function at `/api/feedback` of the
frontend files each report as a Linear issue. The frontend has no sign-in yet, so anybody can send
a report. The function must stop a script that files issues in bulk, and it must stay on the free
tier of Cloudflare.

The choice binds `deploy/tofu/cloudflare/`, the Pages project `arkad-frontend`, and the feedback
function of `ironcapitaleu/frontend`, which reads the binding `FEEDBACK_LIMITS` and the secrets
`TURNSTILE_SECRET_KEY` and `FEEDBACK_HASH_KEY`.

**Visitor key**: the HMAC-SHA-256 of the IP of a request, from the header `CF-Connecting-IP`, with
the secret `FEEDBACK_HASH_KEY` of the Pages project.

## Decision

1. **The function accepts a report only with a valid token of the Turnstile widget of the contact
   page.** No second widget exists. The widget allows only the canonical domain, so the check holds
   on `arkadic.dev` and `arkadic.com`, not on the `pages.dev` preview of a branch.
2. **The function counts the reports of each visitor in the KV namespace
   `arkad-frontend-feedback-limits-<environment>`, bound as `FEEDBACK_LIMITS`.** It allows 5
   reports an hour and 20 a day.
3. **A key holds the visitor key, never the IP.** A key of the hour expires after 1 hour, and a key
   of the day after 1 day, through `expirationTtl`. The namespace holds no other data.
4. **The limit is soft.** KV has no atomic increment, so parallel requests of one visitor can pass
   it by a few reports. A write that KV refuses does not block a report.

## Options Considered

Read on 2026-12-21 from the Cloudflare documentation of Workers KV, Durable Objects, D1, and the
Rate Limiting binding.

| Option | Exact count | Periods | New resource kinds | Free tier |
| ------ | ----------- | ------- | ------------------ | --------- |
| **A: Workers KV (chosen)** | No, eventual | Any, through `expirationTtl` | One namespace | 1,000 writes a day |
| B: Durable Object | Yes | Any | A Worker script outside Pages | Yes |
| C: D1 | Yes | Any, through a query | A database, a schema, migrations | Yes |
| D: Rate Limiting binding | Per location | 10 s or 60 s only | One binding | Yes |

- A needs one resource and no schema. A soft limit suffices against a script that files issues.
- B gives an exact count, but Pages Functions cannot define a Durable Object, so it adds a Worker
  of its own to build and deploy.
- C gives an exact count at the cost of a schema and migrations for two counters.
- D cannot express 5 an hour or 20 a day.
- An unsalted SHA-256 of an IPv4 address is reversible by trying all 2³² addresses. An HMAC with a
  secret is not, as long as the secret stays in the Pages project.

## Consequences

- A report writes 2 keys. On the free tier of KV, 1,000 writes a day hold about 500 reports a day.
  The KV pages do not say whether the limit is per account or per namespace. Past it, a write
  fails with an error until 00:00 UTC, and decision 4 lets the
  reports through, guarded by Turnstile only.
- KV allows one write a second per key, so a second report of one visitor in the same second can
  get a refused write. Decision 4 covers it.
- The owner generates `FEEDBACK_HASH_KEY` once per environment, with `openssl rand -hex 32`, and
  sets it in the Pages project. A new key starts every count at zero.
- A preview of a branch binds the namespace of development, but its Turnstile check fails, because
  the widget does not allow `pages.dev`.

## Open Questions

- Sign-in. Once the frontend has accounts, a limit per account replaces the limit per visitor, and
  this ADR is open again.
- The rate of reports. If the reports exceed about 500 a day, or abuse passes the soft limit, B is
  the next option.

## Sources

- [Workers KV limits](https://developers.cloudflare.com/kv/platform/limits/), accessed 2026-12-21
- [Pages Functions bindings](https://developers.cloudflare.com/pages/functions/bindings/), accessed 2026-12-21
- [Workers KV pricing](https://developers.cloudflare.com/kv/platform/pricing/), accessed 2026-12-21
- [Rate Limiting binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/), accessed 2026-12-21
