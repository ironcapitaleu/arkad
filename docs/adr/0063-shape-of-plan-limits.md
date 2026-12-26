# ADR 0063: The Shape of the `PLAN_LIMITS` Value

| Field | Value |
| ----- | ----- |
| Status | Proposed. The project lead confirms |
| Date | 2026-11-29 |
| Deciders | The project lead |
| Ticket | [STA-576](https://linear.app/state-machine/issue/STA-576) |

## Context

STA-576 makes the `api` binary read the limits and the depth of each plan from the environment
variable `PLAN_LIMITS` at start. The value is JSON. The repository is public, so it holds the shape
of the value and never the numbers. In production, MVP Operations writes the value into Secret
Manager.

On 2026-11-29, the Definition of Done of STA-576 named what the value sets:

- For each plan: API access, the daily quota and the per-minute limit of the API key channel, and
  the depth per channel.
- For the login channel: one daily cap and one per-minute limit for every plan.

The Linear document "Access Control for `/v1`: Tokens, API Keys, and Quotas (Draft)", section
"Plan Limits", held on 2026-11-29: "The code holds only the shape of the table, never the values."

The `/v1` contract has two depths. Recent depth gives the most recent fiscal years only. Full depth
gives every fiscal year, with segments and the lineage of a fact.

[ADR 0045](0045-stored-names-of-access-enums.md), accepted, sets the stored names of the plans:
`free`, `screener_pro`, `api_developer`, and `api_business`.

The shape binds the parse in `api`, the secret that MVP Operations writes, and every local run of
the binary.

## Decision

1. **The value is one JSON object with two keys, `login` and `plans`.**

   ```json
   {
     "login": { "daily_limit": 40, "minute_limit": 4 },
     "plans": {
       "free": {
         "api_access": true,
         "api_key": {
           "daily_limit": 11,
           "minute_limit": 2,
           "depth": { "kind": "recent", "fiscal_years": 3 }
         },
         "login": { "depth": { "kind": "full" } }
       }
     }
   }
   ```

   The numbers are made up. A real value names all four plans.

2. **`plans` names each plan by its stored name of ADR 0045.** The parse rejects an unknown name,
   a name that appears twice, and a missing plan.
3. **The login limits sit once at the top.** A plan sets only the depth of its login channel.
4. **A depth names its kind.** It is `{ "kind": "full" }`, or
   `{ "kind": "recent", "fiscal_years": N }`. The number of years is part of the value, not of the
   code.
5. **The parse rejects every unknown key.** A typo, such as `minute_limt`, stops the start.

## Amendment 1: A GitHub Variable Holds the Value

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of [STA-326](https://linear.app/state-machine/issue/STA-326) (accessed 2026-12-26), within its task |

**Reason.** "Context" says that MVP Operations writes the value into Secret Manager, and
"Consequences" calls the value a secret.
[ADR 0186](0186-plan-limits-as-a-github-variable.md) decides where the value lives.

**Decision.** The variable `PLAN_LIMITS` of the GitHub environment holds the value, in the shape of
this ADR. No secret holds it. The shape stays as decided.

**Consequences.** A person sets the GitHub variable in this shape. The log of each deploy is public
and prints the value.

## Options Considered

Compared on 2026-11-29 against the Definition of Done of STA-576.

| Option | Login limits per plan possible | Missing or doubled entry | Number of recent years |
| ------ | ------------------------------ | ------------------------ | ---------------------- |
| **A (chosen): object per plan, login limits at the top** | No | A missing plan and a doubled name fail the parse | In the value |
| B: a list of rows, one per plan and channel | Yes | Needs its own check for a missing and a doubled row | In the value |
| C: like A, with the depth as a string such as `recent` | No | As A | In the code |

- A matches the Definition of Done: the login channel has one cap for every plan, so the shape has
  no place for a second one.
- B can hold a different login cap per plan, which the Definition of Done rules out.
- C puts the number of recent years in the code. The repository then holds a plan value.

## Consequences

- MVP Operations writes the secret in this shape. A value in another shape stops the start of the
  binary.
- A local run needs a value with made-up numbers. `README.md` says so.
- A new plan needs a new key in the value and a new variant of `AccountPlan`. The parse fails
  until the value names it.
- The decision does not cover where the value lives. The design document proposes Secret Manager.
- The decision does not cover a custom plan with limits per account. That plan needs a new shape,
  and reopens this decision.

## Open Questions

- If a later depth needs more than a number of years, such as a first fiscal year, `kind` gets a
  new value. The lead decides it then.

## Sources

- [STA-576](https://linear.app/state-machine/issue/STA-576), "Definition of Done", accessed
  2026-11-29.
- Linear document "Access Control for `/v1`: Tokens, API Keys, and Quotas (Draft)", section "Plan
  Limits", read on 2026-11-29.
- Linear document "The `/v1` API Contract (Draft)", section "Plans on `/v1`", read on 2026-11-29.
- [ADR 0045](0045-stored-names-of-access-enums.md).
