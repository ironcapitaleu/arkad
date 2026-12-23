# ADR 0127: Both Supabase Projects Run on the Free Plan

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-15 ([STA-323 comment `ebfe0b42`](https://linear.app/state-machine/issue/STA-323#comment-ebfe0b42), accessed 2026-12-15) |
| Date | 2026-12-15 |
| Deciders | The owner |
| Ticket | [STA-323](https://linear.app/state-machine/issue/STA-323), accessed 2026-12-15 |

## Context

`deploy/tofu/supabase/` creates one Supabase project for development and one for production. The
spike [STA-280](https://linear.app/state-machine/issue/STA-280) (accessed 2026-12-15) chose the
compute size `micro` for development and `small` for production. Both sizes need a paid plan. The
Pro plan costs $25 a month, with a $10 compute credit
([ADR 0001](0001-mvp-database.md), "Sources").

On 2026-12-15 the owner said that the project can use only the Free plan for now.

Facts of the Free plan, read on 2026-12-15:

- An account has two active Free projects. A paused project does not count.
- Each Free project has 500 MB of database storage.
- Supabase pauses a Free project after a week of low database activity. A project on a paid plan
  is never paused for inactivity.
- The compute size of a Free project is `nano`. Supabase sets `nano` only when it creates a
  project. A project cannot change to `nano` later.

## Decision

1. **Both projects run on the Free plan, with the compute size `nano`.** `instance_size` is
   `nano` in both environments.
2. **A move to a paid plan is a change of `instance_size`.** After the organization upgrades, an
   apply resizes each project in place, as STA-280 sized them.

## Amendment 1: The Free Plan Changes No Mail Template Without a Custom SMTP Server

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The owner, in the chat of [STA-586](https://linear.app/state-machine/issue/STA-586) (accessed 2026-12-23) |

**Reason.** The first push of `supabase/config.toml` to development failed on 2026-12-21 with
`400 entitlement_required`: "Email template modification is not available for free tier projects
using the default email provider. Please upgrade your plan or configure a custom SMTP provider." The
push sends all Auth settings in one request, so Supabase rejected every one of them. With a custom
SMTP server on, Supabase accepted the same push on 2026-12-23.

**Decision.** Both projects stay on the Free plan, and each project sends its mails through a custom
SMTP server ([ADR 0155](0155-resend-sends-the-auth-mails.md)).

**Consequences.**

- `SUPABASE_AUTH_EMAIL_SMTP_ENABLED` must be `true` before the first push to a project. Otherwise
  the push fails and changes no Auth setting.
- If someone turns SMTP off, the next push fails in the same way.

## Amendment 2: The Sources of Amendment 1, and One Untested Claim

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of [STA-586](https://linear.app/state-machine/issue/STA-586) (accessed 2026-12-23) |

**Reason.** Amendment 1 names no source for its facts, and it states an expectation as a fact.

**Correction.** Nobody tested what a push does after someone turns SMTP off. It can fail as the first
push did, because the push sends the templates again. It can also succeed, because the project
already holds the same templates. Do not rely on a failed push to show that SMTP is off. The
decision of Amendment 1 stays.

**Sources.**

- [STA-586 comment `eec8a7f4`](https://linear.app/state-machine/issue/STA-586#comment-eec8a7f4),
  accessed 2026-12-23: the push of 2026-12-21 and the answer of Supabase.
- [CD run 51344432782, attempt 2](https://github.com/ironcapitaleu/arkad/actions/runs/51344432782/attempts/2),
  accessed 2026-12-23: the push that turned SMTP on and changed both templates in one request.
  Attempt 1 failed with SMTP off, and attempt 3 found no difference.

## Options Considered

| Option | Cost a month | Paused after a week of low activity | Database storage |
| ------ | ------------ | ----------------------------------- | ---------------- |
| **A (chosen): Free plan, `nano`** | $0 | Yes | 500 MB per project |
| B: Pro plan, `micro` and `small`, as STA-280 chose | $25 plan, $10 `micro` and $15 `small` less the $10 credit, so $40 | No | Pro limits |

- A has no cost, which is the limit the owner set.
- B removes the pause and the storage limit, but it costs $40 a month, which the owner does not spend now.

## Consequences

- `api` and the sign-in of the frontend fail while a project is paused. A person restores the
  project in the dashboard.
- The database of `api` holds the API keys and the usage rows. Rows older than 400 days are
  deleted ([ADR 0117](0117-usage-rows-stay-400-days.md)). The 500 MB limit applies to them.
- The account holds no third active Free project, so the two projects made by hand must go before
  the first apply.
- The numbers of connections in [ADR 0076](0076-tokio-postgres-with-unnamed-statements.md) are for
  the size `small`. `nano` takes 60 direct connections and 200 pooler clients. Each instance of
  `api` holds at most 10 connections, so the pooler of one project holds 20 instances.

## Open Questions

- Whether the traffic of `api` keeps a project active. A first pause in production reopens this
  decision.
- When the owner pays for a plan. That event replaces this decision with option B.

## Sources

- [Billing FAQ](https://supabase.com/docs/guides/platform/billing-faq), accessed 2026-12-15: two
  active Free projects, the pause after a week of low activity, no pause on a paid plan.
- [Compute and Disk](https://supabase.com/docs/guides/platform/compute-and-disk), accessed
  2026-12-15: 60 direct connections and 200 pooler clients for `nano`.
- `DATABASE_POOL_SIZE` in `api/src/config/mod.rs` at commit `50895269`: 10 connections per
  instance.
- [Is there a free hosted Postgres database I can use for a side project?](https://supabase.com/kb/faqs/platform/free-postgres-for-side-projects),
  accessed 2026-12-15: 500 MB of storage per Free project.
- Schema of `supabase/supabase` 1.12.1, read with `tofu providers schema -json` on 2026-12-15:
  `nano` is the size of the Free plan, set only at creation.
- [ADR 0001](0001-mvp-database.md), "Sources": the prices of the Pro plan and of the sizes.
