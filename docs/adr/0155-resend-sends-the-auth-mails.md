# ADR 0155: Resend Sends the Mails of Supabase Auth

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The owner, in the chat of [STA-586](https://linear.app/state-machine/issue/STA-586) (accessed 2026-12-23) |
| Ticket | [STA-589](https://linear.app/state-machine/issue/STA-589), accessed 2026-12-23 |

## Context

Both Supabase projects run on the Free plan ([ADR 0127](0127-supabase-free-plan.md)). On that plan
Supabase rejects a changed mail template while its own mail server sends the mails. The push of the
settings to development fails with `400 entitlement_required`, and the message asks for a paid plan
or a custom SMTP server. The server of Supabase also sends only 2 mails an hour, and only to
addresses of the team.

The sign-in needs the templates, because they hold the code and the link
([ADR 0038](0038-sign-in-mail-with-code-and-link.md)). The choice binds the push of the settings
(STA-586), the DNS records, and the secrets of each environment (STA-589).

## Assumptions

- Both environments together send fewer than 100 mails a day. A day above that limit shows this to
  be false.
- Supabase accepts the templates in the same request that turns on the SMTP server. The first push
  with SMTP on shows whether this holds.

## Decision

1. **Resend sends the mails of Supabase Auth in both environments**, through `smtp.resend.com`.
2. **Each environment sends from `mail.<canonical domain>`**, such as `mail.arkadic.dev`, in the
   Resend region `eu-west-1`. A subdomain keeps the reputation of these mails apart from the main
   domain.
3. **OpenTofu creates the DNS records.** The owner makes the domain and the API key in Resend by
   hand.

## Options Considered

Compared on 2026-12-23 from the documentation of the services and the two tickets.

| Option | Cost | Limit | Login |
| ------ | ---- | ----- | ----- |
| **A (chosen): Resend, free plan** | $0 | 100 mails a day, 3,000 a month, 3 domains | An API key per environment |
| B: Google Workspace | Paid per user | A daily limit per user | The login of one person |
| C: Supabase Pro plan | $25 a month | 2 mails an hour with the server of Supabase | None |

- A costs nothing, and its API key belongs to no person.
- B ties the sign-in to the account of one person and reports no bounces. STA-589 rules it out for
  production.
- C allows the templates, but the limit of 2 mails an hour stays on every plan.

## Consequences

- Both environments share the 100 mails a day if they use one Resend account.
- `mail.<canonical domain>` has no MX record, so nobody can reply to a sign-in mail.
- The DMARC record is on the canonical domain, so it covers every mail of that domain and of its
  subdomains. The policy is `p=none`. A receiving server gets no request to reject a forged mail.
- Resend receives the email address of each user who signs in.

## Open Questions

- When to set a stricter DMARC policy. The first real users in production raise this question. The
  record names no address for reports (`rua`), so no data shows yet when a stricter policy is safe.
- Whether the project needs a data processing agreement with Resend. The owner answers this before
  the first real user signs up.
- When to pay for Resend. A day near 100 mails reopens the choice of the plan.

## Sources

- [STA-586 comment `eec8a7f4`](https://linear.app/state-machine/issue/STA-586#comment-eec8a7f4),
  accessed 2026-12-23: the answer of Supabase to the push, and the two SMTP options.
- [STA-589](https://linear.app/state-machine/issue/STA-589), accessed 2026-12-23: the limits of
  Google Workspace.
- [Account quotas and limits of Resend](https://resend.com/docs/knowledge-base/account-quotas-and-limits),
  accessed 2026-12-23: 100 mails a day, 3,000 a month, 3 domains.
- [Custom SMTP of Supabase Auth](https://supabase.com/docs/guides/auth/auth-smtp), accessed
  2026-12-23: 2 mails an hour on every plan, only to addresses of the team, and custom SMTP on the
  Free plan.
- [ADR 0127](0127-supabase-free-plan.md): the price of the Pro plan.
