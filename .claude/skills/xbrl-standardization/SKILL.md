---
name: xbrl-standardization
description: >
  Use when work on the xbrl crate turns filed facts into standardized facts: mapping US GAAP
  concepts to standard concepts, alias lists, resolution tiers and confidence levels, identity
  checks, the calculation tree, period identities such as Q4 from FY, dedup, the gap check, or
  adding a standard concept. Also use when the user asks "which concept is X", "add an alias", or
  "why is this value Derived". Not for parsers, I/O, or error types.
version: 0.3.18
---

# XBRL Standardization

## Purpose

This skill holds the rules by which the `xbrl` crate turns as-is facts into `StandardizedFact`
values. It covers resolution, the confidence levels, and the taxonomy data the rules read. The
accounting background, such as the accounting identities and the fiscal periods, is in the
`accounting` skill.

## Identity Checks

The standard concepts rest on the elements of FASB Concepts Statement 8, Chapter 4.
Validation checks the identities in `xbrl/DESIGN.md`, "Layer 3", the checks in
"Roll-Up Tree", "Checks the Tree Gives", and the sum check in "Debt Maturities", "Sum Check".
`core::roll_up_check::check_roll_ups` and `core::sum_check::check_all_sums` run them on one series.
A group whose members have two exact starts gets no check and no derived value. `check_roll_ups`
reports it as `MixedStarts`. A group whose `NetChangeInCash` and `ExchangeRateEffect` differ in
scope also gets no check and no derived value. `check_roll_ups` reports it as `MixedScopes`. The
weakest confidence of the inputs of a failed check tells what the failure means:

- All inputs `Exact`: the filing is inconsistent.
- At least one input `Synonym`, and none weaker: check the alias list first, then the filing.
- At least one input `Derived` or `Computed`: check the derivation first, then the filing.

The finding of a failed check carries the weakest confidence of its inputs.

## Combined Reports

A fact with the axis `LegalEntity` belongs to one registrant of a combined report. Never map it to the filer by the name
of its member. `adapter::edgar::registrant::FilerFacts` does it only if the filing proves the member
(`xbrl/DESIGN.md`, "Coregistrants").

## Resolution Procedure

When mapping a US GAAP concept to a standard concept (`CanonicalElementKind`):

1. If the concept is the first concept of the alias list of a plug-in (`REQUIRED_CONCEPTS` or
   `OPTIONAL_CONCEPTS`), use it (Tier 1: Exact)
