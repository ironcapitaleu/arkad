# ADR 0142: One Industry Template per Filing, From Its Filed Facts

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The project lead decided on 2026-12-21 that the standardization assigns one primary template per filing, with a rule ID and a reason. The agent of STA-873 chose the rules, the row of a filing, and that every filing resolves every concept |
| Ticket | [STA-873](https://linear.app/state-machine/issue/STA-873), accessed 2026-12-22 |

## Context

The standardization treats every company as industrial. Banks and insurers report no gross profit,
no operating income, and no current assets. So their margins and current assets stay empty.

The US GAAP 2026 release has an unclassified balance sheet per industry: `sfp-dbo` for deposits,
`sfp-ibo` for insurance, `sfp-sbo` for securities, and `sfp-ucreo` for real estate. Only `sfp-dbo`
and `sfp-ibo` have a calculation tree.

In this ADR, a **template** is one of `industrial`, `bank`, `insurer`, `broker_dealer`, and
`real_estate`. It chooses which required concepts, roll-up groups, and identity checks apply to a
filing. It never changes the meaning of a standard concept. A **classified** balance sheet splits
assets or liabilities into current and noncurrent parts.

On 2026-12-21, the project lead decided three points:

- All templates share one alias list per standard concept.
- The standardization assigns the template per filing, with a rule ID and a reason.
- A consolidated company has one primary template. A segment can carry its own. No template exists
  for conglomerates.

Two sources can tell the industry of a filing: its SIC code, and the facts that it files. On
2026-12-21, they disagreed for 418 of 6,009 active companies (7%).

The choice binds the `xbrl` crate, the standardize filing step and the series step of `sec`, the
silver dataset `filing_templates`, and the gold build.

## Assumptions

- A filing that reports `AssetsCurrent` fits the industrial template. A bank, an insurer, or a
  broker-dealer with a classified balance sheet makes this false.
- The limits of 25%, 40%, and 50% hold over time. A company whose statements do not fit its template
  makes this false.
- The SIC code of an insurance carrier (6300 to 6399) is correct.
- Few filings tag the concepts of another industry. If many do, the extra candidate rows cost more
  than a new resolution after a rule change.

## Decision

1. **The filed facts of a filing choose its template.** Seven rules run in a fixed order, and the
   first match wins: `classified`, `deposits`, `policy-liabilities`, `broker-assets`,
   `real-estate`, `insurance-carrier`, `default`. The SIC code decides alone only in
   `insurance-carrier`. It is a second condition of `broker-assets` and of one branch of
   `real-estate`.
2. **Every filing resolves every standard concept.** The template chooses only which concepts are
   required and which groups and checks run. The agent of STA-873 decided this. The lead's words of
   2026-12-21 were: "The aliases resolve from the shared list, plus the concepts that only the
   template adds."
3. **A missing input makes its condition false.** The next rule then runs. The rules never derive
   an input such as `Liabilities`.
4. **A filing without consolidated `Assets` at its period of report gets no template.** `default`
   means that the rules read a balance sheet and none matched. It never stands for a missing balance
   sheet.
5. **`filing_templates` stores the result with its rule, reason, inputs, and taxonomy release.** Its
   key is the filing and the dimensions. A segment member can have a row of its own.
6. **Gold reads the template of the latest annual filing that has one** for the layout of a company.
   If no annual filing has one, gold reads the latest quarterly filing that has one. The latest filing
   is the one with the latest period of report. If two filings cover that period, the one filed later
   counts.
   If no filing has one, the company has no template in gold.

## Amendment 1: A Notes Row Counts if No Instance Row Exists

Date: 2026-12-22. Decided by the agent of
[STA-877](https://linear.app/state-machine/issue/STA-877), accessed 2026-12-22. Reason: a unit key
of the instance documents can lack its unit of `filing_templates`, while the Notes unit of the same
filing has a row. The decision did not say whether gold then reads the Notes row.

1. **Gold takes the instance row of a filing. If none exists, it takes the Notes row.** Gold does not
   check whether the instance unit is missing, or present without a row for the filing.

| Option | Instance unit missing, Notes row exists | Reads |
| ------ | --------------------------------------- | ----- |
| **A (chosen): fall back to the Notes row** | The filing keeps its template | `filing_templates` |
| B: no fallback | The filing has no template, so an older 10-K or a 10-Q decides | `filing_templates` |
| C: fall back only if the instance unit is missing | As A | Also `unit_manifests` and `filings`, to find the instance unit of each filing |

- Both rows come from the same filing and the same rules, so a Notes row is a template of that filing.
  A label of a member falls back in the same way.
- B lets an older filing or a 10-Q decide the layout, although silver knows the template of the
  latest 10-K.
- C differs from A only if the instance facts give no template and the Notes facts give one. No
  count of such filings exists.

Consequences: a full replay replaces the Notes row with the instance row, and the template can then
change. The series step of STA-876 makes its own choice. A count that shows many filings of the case
that separates A from C reopens this amendment.

## Options Considered

### Source of the Template

Measured on 2026-12-21 on the 6,009 active companies of gold build `61923c10` with `Assets` in the
SEC frames API. The quarter ends are 2025-09-30 to 2026-09-30. The 418 disagreements compare B with
the rules of A. The 7 carriers are insurers under both, so they are not among the 418.

| Option | Fits the statements, of the 418 disagreements | Broker-dealers | Carriers missed |
| ------ | --------------------------------------------- | -------------- | --------------- |
| **A (chosen): filed facts, with the SIC code for carriers** | 204 | 8 | 0 |
| B: SIC code only | 95 at most | 223 | 0 |
| C: the rules of A without `insurance-carrier` | 204 | 8 | 7 |
| D: one template per company | Not measured | Not measured | Not measured |

- A follows how the company presents its statements. Goldman Sachs, Morgan Stanley, Charles Schwab,
  and American Express are banks by their facts. UnitedHealth and Marsh & McLennan are industrial.
- B follows the business at registration. Of its 223 broker-dealers, 8 present a broker-dealer
  balance sheet.
- C gives 7 carriers the industrial template. Their policy liabilities lie below the limit or only
  in a segment. Examples are Berkshire Hathaway, MBIA, and Principal.
- Rules that never read the SIC code are worse than C. On the data of 2026-12-22, `broker-assets`
  without its SIC condition matches 13 more companies, 11 of them commodity funds. `real-estate`
  without its SIC branch loses 10 companies to `default`.
- D breaks the decision of the lead. A merger changes the business, and old filings then get the
  wrong template.
- Neither source fits 119 of the 418, which are commodity pools.

### Concepts a Filing Resolves

| Option | A wrong template costs | A change of a template rule needs |
| ------ | ---------------------- | --------------------------------- |
| **A (chosen): every concept** | A layout and a check | New templates and a new series run |
| B: the shared concepts and those of the template | Values: a bank with the wrong template loses `Deposits` | Also new candidates of every filing whose template changes |

A costs a few candidate rows on industrial filings that tag a concept such as `Deposits`.

### Missing `Liabilities`

Measured on 2026-12-22 on the SEC frames API. The alternative computes a missing `Liabilities` as
`LiabilitiesAndStockholdersEquity` less equity.

| Quarter ends | Companies with `Assets` | Templates that the alternative changes |
| ------------ | ----------------------- | -------------------------------------- |
| Latest of 2025-09-30 to 2026-09-30 | 6,030 active companies | 0 |
| 2018-12-31 | 6,053 | 1 |
| 2012-12-31 | 7,602 | 1 |

The alternative adds a derived input to a rule that otherwise reads only filed facts. It changes at
most one template per date, so the rules leave it out.

### Elements for Real Estate

Ventas reports `RealEstateInvestmentPropertyNet` in its 10-K, but only the gross
`InvestmentBuildingAndBuildingImprovements` in its 10-Q. Without the gross element, the template of
Ventas changes between the two forms. As the last fallback, the element moves 3 companies from
`default` to `real-estate`: Ventas, Presidio Property Trust, and Lodging Fund REIT III (measured on
2026-12-22).

## Consequences

- On 2026-12-22, a script ran the rules on the 6,030 active companies of gold build `550191b2` with
  `Assets` in the frames. The result: 5,323 industrial, 377 bank, 212 real estate, 110 insurer, and
  8 broker-dealer.
- By rule: `classified` 4,687, `default` 636, `deposits` 377, `real-estate` 212,
  `policy-liabilities` 104, `broker-assets` 8, `insurance-carrier` 6. The seventh carrier of
  2026-12-21, White Mountains, matches `policy-liabilities` on this data. Its premiums are 80.8% of
  its revenues at 2026-09-30.
- The script read the value of the quarter for `PremiumsEarnedNet` and `Revenues`, or of the year at a
  December quarter end. The rule reads the longest duration, which is the year to date in a 10-Q. So
  the count of `policy-liabilities` in the code can differ.
- The template can change between two filings of a company. On 2026-12-22, it did for 31 of the
  5,809 companies with at least two of the five quarter ends. 18 of them change between industrial
  and real estate.
- Goldman Sachs (deposits 27.6% of liabilities) and Morgan Stanley (30.4%) lie near the limit of
  25%. Nelnet (24.4%) lies just below it.
- `broker-assets` misses Interactive Brokers, whose broker assets are 13.2% of its assets. Robinhood
  reports `AssetsCurrent`, so `classified` matches first.
- Not covered: commodity pools, and lenders without deposits, such as mortgage REITs and captive
  finance companies. They get `default` or `classified`.
- Not covered: the template of a segment member, and values that exist only per segment. Berkshire's
  insurance member has policy liabilities of 17% of its assets, so the limits need a review there.
- Not covered: filings under IFRS. No plug-in has rules for them, so they get no template.

## Open Questions

- STA-878 decides which rules and limits apply to a segment member.
- STA-845 decides the concepts and checks of the bank and insurer templates. STA-880 decides those
  of the broker-dealer and real estate templates.
- STA-504 decides which signal starts a replay after a rule change.
- The lead can prefer option B of "Concepts a Filing Resolves". Then a template change also needs new
  candidates.
- A release with a calculation tree for `sfp-sbo` or `sfp-ucreo` reopens the checks of those
  templates.

## Sources

- `xbrl/taxonomy/us-gaap/2026/stm/` at commit `70803d2`: the statement groups and their calculation
  trees.
- SEC frames API, `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD/<period>.json`, for
  `CY2025Q3I` to `CY2026Q3I` and the matching durations, accessed 2026-12-21 and 2026-12-22, and
  for `CY2012Q4I` and `CY2018Q4I`, accessed 2026-12-22.
- Gold releases of builds `61923c10` (2026-12-21) and `550191b2` (2026-12-22): the active companies
  and their SIC codes.
- Linear document "STA-865 Findings: Industry Templates for Standardization"
  ([link](https://linear.app/state-machine/document/sta-865-findings-industry-templates-for-standardization-c809f740a1b5),
  accessed 2026-12-22): the measurements of 2026-12-21 and the decisions of the lead.
