# ADR 0139: Limit the Feedback Reports in Workers KV

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The owner, in the chat: a Turnstile check and a limit per IP in KV, on the free tier. Claude, within its task and its review: the HMAC key, the window keys, and the IPv6 `/64` |
| Ticket | None |

## Context

The frontend gets an in-app feedback panel. A Cloudflare Pages Function at `/api/feedback` of the
frontend files each report as a Linear issue. The frontend has no sign-in yet, so anybody can send
a report. The function must stop a script that files issues in bulk, and it must stay on the free
tier of Cloudflare.

The choice binds `deploy/tofu/cloudflare/`, the Pages project `arkad-frontend`, and the feedback
function of `ironcapitaleu/frontend`, which reads the binding `FEEDBACK_LIMITS` and the secrets
`TURNSTILE_SECRET_KEY` and `FEEDBACK_HASH_KEY`.

**Visitor ID**: the HMAC-SHA-256, with the secret `FEEDBACK_HASH_KEY` of the Pages project, of the
IPv4 address of a request, or of the first 64 bits of its IPv6 address. The function reads the
address from the header `CF-Connecting-IP`, parses it, and takes the first 4 groups of an IPv6
address after it expands `::`.

## Assumptions

- The Cloudflare account stays on the free tier.
- The reports stay under about 500 a day.
- Abuse comes from one script on one line, not from many lines at once.

## Decision

1. **The function accepts a report only with a valid token of the Turnstile widget of the contact
   page.** No second widget exists. The widget allows only the canonical domain, so the check holds
   on `arkadic.dev` and `arkadic.com`, not on the `pages.dev` preview of a branch.
2. **The function counts the reports of each visitor in the KV namespace
   `arkadic-frontend-feedback-limits-<environment>`, bound as `FEEDBACK_LIMITS`.** It allows 5
   reports an hour and 20 a day.
3. **A KV key holds the visitor ID and the number of its window, never the IP.** A key of the hour
   is `hour:<visitor ID>:<floor(unix seconds / 3600)>`, and a key of the day is
   `day:<visitor ID>:<floor(unix seconds / 86400)>`. Each write sets `expirationTtl` to the length of
   the window. So each window has its own count, and a key ends at most one window after its
   window. The namespace holds no other data.
4. **The limit is soft.** KV has no atomic increment, so parallel requests of one visitor can pass
   it by a few reports. A write that KV refuses does not block a report.

## Options Considered

Read on 2026-12-21 from the Cloudflare documentation of Workers KV, Durable Objects, D1, and the
Rate Limiting binding.

| Option | Exact count | Periods | New resource kinds | Free tier |
| ------ | ----------- | ------- | ------------------ | --------- |
| **A: Workers KV (chosen)** | No, eventual | Any, through the window number in the KV key | One namespace | 1,000 writes a day |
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
- A line with IPv6 usually gets a whole `/64`. A visitor ID of the full IPv6 address lets a script
  pick a new address for each report, so the visitor ID takes the first 64 bits only.

## Consequences

- A report writes 2 keys. On the free tier of KV, 1,000 writes a day hold about 500 reports a day.
  The KV pages do not say whether the limit is per account or per namespace. Past it, a write
  fails with an error until 00:00 UTC, and decision 4 lets the
  reports through, guarded by Turnstile only.
- KV allows one write a second per key, so a second report of one visitor in the same second can
  get a refused write. Decision 4 covers it.
- The owner generates `FEEDBACK_HASH_KEY` once per environment, with `openssl rand -hex 32`, and
  sets it in the Pages project. A new key starts every count at zero.
- A window starts at a fixed time. So a visitor can send 10 reports in 2 minutes around the full
  hour, and 40 in about 6 hours around 00:00 UTC.
- Visitors behind one IPv4 address, such as an office, share one count.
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
