# Assay

The crate `assay` holds the plausibility checks of the data of arkad. A plausibility check finds the
values of a company file that contradict each other. A **hit** is a date of the file with such a
value. It is a suspect, not a proven fault. A check stops no release and changes no value
([ADR 0180](../docs/adr/0180-plausibility-checks-in-the-export-job.md)).

A company file follows the contract of
[`gold/DESIGN.md`](../gold/DESIGN.md). The crate reads its JSON value and does no I/O.

`PlausibilityReport` holds the hits of each check over many company files.
[`gold/design/daily_build.md`](../gold/design/daily_build.md), "Plausibility Report", says where the
export job writes it.

## Checks

Both checks read the counts of the place `company` in `share_counts`. The issued shares are
`CommonSharesIssued`. The treasury shares are the absolute value of `CommonTreasurySharesHeld`, or
of `TreasurySharesHeld` for a date without it, because some companies file them with a minus sign.
A date without one of the counts is not tested.

A split with a later filing date than a count multiplies the count by its ratio. So all counts have
the basis of the latest split.

| Check | Hits a date if |
| ----- | -------------- |
| `issued_shown_as_outstanding` | `shares_outstanding` is within 0.5% of the issued shares, and the treasury shares are at least 2% of the issued shares |
| `missing_buyback` | A fiscal year has no `ShareRepurchases`, and since the fiscal year end before it the treasury shares rise by at least 2%, and by at least 1% of the issued shares |

A value at a threshold is a hit. The thresholds are a first choice, not calibrated. ADR 0180 gives
the counts of companies.

`missing_buyback` tests a year only if the fiscal year end before it is at most 380 days earlier. So
it skips the year after an absent year. A buyback of 0 is a value, so it gives no hit.

## Known False Hits

- `issued_shown_as_outstanding`: the count of the file can be right although it equals the issued
  shares. The likely cause is a company that leaves its treasury shares out of its issued shares.
- `missing_buyback`: treasury shares also rise without a buyback for cash, for example if a company
  keeps shares for the tax of its employees.
- Both checks: the filing date alone decides which splits a count holds. If a filing after a split
  repeats a count from before it, `missing_buyback` can give a false hit, and
  `issued_shown_as_outstanding` can miss one.
- `missing_buyback`: `TreasurySharesHeld` can include preferred shares. If two years use different
  concepts, the change can look like a rise.

## Adding a Check

1. Write the rule in a module of its own, with a function `latest_hit`.
2. Add a variant to `PlausibilityCheck`. The compiler names each `match` that needs it.
3. Add the variant to `PlausibilityCheck::ALL`. The compiler does not check this step.
4. Trace a few hits to their filings, and describe the rule and its known false hits here.