2. If it is a later concept of that alias list, a part that the filing reports with no other part
   (the part rule), or an ESEF anchor (planned `ifrs` plug-in), use it (Tier 2: Synonym)
   - A filed revenue of zero gives way to the only revenue that the calculation linkbase of the filer adds to its gross profit
     or income (`core::zero_revenue`)
   - If another part blocks the revenue part, `core::proven_part` reads the calculation linkbase of the filer. The
     part counts if it is the only addition on the way to the operating income, apart from gains and other operating income after the costs
     (`xbrl/DESIGN.md`, "Revenue of Banks, Utilities, and Producers"). `RegulatedOperatingRevenue` counts only with this
     proof. The proven revenue part also replaces a filed total that no income of the linkbase uses. It also replaces a
     revenue of the part rule that is one line of it, if one filed sum shows this. A blocked
     pretax income part counts if the filer subtracts the income tax from it. This part also replaces a filed total that
     has another value, if no filed sum subtracts the income tax from a total. A line that the filer names itself can
     count too, if its name holds `BeforeIncomeTaxes` ("Lines of the Bank"). So can a standard element with another
     meaning, if its label says that it is the income before the income tax. The net income available to common
     shareholders counts as the net income of the parent if the filer subtracts only amounts of other owners. These are
     their shares and the adjustment of a redeemable noncontrolling interest. `NetIncomeLossAttributableToParentDiluted` and a
     line that the filer names itself can count too. The amount also replaces a filed `NetIncomeLoss` that holds the net income
     of all owners.
     A filed pretax income gets the other sign if two tests pass. The operating income and the net income both contradict it. The
     reversed amount less the tax gives the net income (`core::wrong_sign`). A filed effect of exchange rates gets the other
     sign if the cash flows and the two balances of the cash prove it.
     The effect of exchange rates in the cash flow statement counts if a filed sum shows that it is the only effect in
     the change in cash.
     `core::parent_equity` takes a line that the filer named itself as the equity of the parent. One sum must add the
     retained earnings to the line. A second sum must add the line only to liabilities and shares of other owners
   - If no alias and no part resolves in the period and set of dimensions, add the lines of the
     line total of the plug-in, `us-gaap/total/<standard concept>@1` (`LINE_TOTAL_CONCEPTS`). By
     default, each line needs a value in the same period, unit, and dimensions. A blocking line of the
     total stops the sum. A line total can also subtract a line, need only one line, replace parts, or
     run before the alias list (`xbrl/DESIGN.md`, "Three Layers"). The sum gets `Computed`, and it runs with tiers 1 and 2, so it also runs on a segment and wins over Tier 3
   - If the line total gives no value, add the parts of the parts total,
     `us-gaap/parts-total/<standard concept>@1` (`PARTS_TOTAL_CONCEPTS`). It is weaker than a line total, for a
     filer that reports only parts of a line. Prove a new part with a filing that reports the same amount
     under the line and under the part
   - If a cash flow total has no value, `core::flow_part` reads the flows of the continuing and the discontinued
     operations. It gives a total only if the linkbase or the change in cash of the filing proves how the two relate
     (`xbrl/DESIGN.md`, "Flow parts"). Never add the two flows without that proof. It also corrects a filed
     total that holds only the continuing operations, if the change in cash proves it. If the filer reports the discontinued
     flow with another element, the label of the line names it. Such a line needs the same proof
   - If a bank reports no total of its cash, `core::closing_balance` takes the closing cash of the cash flow statement. The
     cash lines of the bank must add up to it exactly. Never take the closing cash without that proof, because it can hold
     restricted cash
   - If the cash of a bank leaves its deposits in banks out, `core::closing_balance` makes them a line of the assets. The
     other cash lines must add up to the cash exactly, and no sum with the deposits may do so
   - If the cash has no value, `core::entity_split` reads the cash per group of entities. It takes the member without the
     consolidated funds, the sum of the groups, or the parent company alone. Each one needs its own proof (`xbrl/DESIGN.md`,
     "The cash of groups of entities"). Never take a member without that proof. It also takes a cash line with an element of
     the filer, if the cash of the consolidated funds completes it to the closing cash
   - If all cash of the filer is restricted, `core::unreported_cash` gives the reason "not reported" and no value. The restricted
     cash on the balance sheet must equal the closing cash. Never take restricted cash as the cash
   - If a label of the filer names one amount as the basic and the diluted earnings per share, `core::shared_amount` can
     give this amount to both. The filing must report the other amount nowhere. It must also report no part that belongs
     only to the other amount
     ([ADR 0215](../../../docs/adr/0215-one-amount-for-basic-and-diluted-earnings-per-share.md)). Never use the label alone
   - If the filing reports the earnings per share only for the continuing and the discontinued operations,
     `core::per_share_sum` can add the two. The income of the filing must prove the sum and the discontinued part
     ([ADR 0222](../../../docs/adr/0222-earnings-per-share-from-two-proven-parts.md)). Never add them without that proof
   - If the earnings per share have no value, `core::per_share_class` takes one from the classes of shares. If all
     classes have the same value, it takes this value. If not, it takes the common stock or class A, and no value if no class
     is clearly the main one. Never take a depositary share as the only class, because it can stand for several shares
   - If one hundredth of the earnings per share, times the average number of shares, gives the income, the filer reports cents.
     `core::cents_per_share` then divides the amount by 100. The amount itself must give no income. Never use a label for this
   - After these rules, `core::filed_sum` reads the calculation linkbase of the filer. It adds the
     lines that the words of `FiledSumRules` count. Only in a gap, the labels of the filer
     sort a line with an unclear name. The sum replaces a value that differs from it, and confirms a value
     that is equal. If no rule gives a value and the complete statement has no such line, the value is 0 (`xbrl/DESIGN.md`,
     "Filed sum of the capital expenditures"). If the name of a line is general, such as payments for productive assets,
     the label of the filer decides if it is another purchase, such as a takeover. A Notes filing and a daily filing give
     these sums to the parser. Add an element to a list if a filing before `2013q3`, or a filing without a
     calculation file, needs it. Do not add it if only filings with a filed sum need it
3. If no alias resolves, apply an identity the core knows: an accounting identity or a period identity,
   such as Q4 = FY − 9-month year to date (Tier 3: Derived)
4. If still unresolved, sum the children of the concept along the calculation tree of a plug-in.
   The sum takes the arcs of one role (Tier 4: Computed)

Assign the `Confidence` level of the tier used. A derived or computed value takes the weakest level
of its own tier and its inputs.

## Adding New Concepts — Checklist

1. Identify the US GAAP concept name(s) from SEC filings or FASB taxonomy
2. Determine which standard concept it maps to (see the elements in the `accounting` skill)
3. Research historical name variants (taxonomy versions change concept names over time)
4. Add to `REQUIRED_CONCEPTS` or `OPTIONAL_CONCEPTS` in `xbrl/src/us_gaap/mappings.rs`
5. Order aliases by priority (most common/current first)
6. Write tests verifying the mapping resolves correctly
7. Verify no accounting identity is violated by the new mapping

## Derivation Rules (Tier 3)

A Tier 3 value comes from an identity the core knows, not from the calculation tree:

1. An accounting identity, for example `Assets = Liabilities + Equity`
2. A period identity, for example `core/period/q4-from-fy@2`: Q4 = FY − 9-month year to date.
   It applies only to duration concepts in one currency, with no per-share unit. If a later
   annual report changed the year and the nine months did not change, it takes the original year.
   A filed total and a narrow part or line total give a quarter together only if a filed sum confirms both
3. A closed group of the roll-up tree, `core/roll-up/<group>@1` in `core/closed_group.rs`. It runs
   after the period identity, on each unit of a period on its own. A closed group with exactly one unknown member gives that member. A
   child that is zero if absent counts as zero, with three exceptions:
   - `ExchangeRateEffect`
   - a child with a filed value only in another unit
   - a noncontrolling interest near a value of the kind `replaced-total`, unless the period has a net income of the
     parent with another kind of rule

   `gross-profit` never
   derives `GrossProfit`. Some closed groups belong only to a template, such as `bank-revenue`. If one of
   them fails its check, each closed group that shares a member with it derives nothing. The rule
   repeats until no group gives a value. The groups of the template run first, then those of
   `statement::groups()`, and the first group that gives a value wins. The groups of a period come
   from the template of its filing
4. Store with `confidence: Derived`, or the weakest level of an input

## Computation Rules (Tier 4)

When a company does not report a parent concept, sum its children along the calculation tree:

1. Look up the children of the parent in the calculation arcs of one role
2. Check that the filing reports ALL children
3. Compute: `parent = Σ(child_i × weight_i)`, where the weight is +1 or −1
4. Store with `confidence: Computed`

The line total of a plug-in also gets `Computed`, but it runs with tiers 1 and 2 (see "Resolution
Procedure"). It adds a fixed list of lines from the plug-in, not the children of the tree.

The segment sum, `core/segment-sum/<kind>@1`, also gets `Computed`. It runs after every other rule that
gives a value, and only if the members of one axis cover the company (`xbrl/DESIGN.md`, "Segment Sum").

The line sum, `core/line-sum/<kind>@1`, also gets `Computed`. It runs on one filing, after tiers 1 and 2. It
fills a line of revenue that only members report (`xbrl/DESIGN.md`, "Line Sum").

An approved extension concept of one company, `us-gaap/extension/<name>@1`, counts only in the line sum.
Never add an entry to `EXTENSION_CONCEPTS` without the approval of the project owner. First look for a US GAAP
concept or a general rule. If none exists, report the case to the owner (`docs/adr/0174-an-approved-extension-concept-of-one-company.md`).

The sum along the tree is not built. It must fill only a concept that Tier 3 leaves without a value. For example, `core/roll-up/liabilities@1`
derives `Liabilities` from `CurrentLiabilities` and `NonCurrentLiabilities`, so the sum
along the tree must not compute it.

## Dedup and Gap Check

- `core/dedup/more-precise@1` picks one copy of a fact inside one filing. A rank with another
  exact start than rank 0, such as a 4-month stub next to a quarter, is another fact and gets no
  candidate. If the copies disagree, or a rank with another start lies nearer to a full quarter
  than rank 0, it reports a `Conflict`. If the value key has 0 quarters, a rank with another start never conflicts by length. The conflict blocks the candidate of that filing only if tiers 1 and 2
  would pick the conflicting concept. If the blocked candidate is the newest, the standard concept
  has no value for that period.
- `core::restored_year::with_restored_years` runs first. It corrects the dates of a year that a filing dates as its
  fourth quarter. Another amount of money of the same filing must prove the error.
- `core::year_as_quarter::without_years_as_quarters` runs next. It drops a fourth quarter that equals the year if
  the nine months prove it wrong. `core/period/q4-from-fy@2` can then derive the quarter. `xbrl/DESIGN.md`, "Year With the
  Dates of a Quarter", holds the tests.
- `core::contradicted_total::without_contradicted_totals` runs before `core/dedup/newest-filing@1`. It drops a
  total of costs that its parts and the income contradict.
- `core::mislabeled_total::without_mislabeled_totals` runs next. It drops an other comprehensive income that is the
  comprehensive income or the net income. It also drops a value near the net income if the period, or the year of the nine
  months, holds such a total.
  `xbrl/DESIGN.md`, "Mislabeled Total", holds the tests.
- `core/dedup/newest-filing@1` picks one value per standard concept and period across filings.
  The series key of a short duration, 45 days or less, also holds its exact start. The newest filing wins, amendments included. A restatement replaces the older value and sets
  `restated`. A value with a scope never replaces a filed total. A line total or a narrow part
  replaces it only if it is as high or higher. A line total of `Revenue` or
  `ProvisionForCreditLosses` always replaces it. A value with the scope `IncludesUnpaidClaims` gives no
  fact if `UnpaidClaims` has a value other than zero at the same date (`xbrl/DESIGN.md`, "Weaker Value of a Newer Filing").
- When you add a part, decide if it is narrow. If filers also report it next to the total, put it in
  `with_narrow_parts`. If filers use it as the new name of the total, leave it out.
  If a measurement shows that the part alone is usually the whole, leave it out too, as for the
  domestic pretax income.
- `core::cadence_filter::keep_by_cadence` runs after tiers 1 and 2. A concept with the cadence
  `FiscalYearEnd`, such as a debt maturity bucket, keeps a candidate only at the period of report
  of a filing with the fiscal period `FY`. It keeps each candidate of the other cadences.
- `core::chronology::check_chronology` checks each series over time. It reports `Gap`, `Overlap`,
  `MissingReport`, and `Restatement` findings and never fails. A `MissingReport` names an expected
  end of the calendar of the entity that no periodic report covers. A short duration fills only an expected period of 0
  quarters. A timeline with the cadence `FiscalYearEnd` expects
  only the fiscal year ends. A timeline with the cadence `WhenFiled`, such as a count of shares
  bought back, expects no period.
- The rules are in `xbrl/DESIGN.md`, "4) Dedup and Chronology". The fiscal periods and forms they
  read are in the `accounting` skill.

## Critical Invariants

- Never map two different financial concepts to the same standard concept for the same period
- Maintain traceability: every StandardizedFact must record its `rule` and its `inputs`

## Authoritative Sources

- **Accounting background:** the `accounting` skill
- **Calculation linkbase:** See `references/calculation-linkbase.md`
- **Current canonical elements:** See `references/canonical-elements.md`
- **Resolution tiers:** See `references/resolution-tiers.md`
- **FASB taxonomy (live):** `https://xbrl.fasb.org/us-gaap/{year}/`
  - Element definitions: `elts/us-gaap-{year}.xsd`
  - Calculation relationships: `stm/us-gaap-stm-*-cal-{year}.xml`
  - Labels: `elts/us-gaap-lab-{year}.xml`

## Raw Taxonomy Data

The authoritative FASB files live in the `xbrl` crate, in `xbrl/taxonomy/us-gaap/2026/` (relative
to the repository root). They are byte for byte the files of the FASB release zip.

- `stm/`: every statement group of the release, with its entry schema and its linkbases
  - `-cal-` files: arithmetic (summation) relationships with weights
  - `-pre-` files: display hierarchy and grouping
  - `-def-` files: dimensional relationships (segment vs. total)
- `elts/`: element-level data
  - `us-gaap-2026.xsd`: the element schema, with data type, balance, and period type
  - `us-gaap-lab-2026.xml`: human-readable labels for all concepts
  - `us-gaap-depcon-def-2026.xml` and `us-gaap-depcon-pre-2026.xml`: the deprecated concepts of
    the release, and the concept that replaces each one
- `MANIFEST`: the SHA-256 of each vendored file, sorted by path

The `srt` and `dei` releases that US GAAP 2026 imports live beside it, each with a `MANIFEST`:

- `xbrl/taxonomy/srt/2026/elts/`: `srt-2026.xsd` and `srt-lab-2026.xml`, from the FASB zip
  `https://xbrl.fasb.org/srt/2026/srt-2026.zip`
- `xbrl/taxonomy/dei/2026/`: `dei-2026.xsd` and `dei-2026_lab.xsd`, from
  `https://xbrl.sec.gov/dei/2026/`. The label linkbase sits in the `xs:appinfo` of a schema file

See `references/linkbase-anatomy.md` for how to read these XML files, and `xbrl/DESIGN.md`,
"Release in Use Today", for what the release holds.

## Staleness Check

Before using calculation linkbase relationships, check the `taxonomy-year` header in `references/calculation-linkbase.md`. If it is older than the current calendar year, prompt the user:

> "The FASB taxonomy reference is from {year}. A newer version may be available at xbrl.fasb.org/us-gaap/. Should I verify and update the references?"

For `references/canonical-elements.md`: if you notice standard concepts in `xbrl/src/core/elements/` that are not in the reference file, flag the mismatch to the user.

## Update Logic

### When to update taxonomy XML files (`xbrl/taxonomy/us-gaap/`)

FASB releases a new US GAAP taxonomy annually (typically Q1). Update when:

1. The current calendar year is newer than the `2026` in the directory path
2. The user explicitly asks to update to a newer taxonomy version
3. A concept is encountered that doesn't exist in the current taxonomy files

### How to update

1. Send a `HEAD` request for `https://xbrl.fasb.org/us-gaap/{new_year}/us-gaap-{new_year}.zip`.
   If it returns 200, the release exists. Never parse the HTML listing of the site.
2. Download the zip and unpack it in a new, empty directory.
3. Copy `elts/us-gaap-{year}.xsd`, `elts/us-gaap-lab-{year}.xml`, the two
   `elts/us-gaap-depcon-*-{year}.xml` files, and all of `stm/` into
   `xbrl/taxonomy/us-gaap/{new_year}/`. Never change a vendored file.
4. Write the `MANIFEST` in that folder. Run `find . -type f ! -name MANIFEST | sed 's|^\./||' |
   LC_ALL=C sort | xargs sha256sum > MANIFEST` inside the folder.
5. Find the `srt` and `dei` releases that the new release imports: search its files for
   `xbrl.fasb.org/srt/` and `xbrl.sec.gov/dei/`. Vendor their schema and label linkbase into
   `xbrl/taxonomy/srt/{year}/` and `xbrl/taxonomy/dei/{year}/`, with a `MANIFEST` each. In
   `xbrl/src/us_gaap/generator/mod.rs`, update `ELEMENT_SCHEMAS` and `CHECKSUM_FOLDERS`. In
   `xbrl/tests/it/us_gaap_manifest.rs`, update `RELEASE_IN_USE_FOLDERS`.
6. Update `references/calculation-linkbase.md` header: set `taxonomy-year` to the new year
7. Verify no existing concept mappings broke (concept names may have changed between versions)
8. Prompt user to remove old taxonomy directory if no longer needed

### What does NOT need updating

- `references/linkbase-anatomy.md` — XBRL spec is stable; file format does not change between taxonomy years
- `references/resolution-tiers.md` — only update if the crate's resolution architecture changes
