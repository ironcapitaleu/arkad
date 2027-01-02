# XBRL Crate Design Document

## General Thoughts

The `xbrl` crate is the common core of reported financial data. The SEC is the first source. ESEF
and DART follow later. The crate validates and organizes company data. It makes no assumption about
the gold layer. Each load step shapes the data for its own target.

The crate has a core and taxonomy plug-ins:

- **The core** holds the fact model, dedup, chronology checks, provenance, and confidence levels.
  It knows nothing about US GAAP. It defines the `Taxonomy` trait and resolves facts through that
  trait only.
- **A plug-in** implements `Taxonomy` for one taxonomy, for example US GAAP. `us_gaap` is the first plug-in.
  `ifrs` follows for ESEF and DART. A large plug-in can move into its own crate, for example
  `xbrl-ifrs`.

The crate hands out two layers of facts:

- **As-is.** Every reported value, with the filing it came from. No mapping and no dedup, so a
  point-in-time read stays possible.
- **Standardized.** One value per standard concept, from our own concept set. Each value carries a
  confidence level, the ID of the rule that produced it, and the taxonomy release of that rule.

The taxonomy knowledge is code in the repository. A transform needs no call to the FASB or the SEC.

**Validation** checks three things in financial statements:
- Consistency
- Completeness
- Precision

## Crate Structure

```text
xbrl/
  taxonomy/us-gaap/2026/   <- vendored FASB files and a MANIFEST with the SHA-256 of each file
  taxonomy/us-gaap-removed/ <- MANIFEST: URL and SHA-256 of the FASB files of the removed elements
  src/
    core/
      concept.rs           <- ConceptName, NamespaceFamily, Namespace (parser input)
      fact.rs              <- AsIsFact, FactKey, FactValue, Decimals, Dimensions
      filing.rs            <- Filing, FilingId, EntityId
      finding.rs           <- Finding: what a step reports without failing the run
      form.rs              <- Form (open text)
      fiscal_period.rs     <- FiscalPeriod (open text)
      invalid_value.rs     <- InvalidValue, the error of each core value type
      unit.rs              <- Unit (open: numerator and denominator measures)
      period.rs            <- Instant | Duration
      elements/            <- CanonicalElementKind, our standard concept set, and the roll-up tree
      standardized.rs      <- StandardizedFact
      candidate.rs         <- Candidate: the value of one filing, before newest-filing
      confidence.rs        <- Exact | Synonym | Derived | Computed
      rule.rs              <- RuleId
      release.rs           <- TaxonomyRelease (ID and checksum)
      template.rs          <- Template, TemplateCheck, TemplateAssignment, assign_template
      taxonomy/
        mod.rs             <- trait Taxonomy
        family.rs          <- FamilyDeclaration, UriPattern
        reference.rs       <- ConceptAliases, ExtensionAlias, PartAliases, LineTotal, CalculationTree, ElementReference
        registry.rs        <- Registry, Plugin, RegistryError
        removed.rs         <- trait RemovedElements, RemovedElement
        segment.rs         <- trait SegmentAxes, SegmentAxis, MemberRole
        share_class.rs     <- trait ShareClassAxes, ShareClassAxis, ComponentMember
        template.rs        <- trait TemplateRules, TemplateRule, Measure
      fact_set.rs          <- working set of resolution for one entity and one period
      graph.rs             <- resolution and validation engine
      alias.rs             <- tiers 1 and 2 on one filing
      cadence_filter.rs    <- keep a candidate only at the dates its concept has values
      dedup.rs             <- dedup rules of the standardized layer
      restored_year.rs     <- corrects the dates of a year that a filing dates as its fourth quarter
      year_as_quarter.rs   <- drops the amount of a year with the dates of the fourth quarter
      mislabeled_total.rs  <- drops a total that a filer reports as the other comprehensive income
      period_identity.rs   <- core/period/q4-from-fy@2
      segment_sum.rs       <- the value of the company from the members that cover it
      period_template.rs   <- PeriodTemplates: the template of each period of an entity
      chronology.rs        <- order over time, gap check
      suspicious_period.rs <- periods that no filer means, and the filing that confirms the value
    us_gaap/
      mod.rs               <- UsGaap: impl Taxonomy and the traits next to it, family declarations
      mappings.rs          <- aliases: standard concept -> US GAAP concepts (tiers 1 and 2)
      template.rs          <- the seven template rules and their measures
      table.rs             <- ElementRow, CalculationRow, RemovedElementRow: the rows of the generated tables
      taxonomy.rs          <- generated tables: calculation tree, element reference data
      removed.rs           <- generated table: the elements that earlier releases removed
      generator/           <- feature `generator`: vendored files -> taxonomy.rs, FASB files -> removed.rs
    adapter/               <- one adapter per data source
      edgar/               <- the documents of EDGAR, the filing system of the SEC
        notes/             <- rows of one Notes filing -> AsIsFact, Filing, findings
          row.rs           <- SubRow, NumRow, TxtRow, DimRow, TagRow
        instance.rs        <- one instance document -> AsIsFact, Filing
        company_facts.rs   <- Company Facts JSON -> AsIsFact, Filing
        frame.rs, quarter.rs <- the `frame` field of the Company Facts JSON
```

```mermaid
flowchart LR
  subgraph Sources
    N[Notes TSV]
    I[Instance XML]
    J[Company Facts JSON]
  end
  subgraph xbrl
    subgraph core
      A[AsIsFact, Filing]
      T[trait Taxonomy]
      R[Registry]
      D1[Dedup: more-precise per filing]
      RES[Resolve: tiers 1 and 2 per filing]
      D2[Dedup: newest-filing across filings]
      DER[Derive: tiers 3 and 4]
      V[Validate: identities]
      C[Chronology]
      S[StandardizedFact]
    end
    subgraph plugins[Plug-ins]
      U[us_gaap]
      F[ifrs, later]
    end
    SA[adapter::edgar]
  end
  N --> SPL[Split by filing, in the transform] --> SA
  I --> PICK[Pick main instance, in the transform] --> SA
  J --> SA --> A
  U -. implements .-> T
  F -. implements .-> T
  T --> R --> RES
  A --> D1 --> RES --> D2 --> DER --> S
  D1 -. Conflict .-> C
  T --> DER
  S --> V
  S --> C
```

Rules of the layout:

- `core` imports no plug-in and no adapter.
- A plug-in imports only `core`.
- `adapter::edgar` is an adapter. It imports `core` and maps the documents of EDGAR into as-is
  facts: the rows of one Notes filing, one instance document, and the Company Facts JSON. A later
  data source gets its own adapter next to it, for example `adapter::esef`.
- The Notes parser and the instance parser live in `adapter::edgar`. Their rules fill the fact
  model, and one test runs both parsers on the same filing.
- The transform keeps the I/O and the states. It opens the Notes ZIP. It reads `sub.tsv` and
  `dim.tsv` whole, streams `num.tsv` and `txt.tsv`, and splits them by `adsh`. It picks the main
  instance of a filing and skips the filing-fee exhibit. It reads the raw store, adds the ingestion
  provenance, and writes silver.
- `xbrl` defines the row types of the Notes tables. The transform fills them from the TSV text. The
  TSV quotes a field that holds a quote or a tab, as in CSV, and the transform removes the quoting
  ([`ingestion_paths.md`](../sec/design/pipeline/ingestion_paths.md), "Quoting"). It
  hands `adapter::edgar::notes` the rows of one filing: its `sub` row, its `num` and `txt` rows,
  the `dim` rows that its `num` and `txt` rows name through `dimh`, the `tag` rows that its
  `num` rows name through `tag` and `version`, the `cal` rows of the groups with a cash flow total, the operating income, the pretax income, the income tax, the net income available to common shareholders, cash with restricted cash, the total of the liabilities and the equity, or a cash line of the assets, and the
  `pre` rows of the cash flow statement, the income statement, the statement of comprehensive income, and the balance sheet that name a line of these groups. The parser turns the `pre` rows into `NotesFacts::line_labels`. The
  parser turns the `cal` rows into `NotesFacts::filed_sums`, or into none if one row breaks a rule ([ADR 0176](../docs/adr/0176-investing-sums-from-the-linkbase-of-the-filer.md)). Of the `tag` rows, the parser reads only `datatype`, to restore
  `/shares` (owner, 2026-11-08). In `2026_10`, 1,449 of 1,685 per-share tags are extension tags,
  so a taxonomy plug-in cannot give the data type.
- A parser returns `Finding` values next to its facts. `Finding::UnmappedRow` names a row that the
  parser dropped, and `Finding::UndeclaredFamily` names a family that no plug-in declares. Only a
  `sub` row that breaks a rule fails the filing. `Finding::InvalidLabelFile` names a label file
  that is not UTF-8 or not XML. The caller of the label parser gives it.
- `calculations::parse` reads the arcs of the calculation file `cal.xml` of a filing. It fails if one link,
  locator, or arc breaks a rule, because a sum that misses a line can look complete. The caller then
  gives `Finding::InvalidCalculationFile`, and the filing keeps its facts.

**Crate boundary**: `xbrl::adapter::edgar` takes the XML text of one instance (`&str`), the XML text of one label file `lab.xml` or of one schema with the labels (`&str`), the XML text of one calculation file `cal.xml` (`&str`), the rows of one Notes filing, or a raw JSON body (`&serde_json::Value`), NOT an `SecResponse`. The `sec` crate owns HTTP, rate limiting, and response handling. `xbrl` has zero network dependencies. Its XML parser is pure Rust and needs no system library.

### Types That Change

These places in the old code assumed the SEC or US GAAP. The design replaces each one. All
replacements are in the code:

| Today | Assumption | Replacement |
| ----- | ---------- | ----------- |
| `core::Namespace` | Closed enum of 6 SEC namespaces | Open `NamespaceFamily` on each concept. `Namespace { prefix, uri }` stays a parser input. Each plug-in declares its families, each with a `FamilyDeclaration` |
| `core::Unit` | Closed enum of 4 US units | Open `Unit` of numerator and denominator measures, for example `iso4217:EUR` |
| `core::RawObservation` | Value is `i64`, no dimensions, no `decimals` | `AsIsFact` |
| `core::Provenance` | SEC accession number and forms | `Filing` with an open `FilingId` |
| `core::Form` | Closed enum of 4 SEC forms | Open text on `Filing`, with `is_amendment` |
| `core::AccessionNumber` | SEC filing ID | Text inside `FilingId`, for example `sec:<accession>` |
| `core::FiscalPeriod` | `FY` and `Q1` to `Q3` only | Open text on `Filing`, as filed. ESEF filers report half years |
| `core::Frame`, `core::Quarter` | Field of the SEC JSON APIs | Move to `adapter::edgar`. No rule uses them |
| `core::EntityName` | One current name | A company attribute on `Filing`, as filed |
| Company Facts constants in `us_gaap::mappings` | Keys of one SEC JSON API | Move to `adapter::edgar` |

---

## 0) Data Model

Define the target model inside `xbrl::core`, outside any taxonomy-specific module, to contain core financial company data required for all companies.

Start with FASB Concepts Statement 8, Chapter 4.

Concepts Statement 8, Chapter 4 (December 2021) defines the 10 elements of financial statements.
The accounting identities connect the elements.

It gives you:
- **What to extract** — the 10 elements are the canonical set
- **How to validate** — the invariants are the correctness checks
- **How to derive** — if one element is missing, solve for it from the identity (e.g., missing Equity = Assets - Liabilities)

### 0.1) Balance Sheet

3 roll-up items:
- Assets
- Liabilities
- Equity

Invariant: `Assets = Liabilities + Equity`

### 0.2) Cash Flow Statement

3 roll-up items:
- Operating Cash Flow
- Cash Flow from Investing Activities
- Financing Cash Flow

### 0.3) Income Statement

A cascade of subtotals from revenue to net income:
- Revenue − Cost of Revenue = Gross Profit
- Gross Profit − Operating Expenses = Operating Income
- Operating Income − Interest Expense = Pretax Income
- Pretax Income − Income Tax Expense = Net Income
- Net Income + OCI = Comprehensive Income

Each step also has an "other" line. The elements of Concepts Statement 8 split
income into revenue, expenses, gains, and losses, but filers do not present these totals. See "Roll-Up Tree".

### 0.4) Changes in Equity

Links the other statements. Explains additional investment / payout of company substance.

`ΔEquity = Comprehensive Income + Investments by Owners - Distributions to Owners`

The MVP builds no statement of changes in equity. See "Roll-Up Tree", "Disclosures".

### CanonicalElementKind Enum

Decided. The concepts are the lines of the trees and the disclosures in "Roll-Up Tree".
`xbrl/src/core/elements/` holds the hierarchy.

### Standard Concept Set

`CanonicalElementKind` is our own concept set for the standardized layer. Its names are not US GAAP
names. Concepts Statement 8 defines its roots, and the IFRS Conceptual Framework defines assets, liabilities,
equity, income, and expenses in the same terms. So US GAAP and IFRS both map into it, each through
the aliases of its plug-in. Example: `us-gaap:Revenues` and `ifrs-full:Revenue` both map to
`Revenue`.

- The MVP freezes the top lines of the trees in "Roll-Up Tree". A new concept gets a placement in
  a tree or in a disclosure, by the checklist of the `xbrl-standardization` skill.
- A taxonomy concept with no faithful match stays an as-is fact. It never maps to the nearest
  element.
- For one entity, period, and dimensions, at most one concept fills each element. The alias
  order picks it.

### Roll-Up Tree

The standard concepts form one fixed tree per statement. The tree is the same for every company
and every source. It gives the layout of each statement, the "other" lines, the checks, and one
more Tier 3 rule. A concept outside every tree of a statement belongs to a disclosure.

#### Groups

A **group** is one sum: a parent and the concepts that add up to it. Each concept of a statement
has one **placement**:

- `Top`: a total or subtotal on the top level of its statement, such as `Assets` or
  `GrossProfit`.
- `Child { group, weight, zero_if_absent }`: a member of one group. The weight is `+1` or `−1`.
  `zero_if_absent` is `true` if a closed group uses zero for the child when it has no value.

A concept of a disclosure, such as `EarningsPerShareBasic`, has no placement. The statement or
disclosure of a concept is its place in the hierarchy of `CanonicalElementKind`. The `Placed`
trait gives the placement (see "Extension Model").

A group has one of two kinds:

- A **breakdown** splits a parent into its components: `CurrentAssets` into cash, receivables, and
  inventory. The children of a breakdown sit below the parent.
- A **step** makes a subtotal from a **start** line and items: `GrossProfit` = `Revenue` −
  `CostOfRevenue`. The start is the previous subtotal, so steps chain into the cascade of the income
  statement. The start can belong to another statement: `NetIncome` starts the cash flow step of
  `OperatingCashFlow`.

A placement can name a group that `statement::groups()` does not list, such as `bank-assets`. Its
concept resolves, but it gets no line, and it enters no other line. The group enters the roll-up checks
and the roll-up derivation only for a period with its template (see "Industry Templates"). The fourth
quarter and the chronology check still apply for every company
([ADR 0159](../docs/adr/0159-template-concepts-in-unlisted-groups.md)). "Statement Lines of Each
Template" says which concepts these are.

A concept is a child in at most one group. It can be the parent of more than one group and the
start of more than one step. For example, `NetIncome` is the result of the step from
`PretaxIncome`. It is also the parent of its split between the parent and the noncontrolling
interest, and the start of two steps.

The weight follows the sign convention of the `accounting` skill. A value keeps the sign of the
filing, and an expense or a payment is positive. So `CostOfRevenue`, `CapitalExpenditures`, and
`TreasuryStock` carry the weight `−1`.

A group is **closed** if its members equal the parent by definition, such as
`Assets` = `CurrentAssets` + `NonCurrentAssets`. Every other group is **open**: a filer reports
lines that no standard concept holds, so the children do not cover the parent.

A child of a closed group can count as **zero if absent**. Most filers have no temporary equity, no
noncontrolling interest, and no exchange rate effect, and they report no zero for it. If such a
child has no value for the period, the group uses zero. `ExchangeRateEffect` is an exception: with
no value, it counts as zero for the check, but the group derives nothing (see "Derivation From a Closed
Group"). A noncontrolling interest near a value of the kind `replaced-total` is a second exception, unless
the period has a net income of the parent of another kind
([ADR 0193](../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md), Amendment 1). A child with a filed value only in another unit is a third exception
([ADR 0221](../docs/adr/0221-a-closed-group-derives-in-each-currency.md)). The field `zero_if_absent` of `Placement::Child` records it
([ADR 0019](../docs/adr/0019-zero-if-absent-in-the-placement.md)).

#### "Other" Lines

Each open group gets one "other" line: the parent less the start and the weighted children.

```
other = parent − start − Σ(weight × child)
```

- The other line exists only if the parent has a value. A child with no value counts as zero, so
  its amount lands in the other line.
- If a parent has no value, it is transparent. Its children count in the group of the nearest
  ancestor with a value. For example, a bank reports no `CurrentAssets`, so `CashAndEquivalents`
  counts against `Assets`. In the cascade, a step whose start has no value starts from the previous
  subtotal. The items of the skipped step join it.
- If the start of a step has no value and the step has no previous subtotal, the step starts from
  zero. Its other line then holds the start as well. An example is `operating-cash-flow` with no
  `NetIncome`.
- A closed group gets no other line. Its members must add up, and the check of "Checks the Tree
  Gives" tests it.
- A group whose members have two exact starts gets no other line and reports a `MixedStarts`
  finding. The members include the start of a step, the members that stand for a start with no
  value, and the children of a transparent parent that join the group
  ([ADR 0025](../docs/adr/0025-exact-start-splits-copies.md)). The groups of the template of the
  period count too, but only those of the same statement. The step of the template wins: if a bank
  reports no `PretaxIncome`, the members of `bank-pretax-income` stand for it, not those of
  `pretax-income`. If a parent has only breakdowns, the first one counts, so
  `bank-investing-cash-flow` never stands for a missing `InvestingCashFlow`.
- If a member of a closed group has no value and is not zero if absent, the group gets no check.
  If the children of a transparent member count in a closed group, the group becomes open for that
  period and gets an other line. For example, a bank reports no `CurrentAssets` and no
  `NonCurrentAssets`. Then `assets` shows the children of both and an other line.
- **Silver does not store other lines.** The statement output type computes them at read time from
  the standardized facts and the table. An other line is a pure function of stored values and a
  fixed table. A stored copy goes stale whenever a child or the table changes, and it has no as-is
  inputs to name. The gold load builds statements with the output type, so it gets the same lines.

#### Balance Sheet

Instant values. Two top lines, `Assets` and `LiabilitiesAndEquity`, and the identity
`Assets` = `LiabilitiesAndEquity`. New concepts are in bold.

| Concept | Group | Parent | Weight | Closed | Zero if absent |
| ------- | ----- | ------ | ------ | ------ | -------------- |
| `Assets` | top | | | | |
| `CurrentAssets` | `assets` | `Assets` | +1 | yes | no |
| `NonCurrentAssets` | `assets` | `Assets` | +1 | yes | no |
| `CashAndEquivalents` | `current-assets` | `CurrentAssets` | +1 | no | |
| `ShortTermInvestments` | `current-assets` | `CurrentAssets` | +1 | no | |
| `AccountsReceivable` | `current-assets` | `CurrentAssets` | +1 | no | |
| `Inventory` | `current-assets` | `CurrentAssets` | +1 | no | |
| `PropertyPlantEquipment` | `non-current-assets` | `NonCurrentAssets` | +1 | no | |
| `Goodwill` | `non-current-assets` | `NonCurrentAssets` | +1 | no | |
| `IntangibleAssets` | `non-current-assets` | `NonCurrentAssets` | +1 | no | |
| **`OperatingLeaseAssets`** | `non-current-assets` | `NonCurrentAssets` | +1 | no | |
| **`LiabilitiesAndEquity`** | top | | | | |
| `Liabilities` | `liabilities-and-equity` | `LiabilitiesAndEquity` | +1 | yes | no |
| **`TemporaryEquity`** | `liabilities-and-equity` | `LiabilitiesAndEquity` | +1 | yes | yes |
| `Equity` | `liabilities-and-equity` | `LiabilitiesAndEquity` | +1 | yes | no |
| `CurrentLiabilities` | `liabilities` | `Liabilities` | +1 | yes | no |
| `NonCurrentLiabilities` | `liabilities` | `Liabilities` | +1 | yes | no |
| **`AccountsPayable`** | `current-liabilities` | `CurrentLiabilities` | +1 | no | |
| **`ShortTermDebt`** | `current-liabilities` | `CurrentLiabilities` | +1 | no | |
| **`AccruedLiabilities`** | `current-liabilities` | `CurrentLiabilities` | +1 | no | |
| **`DeferredRevenue`** | `current-liabilities` | `CurrentLiabilities` | +1 | no | |
| **`OperatingLeaseLiabilitiesCurrent`** | `current-liabilities` | `CurrentLiabilities` | +1 | no | |
| `LongTermDebt` | `non-current-liabilities` | `NonCurrentLiabilities` | +1 | no | |
| **`OperatingLeaseLiabilitiesNonCurrent`** | `non-current-liabilities` | `NonCurrentLiabilities` | +1 | no | |
| **`DeferredTaxLiabilities`** | `non-current-liabilities` | `NonCurrentLiabilities` | +1 | no | |
| **`EquityAttributableToParent`** | `equity` | `Equity` | +1 | yes | no |
| **`NoncontrollingInterest`** | `equity` | `Equity` | +1 | yes | yes |
| **`AdditionalPaidInCapital`** | `equity-attributable-to-parent` | `EquityAttributableToParent` | +1 | no | |
| `RetainedEarnings` | `equity-attributable-to-parent` | `EquityAttributableToParent` | +1 | no | |
| **`TreasuryStock`** | `equity-attributable-to-parent` | `EquityAttributableToParent` | −1 | no | |
| **`AccumulatedOtherComprehensiveIncome`** | `equity-attributable-to-parent` | `EquityAttributableToParent` | +1 | no | |

- `LiabilitiesAndEquity` holds temporary equity. Under SEC rules, redeemable stock sits between
  liabilities and equity. Without it, `Assets` = `Liabilities` + `Equity` fails for each filer with
  temporary equity.
- `CommitmentsAndContingencies` is also a child of `LiabilitiesAndStockholdersEquity` in the 2026
  calculation tree. Filers tag it with no value or zero. The group leaves it out. A filer that gives
  it a value fails the check, and the finding shows it.
- A classified balance sheet makes `assets` and `liabilities` closed. An unclassified balance
  sheet, such as of a bank or an insurer, reports no current subtotals. Then both subtotals are
  transparent, and the children count against `Assets` and `Liabilities`.

#### Income Statement

Duration values. The income statement is a cascade of steps, not a tree of components. The
balance sheet splits each total into parts. The income statement starts from revenue and adds or
subtracts items until it reaches net income. Each subtotal is the start of the next step.

| Concept | Group | Kind | Parent | Start | Weight | Closed |
| ------- | ----- | ---- | ------ | ----- | ------ | ------ |
| `Revenue` | top | | | | | |
| `CostOfRevenue` | `gross-profit` | step | `GrossProfit` | `Revenue` | −1 | yes |
| `GrossProfit` | top | | | | | |
| **`OperatingExpenses`** | `operating-income` | step | `OperatingIncome` | `GrossProfit` | −1 | no |
| `SellingGeneralAdmin` | `operating-expenses` | breakdown | `OperatingExpenses` | | +1 | no |
| `ResearchDevelopment` | `operating-expenses` | breakdown | `OperatingExpenses` | | +1 | no |
| `OperatingIncome` | top | | | | | |
| `InterestExpense` | `pretax-income` | step | `PretaxIncome` | `OperatingIncome` | −1 | no |
| **`PretaxIncome`** | top | | | | | |
| **`IncomeTaxExpense`** | `net-income` | step | `NetIncome` | `PretaxIncome` | −1 | no |
| `NetIncome` | top | | | | | |
| **`NetIncomeAttributableToParent`** | `net-income-attribution` | breakdown | `NetIncome` | | +1 | yes |
| **`NetIncomeAttributableToNoncontrollingInterest`** | `net-income-attribution` | breakdown | `NetIncome` | | +1 | yes, zero if absent |
| `OtherComprehensiveIncome` | `comprehensive-income` | step | `ComprehensiveIncome` | `NetIncome` | +1 | yes |
| `ComprehensiveIncome` | top | | | | | |

The other line of each open step has a name in the layout:

| Group | Other line | What it holds |
| ----- | ---------- | ------------- |
| `operating-income` | Other operating income (expense) | Gains on disposals, government assistance, and other operating lines |
| `operating-expenses` | Other operating expenses | Depreciation shown on its own line, restructuring, and other expense lines |
| `pretax-income` | Other non-operating income (expense) | Interest income, equity method income before tax, foreign exchange gains, and pension costs other than service cost |
| `net-income` | Other items after tax | Discontinued operations, and equity method income after tax |

- The cascade ends with comprehensive income: `ComprehensiveIncome` = `NetIncome` +
  `OtherComprehensiveIncome`. A filer can present it below net income or in a second statement.
  The layout always shows it at the end of the income statement. It is no statement of its own.
- The cascade has no `Expenses`, `Gains`, or `Losses`. Concepts Statement 8
  defines these elements, but no filer presents their totals, so no standard concept holds them.
  See "Placement of the Concepts".
- `NonoperatingIncomeExpense` is no standard concept. In the 2026 calculation tree it excludes
  interest expense. Many filers use it for a total that includes interest. The other line of
  `pretax-income` holds the same amount without that doubt.
- A single-step filer reports `CostsAndExpenses` and no gross profit. Then `GrossProfit` has no
  value, because `gross-profit` never derives its parent. `operating-income` starts from `Revenue`,
  and the cost of revenue counts in the step.
- Known limit: some filers tag their total costs, cost of revenue included, as
  `OperatingExpenses`. If such a filer also reports `CostOfRevenue`, the cascade counts the cost of
  revenue twice. The other line of `operating-income` then holds the cost of revenue with a positive sign. A measurement on real
  filings decides whether this needs a guard.

#### Cash Flow Statement

Duration values, except `CashAndRestrictedCash`, whose values are instants. The top line of the
tree is `NetChangeInCash`.

| Concept | Group | Kind | Parent | Start | Weight | Closed |
| ------- | ----- | ---- | ------ | ----- | ------ | ------ |
| **`NetChangeInCash`** | top | | | | | |
| `OperatingCashFlow` | `net-change-in-cash` | breakdown | `NetChangeInCash` | | +1 | yes |
| `InvestingCashFlow` | `net-change-in-cash` | breakdown | `NetChangeInCash` | | +1 | yes |
| `FinancingCashFlow` | `net-change-in-cash` | breakdown | `NetChangeInCash` | | +1 | yes |
| **`ExchangeRateEffect`** | `net-change-in-cash` | breakdown | `NetChangeInCash` | | +1 | yes, zero if absent |
| `DepreciationAmortization` | `operating-cash-flow` | step | `OperatingCashFlow` | `NetIncome` | +1 | no |
| `ShareBasedCompensation` | `operating-cash-flow` | step | `OperatingCashFlow` | `NetIncome` | +1 | no |
| `CapitalExpenditures` | `investing-cash-flow` | breakdown | `InvestingCashFlow` | | −1 | no |
| **`Acquisitions`** | `investing-cash-flow` | breakdown | `InvestingCashFlow` | | −1 | no |
| **`InvestmentPurchases`** | `investing-cash-flow` | breakdown | `InvestingCashFlow` | | −1 | no |
| **`InvestmentProceeds`** | `investing-cash-flow` | breakdown | `InvestingCashFlow` | | +1 | no |
| `DividendsPaid` | `financing-cash-flow` | breakdown | `FinancingCashFlow` | | −1 | no |
| `ShareRepurchases` | `financing-cash-flow` | breakdown | `FinancingCashFlow` | | −1 | no |
| **`DebtIssued`** | `financing-cash-flow` | breakdown | `FinancingCashFlow` | | +1 | no |
| **`DebtRepaid`** | `financing-cash-flow` | breakdown | `FinancingCashFlow` | | −1 | no |
| **`DebtChange`** | `financing-cash-flow` | breakdown | `FinancingCashFlow` | | +1 | no |
| **`StockIssued`** | `financing-cash-flow` | breakdown | `FinancingCashFlow` | | +1 | no |

- `operating-cash-flow` is a step from `NetIncome`, because the indirect method starts from net
  income. Its other line holds the other adjustments and the changes in working capital. A filer
  that uses the direct method reports no reconciliation in the statement. Then the other line holds
  the receipts and payments less net income.
- `NetIncome` in the cash flow statement is the same standardized fact as in the income statement.
  So the cross-statement check of "5) Validation" on net income always holds and needs no code.
- **`CashAndRestrictedCash`** is a top line outside the table: it is the cash at the end of the
  period that the statement reconciles, with cash equivalents and restricted cash. Its values are
  instants, and it is in no group. A period
  before ASU 2016-18 has no value. The balance sheet line stays `CashAndEquivalents`.
- No rule derives `NetChangeInCash` from two balances. The check of the cash roll forward compares
  it with two balances (see "Checks the Tree Gives").
- On the cash flow statement, only `NetChangeInCash` and `ExchangeRateEffect` carry a scope (see "`StandardizedFact`"). A value
  from a concept before ASU 2016-18 has the scope `ExcludesRestrictedCash`. The three cash flow
  totals carry no scope, and they count with either scope. The reasons are in
  [ADR 0049](../docs/adr/0049-concepts-before-2018-and-the-cash-scope.md).

#### Disclosures

A disclosure is a set of concepts outside the trees of the statements. The concepts of `PerShare`
have no parent, no other line, and no roll-up check. EPS sits on the face of the income statement
(ASC 260-10-45-2), but it adds to no line, so it is a disclosure here. A disclosure with its own
sum implements the trait `Summed` (see "Extension Model").

- `PerShare`: `EarningsPerShareBasic` and `EarningsPerShareDiluted`. A per-share value does not add
  with other lines, and it does not add over periods. `core/period/q4-from-fy@2` already skips it.
- `DebtMaturities`: the maturity ladder and its total (see "Debt Maturities").
- `ShareCount`: 17 share counts, such as `SharesOutstanding`, the common shares outstanding at an
  instant (see "Shares Outstanding" and "Share Counts as Filed").
- `AverageShares`: `WeightedAverageSharesBasic` and `WeightedAverageSharesDiluted`, the averages
  behind earnings per share (see "Weighted Average Shares").
- `Debt`: `TotalDebt`, short-term and long-term debt in one figure (see "Total Debt"). The code does not
  hold it yet.
- Segments are not a disclosure. A segment value is a standard concept with a member of a segment
  axis, and "Segment Values" says how the tree applies to it.

A disclosure is a variant of `DisclosureConcept` with its own concept enum, such as
`PerShare(PerShareConcept)`. A new disclosure adds a variant and its concepts (see "Extension
Model"). It changes no placement, no group, and no check of the trees.

**Changes in equity** get no statement in the MVP. The statement of changes in equity is a roll
forward per component of equity, such as retained earnings and treasury stock. Filers tag each
column with a member of `StatementEquityComponentsAxis`. Tiers 1 and 2 give such a fact no
candidate, because the axis is no segment axis (see "Segment Values"). The balance sheet already holds the closing balance of each
component, and the cash flow statement holds the dividends and repurchases paid. A later design
adds the roll forward with the dimensions.

#### Extension Model

The concepts and the statements follow the shape of the `sec` error hierarchy in
`sec/src/lib/error/`. That hierarchy nests `#[non_exhaustive]` enums by level and gives each level
its own module. Each level converts up with `From` and down with `TryFrom`. A new case adds one
module and one variant, and its siblings do not change.

| `sec` errors | Standard concepts |
| ------------ | ----------------- |
| `ErrorKind` | `CanonicalElementKind` |
| `StateMachine` | `StatementConcept`, `DisclosureConcept` |
| `State`, `Transition` | `BalanceSheetConcept`, `IncomeStatementConcept`, `CashFlowConcept`, `PerShareConcept`, `DebtMaturityConcept`, `ShareCountConcept`, `AverageSharesConcept` |
| a leaf error | a concept, such as `Assets` |

`CanonicalElementKind` is the top of the hierarchy. [ADR 0011](../docs/adr/0011-concept-hierarchy.md)
records why the concepts nest this way, and why the placement holds the parent and the weight.

```rust
#[non_exhaustive]
pub enum CanonicalElementKind {
    Statement(StatementConcept),
    Disclosure(DisclosureConcept),
}

#[non_exhaustive]
pub enum StatementConcept {
    BalanceSheet(BalanceSheetConcept),
    IncomeStatement(IncomeStatementConcept),
    CashFlow(CashFlowConcept),
}

#[non_exhaustive]
pub enum DisclosureConcept {
    PerShare(PerShareConcept),
    DebtMaturities(DebtMaturityConcept),
    ShareCount(ShareCountConcept),
    AverageShares(AverageSharesConcept),
}

#[non_exhaustive]
pub enum BalanceSheetConcept { Assets, CurrentAssets, /* … */ }

impl From<BalanceSheetConcept> for StatementConcept { /* … */ }
impl From<StatementConcept> for CanonicalElementKind { /* … */ }
impl TryFrom<CanonicalElementKind> for BalanceSheetConcept {
    type Error = CanonicalElementKind; // gives back a concept of another statement or disclosure
    /* … */
}
```

```
xbrl/src/core/elements/
  mod.rs                         CanonicalElementKind, Concept, Measured, Placed, Summed,
                                 SumRole, Timed, Cadence, and the call of the middle macro: StatementConcept,
                                 DisclosureConcept, the conversions
  macros.rs                      the innermost macro and the middle macro
  roll_up.rs                     Placement, Weight, Group, GroupKind, GroupName
  statement/
    mod.rs                       the groups of every statement joined
    balance_sheet.rs             BalanceSheetConcept, its placements, BalanceSheetGroup, its groups
    income_statement.rs          IncomeStatementConcept, its placements, IncomeStatementGroup, its groups
    cash_flow.rs                 CashFlowConcept, its placements, CashFlowGroup, its groups
  disclosure/
    mod.rs                       the disclosure modules
    per_share.rs                 PerShareConcept
    debt_maturities.rs           DebtMaturityConcept, its roles and cadences
    share_count.rs               ShareCountConcept, its unit and cadences, ShareKind, ShareMeasure
    average_shares.rs            AverageSharesConcept, its unit and cadences
xbrl/src/core/statement/
  mod.rs                         FinancialStatement, StatementKind, Statement, StatementLine
  balance_sheet.rs               BalanceSheet view
  income_statement.rs            IncomeStatement view
  cash_flow.rs                   CashFlowStatement view
  layout.rs                      statement_layout, LayoutRow, LayoutLine, Term
```

**Each statement module owns its part of the tree.** `balance_sheet.rs` holds the placement of
each balance sheet concept and the groups whose parent is a balance sheet concept. A group from
another statement, such as `operating-cash-flow` with its start `NetIncome`, belongs to the
module of its parent. Each module lists its groups in the order of its table. `statement/mod.rs`
joins the groups in the order balance sheet, income statement, cash flow. That order is the order
of "Derivation From a Closed Group".

Two traits describe a concept. Each innermost enum, such as `BalanceSheetConcept`, implements
`Concept`. Each enum of a statement also implements `Placed`:

```rust
pub trait Concept: Copy + Eq + 'static {
    /// Every variant, in the order of the enum.
    const ALL: &'static [Self];
    /// The stored name, such as `NetIncome`.
    fn name(self) -> &'static str;
    /// The label for people, such as `Net Income`.
    fn label(self) -> &'static str;
}

/// A concept with a place in the tree of a statement.
pub trait Placed: Concept {
    /// The parent and the weight, or a top line.
    fn placement(self) -> Placement;
}
```

- `Placed` is a subtrait of `Concept`, because every concept with a placement also has a name and
  a label. A disclosure implements `Concept` only, so the hierarchy alone says that a concept is a
  disclosure. A disclosure whose values add up, such as `DebtMaturities`, also implements
  `Summed`, and `Timed` if a concept does not have a value in every period (see "Debt Maturities").
- A declarative macro defines each innermost enum and its `ALL` from one list of variants, so the
  two cannot drift.
- A second macro defines each middle enum, `StatementConcept` and `DisclosureConcept`, from its
  list of innermost enums. The same macro builds `INNERMOST: &[&[CanonicalElementKind]]`, one entry
  per innermost enum, each built with `element()`. So a variant of a middle enum cannot miss
  `INNERMOST`. The parse from the name and the uniqueness test walk it. Each entry also lists the
  traits of the enum beyond `Concept`, such as `Summed` and `Timed` (see "Debt Maturities").
- A trait method cannot be a `const fn`. The alias lists and the part rules are `const` tables. So
  each innermost enum also has an inherent `const fn element(self) -> CanonicalElementKind`, and a
  list writes `BalanceSheetConcept::Assets.element()`. Run-time code converts with `From` one level
  at a time, as in `sec`, or calls `element()`.
- `Concept` and `Placed` are new traits next to the existing traits, so they change no trait (`AGENTS.md`,
  "Open-Closed Principle").
- A parent in the tree is a sum, not a container, so the nesting stops at the statement. A sum can
  start from another statement, as `operating-cash-flow` starts from `NetIncome`. `placement()`
  names the parent and the weight. A move to a new parent changes one arm of `placement()` and no
  type.
- The statement of a concept comes from its place in the hierarchy. The placement needs no
  statement.
- The name in silver stays the name of the innermost variant, such as `NetIncome`, not a path
  such as `Statement.IncomeStatement.NetIncome`. A test walks `INNERMOST` and checks that no two
  concepts share a name. So the parse from the name finds one concept, and every
  stored name stays valid.
- `Serialize` writes `name()`. A derived `Serialize` writes the path, so the implementation writes
  it by hand. The `api` crate derives its concept ID from this name.
- `Display` writes `label()`. The `api` crate shows it as the name of a concept.
- `Ord` sorts by statement first, then by concept.

A change touches these places, and no others:

| Change | Adds | Changes |
| ------ | ---- | ------- |
| A concept in an existing statement | a variant in the macro of its enum, an arm of each method of `Concept` and `Placed`, an alias list | nothing else |
| A group | an entry in the groups of the module of its parent | nothing else |
| A start of a step from another statement | an entry in `STARTS` of the view, and its accessor | nothing else |
| A disclosure, such as `PerShare` | a module with its enum and its `impl Concept`, a variant of `DisclosureConcept`, alias lists | nothing else |
| A disclosure in one unit, such as `ShareCount` | the same, an `impl Measured` with the unit, an `impl Timed` if a concept does not have a value in every period, these traits in the macro entry of the disclosure, and the test of each trait | nothing else |
| A disclosure with a sum, such as `DebtMaturities` | the same, an `impl Summed` with its name and tolerance, an `impl Timed` if a concept does not have a value in every period, these traits in the macro entry of the disclosure, and the test of each trait | nothing else |
| A statement, such as changes in equity | a module in `elements/statement` with its enum, its `impl Concept` and `impl Placed`, and its groups, a variant of `StatementConcept`, `StatementKind`, and `FinancialStatement`, a view with `From` and `TryFrom` | nothing else |

Each enum is `#[non_exhaustive]`, so a `match` outside the crate keeps compiling when a variant
arrives. A new variant is outside the Open-Closed Principle, which covers traits only.

#### Checks the Tree Gives

The checks run in the series step, on the values without dimensions after
`core/dedup/newest-filing@1` and the period identities. Each failed check is a finding. A check never removes a value.

1. **Closed group.** The members of a closed group must equal the parent. This covers `assets`,
   `liabilities-and-equity`, `liabilities`, `equity`, `gross-profit`, `net-income-attribution`,
   `comprehensive-income`, and `net-change-in-cash`. For a period of a bank, it also covers
   `net-interest-income`, `bank-revenue`, and `bank-pretax-income`. A failure is a `RollUpMismatch`
   finding. A period without a classified balance sheet gets no check of `assets` and `liabilities`.
2. **Balance sheet identity.** `Assets` must equal `LiabilitiesAndEquity`. It is the check of
   `core/identity/balance-sheet@1`. A failure is a `RollUpMismatch` finding.
3. **Negative other.** The other line of `current-assets`, `non-current-assets`,
   `current-liabilities`, `non-current-liabilities`, and `operating-expenses` must not fall below
   zero. Each child of these groups is a part of the parent with the same sign. A negative other
   line means that two children overlap, or that an alias list holds a wider concept. A failure is a
   `NegativeOther` finding. Other lines of steps and of equity can be negative, so they get no
   check. Planned: `assets` and `liabilities` join (see "Statement Lines of Each Template").
4. **Cash roll forward.** The opening balance plus `NetChangeInCash` must equal the closing
   balance. A failure is a `RollForwardMismatch` finding
   ([ADR 0052](../docs/adr/0052-change-in-cash-against-two-balances.md)).
5. **Template check.** The checks of the template of the period, such as `insurer-claims` (see
   "Industry Templates"). A failure is a `RollUpMismatch` finding.

The tolerance is the one of "5) Validation": ±0.1% of the largest absolute value in the group,
not of the parent. For the balance sheet identity, the base is the larger of `Assets` and
`LiabilitiesAndEquity`. For the cash roll forward, the base is the largest of the opening balance,
the change, and the closing balance. In a step, the parent can be near zero while its
members are large. Comprehensive income of 1 from net income of 10,000 and OCI of −9,999 is an example. Then a base of the parent
fails on the rounding of the members.

A value that `core/roll-up/<group>@1` derived from a group makes that group hold by construction.
So the check of that group is skipped for that period.

- `check_roll_ups` in `core/roll_up_check.rs` runs the checks on the series of one entity. It
  takes the facts of `core/period/q4-from-fy@2`, of `core/roll-up/<group>@1`, and of the segment
  sum next to the series.
- A closed group gets no check for a period if a member has no value and is not zero if absent,
  or if dedup blocks a member. `ExchangeRateEffect` counts as zero in the check.
- The values of one period end and length in quarters share a slot, which holds every group of
  that period. If two members of one group, or two values of one member, have different exact
  starts, such as a quarter and a 4-month stub, that group gets no check, gives no derived value, gets no other line in the
  statement, and reports a `MixedStarts` finding. The members of a group are the values that the
  statement counts in it: the start of a step, the members that stand for a start with no value,
  and the children of a transparent parent that join the group. The other groups of the slot keep
  their checks ([ADR 0025](../docs/adr/0025-exact-start-splits-copies.md)).
- If `NetChangeInCash` and `ExchangeRateEffect` differ in scope, `net-change-in-cash` gets no check
  and reports a `MixedScopes` finding. The three totals carry no scope and count with either. `derive_from_closed_groups` skips the group and reports nothing.
- `check_roll_ups` reports the `MixedStarts` finding. `derive_from_closed_groups` skips the group
  and reports nothing, so a group reports `MixedStarts` once per slot.
- The negative other check reads the other line of the statement output type (see "7) Financial
  Statement Output Types"). It computes no other line of its own.
- The cash roll forward reads a balance by the scope of the change. A change with no scope reads
  `CashAndRestrictedCash`. A change with the scope `ExcludesRestrictedCash` reads
  `CashAndEquivalents`.
- Neither `MixedStarts` nor `MixedScopes` stops the cash roll forward of the slot.
- The opening balance is the balance at the day before the exact start of the change, with no
  window. The closing balance is the balance at the end. A year-to-date change of a 10-Q starts on
  the first day of the fiscal year, so its opening balance is the balance at the end of the prior
  fiscal year.
- The cash roll forward checks every change without dimensions, of any length, and the derived
  changes of `core/period/q4-from-fy@2` and `core/roll-up/net-change-in-cash@1`. The three values
  must share one unit. A balance can come from any filing of the entity.
- The cash roll forward gets no check and reports nothing if the change, the opening balance, or
  the closing balance has no value, or if dedup blocks one of them.
- Cash of discontinued operations before 2018 has no balance concept, so a filer with discontinued
  operations can get a false `RollForwardMismatch`.
- A bank before 2018 can reconcile `CashAndDueFromBanks` alone. Its `CashAndEquivalents` also holds
  the deposits in banks, so it can get a false `RollForwardMismatch` too
  ([ADR 0052](../docs/adr/0052-change-in-cash-against-two-balances.md), Amendment 1).

#### Derivation From a Closed Group

A closed group with exactly one unknown member gives that member as a Tier 3 value. Only values
without dimensions count. The unknown can
be the parent, the start, or a child. A child that is zero if absent counts as known, with three exceptions.
The first is `ExchangeRateEffect` (see below). The second is a child with a filed value only in another unit. The third is a
noncontrolling interest near a value of the kind `replaced-total`. It still counts as known if the period has a net income of the parent with another kind of rule
([ADR 0193](../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md), Amendment 1).

- `derive_from_closed_groups` in `core/closed_group.rs` applies the rule to the series of one
  entity.
- The rule ID is `core/roll-up/<group>@1`, for example `core/roll-up/liabilities@1`. The balance
  sheet identity keeps `core/identity/balance-sheet@1`.
- The rule runs after `core/period/q4-from-fy@2` and fills only a period that has no value.
- The rule repeats until no group gives a new value. For example, `Liabilities` comes from
  `liabilities-and-equity`, and then `NonCurrentLiabilities` comes from `liabilities`.
- The rule works on each unit of a period on its own
  ([ADR 0221](../docs/adr/0221-a-closed-group-derives-in-each-currency.md)). Many foreign filers add a translation into US dollars to
  the newest year. For example, Hello Group reports its equity for 2025 in yuan and in US dollars (0001193125-26-183444).
- If a child that is zero if absent has a filed value only in another unit, the group derives nothing. So a noncontrolling
  interest that the filer did not translate never counts as zero.
- The confidence is `Derived`, or the weakest confidence of an input.
- Open groups give no derivation. Their other line is unknown.
- The groups of a period come from its template (see "Industry Templates"). For example, a filing without
  a classified balance sheet derives no `CurrentAssets` from `NonCurrentAssets`.
- `gross-profit` never derives its parent. A single-step filer chooses not to present gross
  profit, and its cost of revenue can leave out depreciation. The group can still derive
  `Revenue` or `CostOfRevenue`.
- If `ExchangeRateEffect` has no value, `net-change-in-cash` derives nothing, and its check uses
  zero. A filer that reports no exchange rate effect can still have one under a concept outside
  the alias list. If it counted as zero, the rule would derive a wrong `NetChangeInCash`.
- `net-change-in-cash` derives and checks only values of one scope. A derived value takes the scope
  of the members that carry one. If `NetChangeInCash` and `ExchangeRateEffect` differ in scope, the
  group derives nothing (see "Checks the Tree Gives").
- In each pass, the rule visits the closed groups of the template first. Then it visits the other
  groups in the order in which they first appear in the tables of "Roll-Up Tree". The first group that gives a value wins. The rule still checks every other
  group that holds the member, so a disagreement is a `RollUpMismatch` finding.
  [ADR 0152](../docs/adr/0152-bank-income-groups-are-closed.md), Amendment 1, puts the template
  first. [ADR 0013](../docs/adr/0013-order-of-the-groups.md) records the order of the other groups.
- A failed group of a bank stops each closed group that shares a member with it (see "Lines of the
  Bank").
- The series key (`period_end`, `quarters`) does not tell a three-month value from a four-month
  value. If one concept has only a three-month value and another has only a four-month value,
  both enter one slot. The exact start tells them apart, so a group that holds both derives
  nothing (see "Checks the Tree Gives"). In the fixture of "Worked Example", `operating-cash-flow`
  starts from the three-month net income and holds four-month lines, so it derives nothing.

This rule fills common gaps. In CY2025, 5,564 filers reported `Liabilities`, and 6,090 reported
`LiabilitiesAndStockholdersEquity`. Only 781 reported `AssetsNoncurrent`, against 4,908 for
`AssetsCurrent` (SEC frames API).

Risk: a zero-if-absent child that a filer reports under a concept outside its alias list counts as
zero. Then the derived value absorbs it. The balance sheet identity still holds, so no check
catches it.

#### Placement of the Concepts

The concepts of `CanonicalElementKind` take these places in the trees and disclosures.

| Concept | Placement |
| ------- | --------- |
| `Assets` | top of the balance sheet |
| `Liabilities` | child of `liabilities-and-equity` |
| `Equity` | child of `liabilities-and-equity` |
| `Revenue` | top of the income statement, start of `gross-profit` |
| `NetIncome` | top of the income statement |
| `OtherComprehensiveIncome` | item of `comprehensive-income` |
| `ComprehensiveIncome` | top of the income statement, last subtotal of the cascade |
| `OperatingCashFlow` | child of `net-change-in-cash` |
| `InvestingCashFlow` | child of `net-change-in-cash` |
| `FinancingCashFlow` | child of `net-change-in-cash` |
| `CurrentAssets` | child of `assets` |
| `NonCurrentAssets` | child of `assets` |
| `CashAndEquivalents` | child of `current-assets` |
| `ShortTermInvestments` | child of `current-assets` |
| `AccountsReceivable` | child of `current-assets` |
| `Inventory` | child of `current-assets` |
| `PropertyPlantEquipment` | child of `non-current-assets` |
| `Goodwill` | child of `non-current-assets` |
| `IntangibleAssets` | child of `non-current-assets` |
| `OperatingLeaseAssets` | child of `non-current-assets` |
| `CurrentLiabilities` | child of `liabilities` |
| `NonCurrentLiabilities` | child of `liabilities` |
| `AccruedLiabilities` | child of `current-liabilities` |
| `DeferredRevenue` | child of `current-liabilities` |
| `OperatingLeaseLiabilitiesCurrent` | child of `current-liabilities` |
| `LongTermDebt` | child of `non-current-liabilities` |
| `OperatingLeaseLiabilitiesNonCurrent` | child of `non-current-liabilities` |
| `DeferredTaxLiabilities` | child of `non-current-liabilities` |
| `RetainedEarnings` | child of `equity-attributable-to-parent` |
| `CostOfRevenue` | item of `gross-profit` |
| `GrossProfit` | top of the income statement |
| `SellingGeneralAdmin` | child of `operating-expenses` |
| `ResearchDevelopment` | child of `operating-expenses` |
| `InterestExpense` | item of `pretax-income` |
| `OperatingIncome` | top of the income statement |
| `EarningsPerShareBasic` | disclosure `PerShare` |
| `EarningsPerShareDiluted` | disclosure `PerShare` |
| `DepreciationAmortization` | item of `operating-cash-flow` |
| `CapitalExpenditures` | child of `investing-cash-flow` |
| `Acquisitions` | child of `investing-cash-flow` |
| `InvestmentPurchases` | child of `investing-cash-flow` |
| `InvestmentProceeds` | child of `investing-cash-flow` |
| `DividendsPaid` | child of `financing-cash-flow` |
| `ShareRepurchases` | child of `financing-cash-flow` |
| `DebtIssued` | child of `financing-cash-flow` |
| `DebtRepaid` | child of `financing-cash-flow` |
| `DebtChange` | child of `financing-cash-flow` |
| `StockIssued` | child of `financing-cash-flow` |
| `ShareBasedCompensation` | item of `operating-cash-flow` |
| `OperatingExpenses` | item of `operating-income` |
| `PretaxIncome` | top of the income statement |
| `IncomeTaxExpense` | item of `net-income` |
| `NetIncomeAttributableToParent` | child of `net-income-attribution` |
| `NetIncomeAttributableToNoncontrollingInterest` | child of `net-income-attribution` |
| `NetChangeInCash` | top of the cash flow statement |
| `ExchangeRateEffect` | child of `net-change-in-cash` |
| `CashAndRestrictedCash` | top of the cash flow statement |
| `CashAndDueFromBanks`, `InterestBearingDepositsInBanks` | child of `bank-cash` |
| `DepositsOutsideCash`, `AvailableForSaleSecurities`, `HeldToMaturitySecurities`, `LoansNet` | child of `bank-assets` |
| `Deposits` | child of `bank-liabilities` |
| `LoansOriginatedNet` | child of `bank-investing-cash-flow` |
| `DepositsChange` | child of `bank-financing-cash-flow` |
| `OperatingInterestIncome`, `OperatingInterestExpense` | child of `net-interest-income` |
| `NetInterestIncome`, `NoninterestIncome` | child of `bank-revenue` |
| `ProvisionForCreditLosses`, `NoninterestExpense` | child of `bank-pretax-income` |
| `CompensationExpense`, `OccupancyExpense` | child of `noninterest-expense` |
| `PremiumsEarned`, `NetInvestmentIncome`, `CustomerRevenue`, `LeaseIncome` | child of `insurer-revenue` |
| `BenefitsLossesAndExpenses` | item of `insurer-pretax-income` |
| `PolicyholderBenefitsAndClaims`, `PolicyAcquisitionCostAmortization`, `InterestCreditedToPolicyholders` | child of `benefits-losses-and-expenses` |
| `Investments`, `PremiumsReceivable`, `ReinsuranceRecoverables`, `DeferredPolicyAcquisitionCosts`, `SeparateAccountAssets` | child of `insurer-assets` |
| `UnpaidClaims`, `FuturePolicyBenefits`, `UnearnedPremiums`, `PolicyholderFunds`, `SeparateAccountLiabilities` | child of `insurer-liabilities` |
| `PolicyholderDeposits`, `PolicyholderWithdrawals` | child of `insurer-financing-cash-flow` |
| `LongTermDebtIncludingCurrentMaturities` | disclosure `DebtMaturities`, total |
| `DebtDueInYearOne` to `DebtDueInYearFive`, `DebtDueAfterYearFive` | disclosure `DebtMaturities`, parts |
| `SharesOutstanding` and the 16 other counts of "Share Counts as Filed" | disclosure `ShareCount` |
| `WeightedAverageSharesBasic`, `WeightedAverageSharesDiluted` | disclosure `AverageShares` |
| `TotalDebt`, not in the code yet | disclosure `Debt` |

No standard concept holds expenses, gains, or losses. No US GAAP concept holds their totals, no
rule fills them, and no filer presents them. The cascade holds them in `OperatingExpenses`,
`InterestExpense`, `IncomeTaxExpense`, and the other lines. Concepts Statement 8, Chapter 4,
keeps them as elements, and the identity in "Three Layers" names them.

#### Concepts to Add

Each concept below is a line of filers' statements. The count is the number of filers that
reported the first concept of the alias list in the SEC frames API. The frames are `CY2025Q4I` for
instants and `CY2025` for durations, read on 2026-11-09. For comparison, 6,206 filers reported `Assets` and
5,795 reported `NetCashProvidedByUsedInOperatingActivities`.

| Concept | Alias list | Parts | Filers |
| ------- | ---------- | ----- | ------ |
| `LiabilitiesAndEquity` | `LiabilitiesAndStockholdersEquity` | | 6,090 |
| `TemporaryEquity` | `TemporaryEquityCarryingAmountIncludingPortionAttributableToNoncontrollingInterests` | `TemporaryEquityCarryingAmountAttributableToParent` (448) and `RedeemableNoncontrollingInterestEquityCarryingAmount` (311). Each blocks the other. Then the three concepts below the second part, and last `RedeemableNoncontrollingInterestEquityOtherFairValue` (counts not measured). These four block nothing, so if two of them appear without the second part, the first counts alone | 130 |
| `AccountsPayable` | `AccountsPayableCurrent` | | 3,615 |
| `ShortTermDebt` | `DebtCurrent` | `LongTermDebtAndCapitalLeaseObligationsCurrent` (354) and `ShortTermBorrowings` (756). Each blocks the other | 365 |
| `EquityAttributableToParent` | `StockholdersEquity` | | 5,810 |
| `NoncontrollingInterest` | `MinorityInterest` | | 1,543 |
| `AdditionalPaidInCapital` | `AdditionalPaidInCapital` | `AdditionalPaidInCapitalCommonStock` (1,972), other part `AdditionalPaidInCapitalPreferredStock` | 3,505 |
| `TreasuryStock` | `TreasuryStockValue` | `TreasuryStockCommonValue` (1,056), other part `TreasuryStockPreferredValue` | 854 |
| `AccumulatedOtherComprehensiveIncome` | `AccumulatedOtherComprehensiveIncomeLossNetOfTax` | | 3,821 |
| `OperatingExpenses` | `OperatingExpenses` | | 2,929 |
| `PretaxIncome` | `IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest` | `IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments` (382), other part `IncomeLossFromEquityMethodInvestments` and the concept below it. Then `IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic`, other parts `IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign` and the first part | 4,561 |
| `IncomeTaxExpense` | `IncomeTaxExpenseBenefit` | | 4,848 |
| `NetIncomeAttributableToParent` | `NetIncomeLoss` | `NetIncomeLossAvailableToCommonStockholdersBasic`, then `NetIncomeLossAttributableToParentDiluted`, each only if the calculation of the filer proves it | 5,707 |
| `NetIncomeAttributableToNoncontrollingInterest` | `NetIncomeLossAttributableToNoncontrollingInterest` | | 1,471 |
| `NetChangeInCash` | `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect` | `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect` (1,324), other part the alias list of `ExchangeRateEffect` | 4,511 |
| `ExchangeRateEffect` | `EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations` | `EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents` (1,747), other part `EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations` | 857 |
| `CashAndRestrictedCash` | `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations` | `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`, other part `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations` | not counted |

- Each list follows the rules of "`us_gaap`": it holds only concepts that equal the whole total.
  The FEATURE ticket of each statement checks the other parts against the 2026 calculation tree,
  as `PART_CONCEPTS` does today.
- `AccountsPayableAndAccruedLiabilitiesCurrent` (965) is wider than `AccountsPayable`. It is not
  in the list.
- `DebtCurrent` holds the current finance lease obligations. `LongTermDebt` leaves out the
  noncurrent ones. No US GAAP concept holds current debt without leases. So the two differ in scope, as
  "Decided Points" records. A net debt figure can subtract `FinanceLeaseLiabilityCurrent`.
  On 2026-11-15, 126 of the 368 filers of `DebtCurrent` in the frame `CY2025Q4I` also reported
  `FinanceLeaseLiabilityCurrent`. 121 of them reported a value other than zero (SEC frames API).
- `StockholdersEquity` stays the part of `Equity` and becomes the alias of
  `EquityAttributableToParent`. `NetIncomeLoss` stays the part of `NetIncome` and becomes the alias
  of `NetIncomeAttributableToParent`. A concept in two lists is allowed, as "`us_gaap`" says.
- The rule IDs follow the existing form, for example `us-gaap/alias/accounts-payable@1` and
  `us-gaap/part/treasury-stock@1`.

The count after the change: 39 − 3 + 16 = 52 standard concepts. `CashAndRestrictedCash` makes 53.
Its filers were not counted in the frames API. All 36 fixture 10-Ks of fiscal years 2018 and later
report its alias or its part.

#### Concepts Not Added

These lines are common but stay in an other line. A later round can add each one as a
child, with no change to the groups above. "Lines of Every Template" lists the common lines that get
a concept.

| Line | Concept | Filers | Lands in |
| ---- | ------- | ------ | -------- |
| Common stock at par | `CommonStockValue` | 4,591 | other equity attributable to parent |
| Interest income | `InvestmentIncomeInterest` | 1,612 | other non-operating income |

#### Alias Lists After the Tree

Every alias list and part rule of `mappings.rs` stays. No list moves to another standard concept.
The changes are to comments and to the new lists.

| List | Verdict |
| ---- | ------- |
| `Revenue` | stays. `SalesRevenueGoodsNet` and `SalesRevenueServicesNet` join the parts. Their siblings are their own other parts ([ADR 0049](../docs/adr/0049-concepts-before-2018-and-the-cash-scope.md), Amendments 2 and 4). The concepts of banks, utilities, and producers follow "Revenue of Banks, Utilities, and Producers" |
| `OperatingIncome`, `Assets`, `Liabilities` | stays |
| `OperatingCashFlow`, `InvestingCashFlow`, `FinancingCashFlow` | stays. Each gets a part rule: the `…ContinuingOperations` total is the part, and the `CashProvidedByUsedIn…ActivitiesDiscontinuedOperations` flow is the other part. `NetCashProvidedByUsedInDiscontinuedOperations` is the total of other parts ([ADR 0049](../docs/adr/0049-concepts-before-2018-and-the-cash-scope.md), Amendment 1). If the discontinued flow is not zero, the flow parts decide ([ADR 0182](../docs/adr/0182-a-cash-flow-total-from-its-two-filed-parts.md)) |
| `NetChangeInCash` | `CashAndCashEquivalentsPeriodIncreaseDecrease` and `CashPeriodIncreaseDecrease` join the list with the scope `ExcludesRestrictedCash` |
| `ExchangeRateEffect` | `EffectOfExchangeRateOnCashAndCashEquivalents` joins the list with the scope `ExcludesRestrictedCash`. `EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations` joins the parts with the same scope, and its other part is `EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations` |
| `NetIncome`, `Equity` | stays. The part rule stays. `NetIncomeLoss` and `StockholdersEquity` also start the new lists |
| `CurrentAssets`, `ShortTermInvestments`, `AccountsReceivable`, `Inventory`, `PropertyPlantEquipment`, `Goodwill`, `CurrentLiabilities`, `LongTermDebt`, `RetainedEarnings` | stays |
| `NonCurrentAssets`, `NonCurrentLiabilities` | stays. The comment changes: `core/roll-up/assets@1` and `core/roll-up/liabilities@1` fill most filings, not Tier 4 |
| `CashAndEquivalents` | `CashAndDueFromBanks` joins the parts, before `Cash`. The line total is `CashAndDueFromBanks` + `InterestBearingDepositsInBanks` ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md)) |
| `IntangibleAssets` | The line total is `FiniteLivedIntangibleAssetsNet` + `IndefiniteLivedIntangibleAssetsExcludingGoodwill` ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md)) |
| `DividendsPaid` | `PaymentsOfOrdinaryDividends` joins the parts, before `PaymentsOfDividendsCommonStock`. The line total is `PaymentsOfDividendsCommonStock` + `PaymentsOfDividendsPreferredStockAndPreferenceStock` ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md)) |
| `CostOfRevenue`, `GrossProfit`, `SellingGeneralAdmin`, `ResearchDevelopment` | stays |
| `InterestExpense` | `InterestExpenseOperating` and `InterestExpenseDebt` join the parts, after `InterestExpenseNonoperating` ([ADR 0153](../docs/adr/0153-interest-expense-of-banks-and-insurers.md)) |
| `EarningsPerShareBasic`, `EarningsPerShareDiluted` | stays. The concepts belong to the disclosure `PerShare` |
| `DepreciationAmortization`, `ShareBasedCompensation` | stays |
| `CapitalExpenditures` | `PaymentsToAcquirePropertyPlantAndEquipment` is a line of the line total, not a part (see "Lines of Every Template") |
| `ShareRepurchases` | `TreasuryStockValueAcquiredCostMethod` joins the parts, after `PaymentsForRepurchaseOfCommonStock`, with the scope `CostOfTreasuryShares` ([ADR 0163](../docs/adr/0163-treasury-cost-as-share-repurchases.md)) |
| `OtherComprehensiveIncome`, `ComprehensiveIncome` | stays |

The flag `required` marks the 11 roll-ups of the MVP Decision Spike that map to a standard
concept: `Assets`, `Liabilities`, `Equity`, `LiabilitiesAndEquity`, `Revenue`, `NetIncome`,
`NetIncomeAttributableToParent`, `OperatingCashFlow`, `InvestingCashFlow`, `FinancingCashFlow`, and
`NetChangeInCash`. `OperatingIncome` has no flag: it is no roll-up of the spike. The cash at the
end of the period, `CashAndRestrictedCash`, has no flag, because a period before ASU 2016-18 has no
value for it. `UsGaap::required_concepts`
returns the set, and the completeness check of "5) Validation" reads it
([ADR 0050](../docs/adr/0050-missing-required-finding.md)). The flag does not follow the arrays
`REQUIRED_CONCEPTS` and `OPTIONAL_CONCEPTS`: the parse of the `sec` crate reads
`REQUIRED_CONCEPTS`.

`DueFromBanks` is no alias and no part of `CashAndEquivalents`, because it is a part of
`CashAndDueFromBanks`. `CashAndDueFromBanks` and `InterestBearingDepositsInBanks` are also lines of
the bank template (see "Lines of the Bank"). The concepts of filings before 2018 follow
[ADR 0049](../docs/adr/0049-concepts-before-2018-and-the-cash-scope.md).

**The cash line of the balance sheet.** Some filers report this line with
`CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`, the element of `CashAndRestrictedCash`.
`core::balance_line::add_balance_lines` then gives `CashAndEquivalents` its value, with the scope
`CanIncludeRestrictedCash`. It runs after the proven part and before the line sum, on instants without dimensions that
have no candidate of `CashAndEquivalents`. The calculation linkbase must add the line to `AssetsCurrent` or `Assets`,
and the lines must give the filed total. The same sum holds no other cash line with a value
([ADR 0187](../docs/adr/0187-the-cash-line-of-the-balance-sheet.md)).

A filing that reports an amount of restricted cash other than zero, at any instant and in any dimensions, needs a proof of what the
line holds (Amendment 4 of the same ADR). The first case that holds decides:

| Case | Value |
| ---- | ----- |
| A label of the wider element names cash without restricted cash | The line, with the scope |
| Each label names restricted cash, and the instant has exactly one amount of it. Its element is in `RESTRICTED_CASH_OF_THE_CASH_LINE`, which leaves out noncurrent amounts and elements of filers. No sum adds it to a total other than the wider element or restricted cash | The line less this amount, without the scope |
| The only cash line has another element and is smaller than the wider element. Together with the restricted cash, it gives the wider element | The line, without the scope |

A label with a word for a period, such as `year`, belongs to the cash flow statement and does not count. The same holds for a
label with a month that does not name restricted cash.

If the wider element is no line of the balance sheet, a line with another element can count, for example
`CashCashEquivalentsAndShortTermInvestments` of Target. It must be the only cash line of the sum with a value, and its value
must equal the wider element, with which most filers end the cash flow statement. The tests of the sum stay (Amendment 2 of the
same ADR).

**The cash of groups of entities.** A filer can report `CashAndCashEquivalentsAtCarryingValue` only on the axis
`ConsolidatedEntities`. If no other rule gives `CashAndEquivalents` a value, `core::entity_split::add_split_lines` reads the
members (Amendments 3 and 5 of the same ADR):

| Proof | Value |
| ----- | ----- |
| The members add up to the wider element, and one of them leaves the consolidated funds out | The member without the funds, which is the cash line of the balance sheet. The filer shows the cash of the funds on another line |
| The members add up to the wider element, none of them leaves entities out, and each one is in the list `GROUPS_OF_THE_CASH_LINE` | The sum of the members |
| The member `ParentCompany` equals the wider element, and the filing has no restricted cash with any element or dimension | This amount, if it is not zero |

The sum must fit within the rounding of the values. `ParentCompany` is no part of it. It can need the restricted or segregated
cash of the filing. If it fits without this cash and the filing reports some in any form, a member can hold it, and the value has
the scope `CanIncludeRestrictedCash`. If segregated cash completes the sum and the filing also reports restricted cash, the value
has this scope too. Restricted cash only of the consolidated funds gives the member without them no scope. The linkbase, if the
filing has one, must add `CashAndCashEquivalentsAtCarryingValue` to `AssetsCurrent` or `Assets`, and must not add the wider
element. If no proof holds, the line has no value.

**A cash line next to the cash of the funds.** A filer can show its cash without the consolidated funds in an element of its own. CNO
Financial and AllianceBernstein are examples (Amendment 6 of the same ADR). `core::entity_split` takes this line if all of these hold:

- The name of the line has the word "cash".
- The linkbase adds the line to `AssetsCurrent` or `Assets`, and adds no other cash line to them. A line counts as another one if its
  name has the word "cash", or if it is one of the shares of the cash, for example `FederalFundsSold`. Restricted cash,
  `CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations`, and a line of the funds do not count.
- The cash of the funds completes the line to the wider element, within the rounding. This cash is another line of these totals, or the
  amount of one member of `ConsolidatedEntities`.

The value has the scope `CanIncludeRestrictedCash` in each of these cases:

- The name of the line has restricted cash.
- The filing reports restricted cash in any form other than for a member of the funds.
- The filing reports `CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations` at the same date and without
  dimensions.

**The closing cash of a bank.** A bank can report `CashAndDueFromBanks` and other lines, and no total.
`core::closing_balance::add_closing_balances` compares these lines with the closing cash of the cash flow statement. If
`CashAndDueFromBanks`, alone or with some of the other lines, equals the closing cash exactly, `CashAndEquivalents` gets
this amount. The rule runs before the rule of the cash line. It fills a gap, or replaces a narrow part or a line total, and never a filed
total ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md), Amendment 2).

**The deposits of a bank outside its cash.** The cash of some banks leaves their deposits in banks out. Below the cash, these deposits
would make the row "Other cash" negative. So `core::closing_balance::move_outside_lines` gives them the standard concept
`DepositsOutsideCash`, a line of `Assets`. It needs an exact proof: `CashAndDueFromBanks`, alone or with other lines except the
deposits, equals `CashAndEquivalents`, and no such sum with the deposits does. It runs after the rule of the cash line.
For one date of the series, the newest filing gives the amount of the deposits. They are outside the cash only if the cash that
stands agrees with the cash of a filing with such a proof. So a newer filing that counts the deposits as cash puts them back below it
([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md), Amendment 3).

#### One Amount for Basic and Diluted Earnings per Share

Some filers report one amount for both, but with only one of the two elements. Costamare reports 2.86 USD for 2025 as
`EarningsPerShareBasic`, with the label "Earnings per common share, basic and diluted". `core::shared_amount::add_shared_amounts`
gives this amount to both standard concepts
([ADR 0215](../docs/adr/0215-one-amount-for-basic-and-diluted-earnings-per-share.md)). It runs before the rule of the share
classes, and needs three things:

- A label of the element names both. Only `and`, `&`, `/`, or `and fully` can stand between the words `basic` and `diluted`.
- The filing reports the other amount in no period and for no class of shares. Iridium has such a label, and also files a
  diluted amount. The filing also reports no part that belongs only to the other amount, such as the diluted amount of the
  continuing operations. A part that stands for both amounts does not count.
- The filed amount has no dimension and no conflict.

#### Income per Partnership Unit

A partnership has units in place of shares. Its net income per limited partnership unit is its earnings per share
([ADR 0216](../docs/adr/0216-a-partnership-unit-stands-for-a-share.md)). The elements for units come last in the alias lists, so an
element for shares goes first. A label that names both amounts works as for shares. A class of units counts by the rule of the next
section.

#### Earnings per Share From Two Parts

Some filers report the earnings per share only in two parts: one for the continuing and one for the discontinued operations.
`core::per_share_sum::add_per_share_sums` adds them if the filing proves the sum
([ADR 0222](../docs/adr/0222-earnings-per-share-from-two-proven-parts.md)). agilon health is an example. Two tests must hold, within
the rounding of the values:

- The sum times the average number of shares gives the income after preferred dividends. If the filing does not report this income
  for the period, the net income counts. The continuing part alone must not be nearer to this income than the sum. So the rule does not
  count a part twice if the continuing part already is the whole.
- The discontinued part times the same number gives the income of the discontinued operations.

The rounding of an amount per share is at most one cent. If the filer calls an amount exact, its last digit gives the rounding. A filed
total always stays. The rule runs before the one of the share classes. The rules come from the trait `PerShareSumRules`. A registry without
them gives no such value.

#### Earnings per Share of a Share Class

Some filers report the earnings per share only per class: on the axis `ClassOfStock`, or for a partnership on
`LimitedPartnersCapitalAccountByClass` or `PartnerCapitalComponents`. If no other rule gives a value for the period,
`core::per_share_class::add_class_values` takes one
([ADR 0204](../docs/adr/0204-earnings-per-share-of-a-share-class.md)):

| Classes with a value | Value |
| -------------------- | ----- |
| Two or more, all equal | This value |
| Only one: the common stock, or a name with class A or `UnitsCommon` | The value of this class |
| The common stock and others | The common stock |
| `CommonClassA` and one other class, whose name does not hold class A | `CommonClassA` |
| Any other set, if the shares of exactly one class A divide the whole income | This class A |
| Any other set | None |

- The common stock is the member `CommonStock`. `CommonClassUndefined`, `CommonUnits`, or `LimitedPartner` stands for it if no
  class is a class A and no second one of the three has a value.
- A depositary share can stand for several shares. So it is never the main class, unless all classes are equal.
- To test a class, multiply its value by its average number of shares. If this gives the net income of the company in the same
  currency, within the rounding, its shares divide the whole income. The number of shares then counts every other class as
  shares of this one. Visa is an example.
  If the products of all classes add up to the income, they split it, and no class counts.
- If a filing uses two of the axes, the first one with a class counts.
- Preferred stock and warrants do not count as a class.
- If the values differ, the main class must have a value other than zero.
- If the values differ, or the filing reports one class, no class can have redeemable shares. The classes of a blank
  check company are an example of redeemable shares.
- A conflict on one class, or on the value of the whole company, gives no value.
- The value has the scope `PerShareClass`, so it gives way to a value for the whole company from an older filing.
- The rules come from the trait `PerShareClassRules`. A registry without them gives no such value.

#### Earnings per Share in Cents

Some filers print the earnings per share in cents and report the printed number with the unit dollars per share. Wise reports 48.92
USD per share for the year to March 2026 (0001193125-26-282911). `core::cents_per_share::convert_cents` divides such an amount by 100
([ADR 0223](../docs/adr/0223-the-income-proves-an-amount-per-share-in-cents.md)). It runs after the rule of the share classes, and
needs five things:

- One hundredth of the amount, times the average number of shares, gives an income of the same period and currency. The gap is at most
  the rounding of the income plus half a cent per share. The net income of the parent and the income available to common
  shareholders count. The basic amount needs the basic shares, and the diluted amount needs the diluted ones.
- The amount itself, times the shares, gives no such income. PAVmed reports a correct loss of 4.42 USD per share, and one hundredth of
  it fits its net income by chance.
- The filed amount is at least 1, because half a cent per share proves nothing about less than one cent.
- None of these incomes and numbers of shares has a conflict in the period.
- The amount is no amount of a class of shares.

One filed amount has one scale. If the basic and the diluted amount come from the same fact, the proof for one of them holds for both.
If the test of one of them fails or meets a conflict, both stay as filed. A sum of two parts stays as it is, because the income already
proves it.

#### Revenue of Banks, Utilities, and Producers

> **Status:** decided in [ADR 0056](../docs/adr/0056-revenue-of-banks-utilities-and-producers.md).
> The code applies every rule of this section.

Some filers report their own revenue lines and no concept of the alias list or the parts. The
`Revenue` of each kind of filer comes from one rule:

| Filer | Concepts | Rule | Confidence |
| ----- | -------- | ---- | ---------- |
| Bank with a total | `Revenues`, then `RevenuesNetOfInterestExpense` | `us-gaap/alias/revenue@1` | `Exact`, or `Synonym` for `RevenuesNetOfInterestExpense` |
| Bank with no total | `InterestIncomeExpenseNet` + `NoninterestIncome` | `us-gaap/total/revenue@1`, the line total | `Computed` |
| Utility with a total | `RegulatedAndUnregulatedOperatingRevenue` | `us-gaap/alias/revenue@1` | `Synonym` |
| Utility before 2018 | `UtilityRevenue`, then `ElectricUtilityRevenue` | `us-gaap/part/revenue@2` | `Synonym` |
| Oil and gas producer before 2018 | `OilAndGasRevenue` | `us-gaap/part/revenue@2` | `Synonym` |
| Regulated utility whose calculation proves its regulated revenue | `RegulatedOperatingRevenue` | `us-gaap/proven-part/revenue@2` | `Synonym` |
| Filer whose calculation proves a part | The proven part | `us-gaap/proven-part/revenue@2` | `Synonym` |

- The `Revenue` of a bank is its net revenue: net interest income plus noninterest income, before
  the provision for credit losses.
- **Line total.** The rule runs only if no alias and no part gives a value in the period and set of
  dimensions. Each line must have a value in the same period, unit, and dimensions. The value is
  the sum of the lines,
  and `inputs` holds the value key of each line. The line total of `Revenue` has no blocking
  lines. A conflict on a line blocks the candidate, as a conflict on a part does.
- `InterestRevenueExpenseNet` is not a line: it also holds the interest outside operations.
- The line total needs both lines. Commercial filers report `InterestIncomeExpenseNet` outside
  revenue. In the fixtures, only banks report `NoninterestIncome`. A non-bank filer that reports
  both lines gets their sum as `Revenue`, with no finding.
- The line total runs with the parts, on each set of dimensions, so a bank segment gets a
  `Computed` value (see "Resolution of a Segment Value").
- `core/period/q4-from-fy@2` can subtract the nine months of `RevenuesNetOfInterestExpense` from a
  `Revenues` of the year, as for `JPMorgan Chase` 2025. The fourth quarter is right only if the
  `Revenues` of the year is net revenue. The rule never subtracts a line total from a `Revenues`
  (see "Weaker Value of a Newer Filing").
- **Total of a utility.** `RegulatedAndUnregulatedOperatingRevenue` is the last concept of the alias
  list. It is the whole operating revenue. It includes revenue outside contracts, such as leases and derivatives,
  which a contract revenue part leaves out. `Revenues` goes first, because Alliant Energy and Portland
  General Electric report the element for one line of their revenue
  ([ADR 0056](../docs/adr/0056-revenue-of-banks-utilities-and-producers.md), Amendment 4).
- **Proven part.** A filer can report its total under a part, such as the contract revenue, and name another
  revenue inside it in a note. The part rule then gives no value. `core::proven_part::add_proven_parts` runs after
  `resolve_aliases` and before the line sum, on durations without dimensions. It fills a period that has no candidate of
  `Revenue`. A part is proven if one role of the calculation linkbase holds a chain of sums from it to a concept of
  `OperatingIncome`. In each sum of the chain, the part or the sum below has the weight 1. Each other line
  with a weight above zero has no value or the value zero, and no conflict. The exceptions
  are a gain and other operating income in the sum of the operating income. The name of a gain holds the word `Gain`. The
  name of other operating income starts with `OtherOperatingIncomeExpense`. Neither name holds the word `Revenue`. The line stands
  after a cost line with a value other than zero, in the order of the linkbase. The lines also give the filed value of the
  sum, within the rounding. A filing without a calculation linkbase gives no proven part
  ([ADR 0183](../docs/adr/0183-a-calculation-proves-a-revenue-part.md), with Amendments 3 and 5).
- **Stray total.** A filer can report `Revenues` for an amount that is not the revenue of its income statement. Burlington
  Northern Santa Fe reports 105 million USD for 2025 as a side amount. Its revenue is 23,421 million. A proven part replaces
  the filed total of the period if both values differ by more than the rounding, and if the calculation uses no filed
  total of the period. It uses a total in two cases. The total passes the test of the proven part, and the chain ends at
  the operating income or at the pretax income. Or sums add a total other than zero to one of these incomes with the
  weight 1, directly or through subtotals. They can add other lines, and they can fail to add up. A chain through the
  proven part does not count, and a sum of an income with another income as a line does not count. If the calculation proves no part, the
  filed total stays. If one filing proves the part and another one does not, a fourth quarter can subtract two different
  revenues
  ([ADR 0188](../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 1).
- **Smaller part.** The part rule can take a line that is only one part of the revenue. NiSource reports a contract revenue of
  6,522.8 million USD for 2025. Its calculation adds other revenue of 119.4 million, and the result is `RegulatedOperatingRevenue`.
  A proven part replaces the value of the part rule if one sum adds that line to it with the weight 1. No line of the sum with a
  value has a weight below zero, and the lines give the proven part. A line can have a negative value, so the proven part
  can also be lower. The proven part is an element of the lists, so a total of
  the filer with other income does not count
  ([ADR 0188](../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 2).
- **Zero revenue.** A filer can report `Revenues` of zero next to the revenue of its income statement. Eaton reports zero
  and `SalesRevenueNet` of 20,855 million USD for 2015. `core::zero_revenue::replace_zero_revenues` runs after the proven
  part, on durations without dimensions. A concept of the alias list, or a part, takes the place of the zero if the
  calculation adds it to a result with the weight 1. A result is the gross profit, the operating income, or the pretax
  income. The line must be the only revenue with a value that the calculation adds to a result, and each role of the
  linkbase must agree. No other concept of the revenue can stand on the way, because the line is then only one line of that
  revenue. A part must also be the only addition in each sum, apart from gains and other operating income after the costs.
  The sums do not have to add up. If no line passes, the zero stays. Logiq shows a revenue of zero in its income statement, and the revenue of the
  business that it sold only in a note
  ([ADR 0196](../docs/adr/0196-a-filed-revenue-of-zero-gives-way.md)).
- **Part that counts only with the proof.** `RegulatedOperatingRevenue` is in `PartAliases::parts_only_proven`. The part
  rule never picks it, because a utility with other businesses reports it for one of them
  ([ADR 0183](../docs/adr/0183-a-calculation-proves-a-revenue-part.md), Amendment 3).
- The new parts follow the existing parts, in the order `UtilityRevenue`,
  `ElectricUtilityRevenue`, `OilAndGasRevenue`.
- **Own other parts.** The own other parts of each new part are its siblings, and the siblings of
  each concept between it and `Revenues`, in the role `StatementOfIncome` of the trees of 2011 to
  2017. `FranchiseRevenue` is a sibling in 2011 and 2012 only. Of the siblings of
  `ElectricUtilityRevenue`, only `GasDomesticRegulatedRevenue` exists. It is an own other part of
  `ElectricUtilityRevenue`. Left out, because filers also report them outside revenue or as a
  subset of revenue: `OtherIncome`, `OtherOperatingIncome`, `RealizedInvestmentGainsLosses`,
  `RevenueFromRelatedParties`, `ShippingAndHandlingRevenue`, and
  `PhaseInPlanAmountOfCapitalizedCostsRecovered`.
- Each concept below another new part is also an own other part: the 16 concepts below
  `OilAndGasRevenue` for the two utility parts, and the 10 concepts below `UtilityRevenue` for
  `OilAndGasRevenue` ([ADR 0056](../docs/adr/0056-revenue-of-banks-utilities-and-producers.md),
  Amendment 1). So a utility line next to an oil and gas line gives no `Revenue`.
- `SalesRevenueGoodsNet` and `SalesRevenueServicesNet` share one list of own other parts: their
  siblings, the siblings of `SalesRevenueNet`, and the concepts below `UtilityRevenue` and
  `OilAndGasRevenue` ([ADR 0049](../docs/adr/0049-concepts-before-2018-and-the-cash-scope.md),
  Amendment 4). So a goods or services line next to a new part, or next to a third line such as
  `OtherSalesRevenueNet`, gives no `Revenue`.
- `ExplorationAndProductionRevenue` is no part. It sits below `OilAndGasRevenue`.
- **Known gap.** A filer that reports a sibling for the year only, and a new part for each
  quarter, gets the part as the `Revenue` of each quarter, with no finding. APA 2013 reports
  `OtherSalesRevenueNet` for the year and `OilAndGasRevenue` for each quarter, so each quarter of
  2013 gets `OilAndGasRevenue`, and the year stays open.
- No value of these rules carries a scope.
- `NoninterestIncome` stays an other part of `Revenue`. It blocks a contract revenue part of a bank,
  because that part covers noninterest income only. The line total then gives the value.
- Revenue that a filer reports only with its own concepts, such as APA 2025 and KKR 2013, stays
  open.

The fixture 10-Ks show the rules (values in million USD, annual, without dimensions):

| Filing | `Revenue` | Source |
| ------ | --------- | ------ |
| Regions Financial 2013 | 5,281 | 3,262 + 2,019, line total |
| Regions Financial 2021 | 6,438 | 3,914 + 2,524, line total |
| Regions Financial 2025 | 7,526 | 4,991 + 2,535, line total |
| JPMorgan Chase 2025 | 182,447 | `Revenues`. Net interest income + noninterest income gives the same value |
| Evergy 2013 | 2,446.3 | `ElectricUtilityRevenue`, part rule |
| APA 2013 | open | `OtherSalesRevenueNet` blocks `OilAndGasRevenue` |

#### Names in Silver

The `concept` column of `standardized_facts` stores the variant name, such as `NetIncome`, not the
label of `Display`. `Concept::name()` gives this name, and `FromStr` on `CanonicalElementKind`
parses it.

- The name of a concept is its variant name, so a stored row keeps its key.
- The 16 new concepts add new names. Their name is their variant name.
- A placement is not part of the name. Silver stores no placement and no group.
- Other lines and statements have no name in silver. They are not stored.
- The derived values of `core/roll-up/<group>@1` are rows of `standardized_facts`, with
  confidence `Derived` and the rule ID in `rule`.
- `RollUpMismatch` and `NegativeOther` are new values of `findings.kind`. For a group,
  `concepts` holds the parent first, then the start of a step, then the other members in the order
  of the tables of "Roll-Up Tree". It holds only the members with a value. `reason` holds the name of the group, such as `liabilities`. For the balance sheet identity, `concepts` holds `Assets`, then
  `LiabilitiesAndEquity`, and `reason` holds `balance-sheet`. For a template check, `concepts` holds the terms, then the whole,
  and `reason` holds the name of the check, such as `insurer-claims`. `confidence` holds the weakest
  confidence of the inputs of the check (see "Layer 3").
- `scope` is a nullable column of `standardized_facts`. It holds `ExcludesRestrictedCash`,
  `IncludesFinanceLeases`, `CostOfTreasuryShares`, `IncludesUnpaidClaims`, `CanIncludeRestrictedCash`, `PerShareClass`, or null for
  the full scope of the concept.
- `MixedScopes` is a value of `findings.kind`. `concepts` holds the members of
  `net-change-in-cash` with a value, in the order of `RollUpMismatch`. Only `NetChangeInCash` and
  `ExchangeRateEffect` of this group carry a scope. `reason` holds
  `net-change-in-cash`.
- `MixedStarts` is a value of `findings.kind`. `concepts` holds the members of the group with a
  value, each once, in the order of `RollUpMismatch`. The members that stand for a start with no value take
  the place of the start, in the order of their own table. `periods` holds the period end and length of the slot.
  `reason` holds the name of the group, such as `operating-cash-flow`
  ([ADR 0025](../docs/adr/0025-exact-start-splits-copies.md)).
- `RollForwardMismatch` is a value of `findings.kind`. `concepts` holds the balance concept, such
  as `CashAndRestrictedCash`, then `NetChangeInCash`. `periods` holds the period end and length of
  the change. The opening balance sits at the day before the exact start of the change in
  `standardized_facts`. `reason` holds the name of the roll forward, `cash`. `confidence` holds the weakest
  confidence of the three inputs
  ([ADR 0052](../docs/adr/0052-change-in-cash-against-two-balances.md)).
- `MissingRequired` is a value of `findings.kind`. `concepts` holds the required concept. `periods`
  holds the period of report with `quarters` 0. `filing_id` holds the filing, and `reason` holds
  `Conflict`, `Untagged`, or null ([ADR 0050](../docs/adr/0050-missing-required-finding.md)).

#### Worked Example

The 10-Q fixture `0001628280-26-068246`, as-is values with no dimensions, in millions of USD.

Balance sheet on 2026-09-30:

| Line | Value | Source |
| ---- | ----- | ------ |
| Assets | 7,216 | `Assets` |
| Current assets | 1,846 | `AssetsCurrent` |
| Cash and equivalents | 388 | `Cash`, part rule |
| Other current assets | 1,458 | other line: receivables of 1,262 and prepaid expenses of 196 |
| Non-current assets | 5,370 | `core/roll-up/assets@1` |
| Goodwill | 602 | `Goodwill` |
| Operating lease assets | 1,822 | `OperatingLeaseRightOfUseAsset` |
| Other non-current assets | 2,946 | other line |
| Liabilities and equity | 7,216 | `LiabilitiesAndStockholdersEquity` |
| Liabilities | 7,468 | `core/roll-up/liabilities-and-equity@1`. The filing reports no total |
| Current liabilities | 1,136 | `LiabilitiesCurrent` |
| Accounts payable | 210 | `AccountsPayableCurrent` |
| Short-term debt | 45 | `LongTermDebtAndCapitalLeaseObligationsCurrent`, part rule |
| Accrued liabilities | 414 | `AccruedLiabilitiesCurrent` |
| Operating lease liabilities (current) | 162 | `OperatingLeaseLiabilityCurrent` |
| Other current liabilities | 305 | other line: employee liabilities |
| Non-current liabilities | 6,332 | `LiabilitiesNoncurrent` |
| Operating lease liabilities (non-current) | 1,679 | `OperatingLeaseLiabilityNoncurrent` |
| Deferred tax liabilities | 209 | `DeferredIncomeTaxLiabilitiesNet` |
| Other non-current liabilities | 4,444 | other line: mostly long-term debt with finance leases |
| Equity | −252 | `StockholdersEquity`, part rule |
| Equity attributable to parent | −252 | `StockholdersEquity` |
| Retained earnings | −280 | `RetainedEarningsAccumulatedDeficit` |
| Additional paid-in capital | 19 | `AdditionalPaidInCapitalCommonStock`, part rule |
| Accumulated OCI | −6 | `AccumulatedOtherComprehensiveIncomeLossNetOfTax` |
| Other equity attributable to parent | 15 | other line: `CommonStockValue` of 15 |

The derived `Liabilities` of 7,468 equals `LiabilitiesCurrent` + `LiabilitiesNoncurrent`, so the
group `liabilities` holds. `LongTermDebt` has no value: the filing reports `LongTermDebt`, which
also holds the current maturities, and that concept is not in the list.

Cash flow statement, the four-month copy that ends on 2026-09-30 (`qtrs` 1, `durp` −0.326). The
filing reports its cash flow lines only for this period:

| Line | Value | Source |
| ---- | ----- | ------ |
| Net income | 230 | `NetIncomeLoss`, part rule |
| Depreciation and amortization | 152 | `DepreciationDepletionAndAmortization` |
| Share-based compensation | 16 | `ShareBasedCompensation` |
| Other operating cash flow | −8 | other line |
| Operating cash flow | 390 | `NetCashProvidedByUsedInOperatingActivities` |
| Capital expenditures | 151 | `PaymentsToAcquireProductiveAssets`, weight −1 |
| Other investing cash flow | 13 | other line: proceeds from the sale of equipment |
| Investing cash flow | −138 | |
| Stock issued | 1 | `ProceedsFromIssuanceOfCommonStock` |
| Other financing cash flow | −115 | other line |
| Financing cash flow | −114 | |
| Exchange rate effect | −1 | |
| Net change in cash | 137 | 390 − 138 − 114 − 1. The closed group holds |

Net income and D&A have a three-month and a four-month fact under one value key. The exact start
tells them apart, so dedup takes the three-month fact (see "Dedup Rules"). The cash flow lines
have only the four-month fact, so the series stores them under `quarters` 1. The example takes
every line from the four-month fact to show the arithmetic only. In the series,
`operating-cash-flow` mixes the three-month net income with four-month lines, so that group
reports `MixedStarts`, and the statement shows no other operating cash flow. `net-change-in-cash` holds only four-month values and keeps
its check.

The four-month period starts on 2026-06-01, so the cash roll forward reads `CashAndRestrictedCash`
on 2026-05-31 and on 2026-09-30. The filing reports 251 and 388, from the alias
`CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations`.
251 + 137 = 388, so the check holds.

#### Decided Points

The owner decided these on 2026-11-14.

1. **No standard concept holds expenses, gains, or losses.** The MVP freezes the top lines of the
   trees. No US GAAP concept holds these totals, no rule fills them, and silver holds no row of
   them. A concept with no placement sits outside the hierarchy (ADR 0011).
2. **`ShortTermDebt` holds current finance leases**, through `DebtCurrent`. `LongTermDebt` leaves
   them out. The part rule alone gives most filers no value. Widening `LongTermDebt` instead
   reverses the decision to drop wider aliases.
3. **The tolerance base is the largest absolute value in the group**, not the parent. In a step, the
   parent can be near zero while its members are large.
4. **Layer 3 checks the cascade and the cash flow, with the exchange rate effect.** No standard
   concept holds expenses, gains, or losses, so no check names them. The cash flow check matches
   the `accounting` skill.

### Debt Maturities

The disclosure `DebtMaturities` holds the maturity ladder. The ladder is the principal of
long-term debt that falls due in each of the next five fiscal years and after them. The
disclosure also holds the total long-term debt that the check compares the ladder with.
[ADR 0027](../docs/adr/0027-debt-maturity-buckets-as-concepts.md) records the form of the values.
[ADR 0028](../docs/adr/0028-debt-maturity-check-tolerance.md) records the tolerance of the check.

#### Concepts of the Ladder

`DebtMaturityConcept` holds seven concepts. The filer count is the number of filers with a value
of the first concept in the frame `CY2024Q4I`, without dimensions (SEC frames API, read on
2026-11-15). For a bucket, it counts only a value from an annual report at its period of report.
The SEC submissions API gives the form and the report date of the accession of each value.

| Concept | Role | Alias list | Filers |
| ------- | ----- | ---------- | ------ |
| `LongTermDebtIncludingCurrentMaturities` | total | `LongTermDebt`, `LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities` | 2,219 |
| `DebtDueInYearOne` | part | `LongTermDebtMaturitiesRepaymentsOfPrincipalInNextTwelveMonths`, `LongTermDebtMaturitiesRepaymentsOfPrincipalInNextRollingTwelveMonths` | 1,487 |
| `DebtDueInYearTwo` | part | `LongTermDebtMaturitiesRepaymentsOfPrincipalInYearTwo`, `LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwo` | 1,495 |
| `DebtDueInYearThree` | part | `LongTermDebtMaturitiesRepaymentsOfPrincipalInYearThree`, `LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearThree` | 1,434 |
| `DebtDueInYearFour` | part | `LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFour`, `LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFour` | 1,330 |
| `DebtDueInYearFive` | part | `LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFive`, `LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearFive` | 1,188 |
| `DebtDueAfterYearFive` | part | `LongTermDebtMaturitiesRepaymentsOfPrincipalAfterYearFive`, `LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingAfterYearFive` | 973 |

- The 2026 calculation tree makes `us-gaap:LongTermDebt` the parent of the six buckets
  (`us-gaap-stm-sfp-dbo1-cal-2026.xml`). The years two to five sit below the subtotals
  `LongTermDebtMaturingInYearsTwoAndThree` and `LongTermDebtMaturingInYearsFourAndFive`.
- `us-gaap:LongTermDebt` holds the current maturities. The balance sheet concept `LongTermDebt`
  leaves them out, because its alias is `LongTermDebtNoncurrent`. So the total of the ladder is a
  concept of its own.
- `LongTermDebtAndCapitalLeaseObligationsIncludingCurrentMaturities` also holds finance leases. It is the
  last alias, and its value carries the scope `IncludesFinanceLeases`. So `LongTermDebt` wins if a
  filing reports both ([ADR 0157](../docs/adr/0157-debt-with-finance-leases-as-a-scope.md)).
- `DebtInstrumentCarryingAmount`, the principal, is in no list and no part. It differs from
  `LongTermDebt` in most filings that report both
  ([ADR 0157](../docs/adr/0157-debt-with-finance-leases-as-a-scope.md)).
- A rolling bucket counts from the balance sheet date. A bucket without "rolling" counts in fiscal
  years. At a fiscal year end, the two are the same amount, so the rolling concept is the second
  alias. The rolling aliases add 52 filers that tag no bucket without "rolling".
- These concepts are in no list, and they stay as-is facts:
  - `LongTermDebtMaturingInYearsTwoAndThree` (14 filers), `LongTermDebtMaturingInYearsFourAndFive`
    (13), and `LongTermDebtMaturitiesRepaymentsOfPrincipalInRollingYearTwoAndThree` (3). Each
    covers two buckets.
  - The ladder of `LongTermDebtAndCapitalLeaseObligations`, such as
    `LongTermDebtAndCapitalLeaseObligationsRepaymentsOfPrincipalInNextTwelveMonths` (17). It holds
    finance leases.
  - `LongTermDebtMaturitiesRepaymentsOfPrincipalRemainderOfFiscalYear` (86). Only an interim
    report has it.
- The rule IDs follow the existing form, for example `us-gaap/alias/debt-due-in-year-one@1`.
- With the ladder, `CanonicalElementKind` holds 59 standard concepts.

#### Period of a Bucket

Each value is an instant at the fiscal year end. The bucket is part of the concept, not a future
period. So `DebtDueInYearTwo` of the 10-K for 2024 is a row of `standardized_facts` with
`period_end` 2024-12-31 and `quarters` 0.

- The standardize filing step gives a candidate of a bucket only for an instant that is the
  period of report of a filing with the fiscal period `FY`. An interim ladder stays an as-is fact.
  In an interim report, a bucket without "rolling" counts from the fiscal year end, and a rolling
  bucket counts from the balance sheet date. So the two hold different amounts there.
- A filter after `resolve_aliases` drops the other candidates of a bucket. It reads the `Filing`
  and the trait `Timed`. `resolve_aliases` and the `Taxonomy` trait do not change. The filter is
  `keep_by_cadence` in `core/cadence_filter.rs`. An instant within 7 days of the period of report
  counts, because the Notes data set rounds the period of report to the month end. If a filing
  has no period of report or no fiscal period, the filter drops its bucket candidates. The Company
  Facts adapter gives no period of report, so the filter drops the bucket candidates of its
  filings.
- The total `LongTermDebtIncludingCurrentMaturities` is a balance sheet value. It gets a candidate
  at every balance sheet date, as `LongTermDebt` does.
- Each annual report gives a new ladder. The series of `DebtDueInYearOne` shows, for each year,
  the debt due in the next year.
- The gap check expects only fiscal year ends on the timeline of a bucket. Otherwise every 10-Q
  filer gets three `Gap` findings for each bucket and year. The timeline of the total expects
  every period.
- The instant is the balance sheet date, so "Suspicious Periods" never flags a bucket. The ends
  10 to 100 years away belong to the facts of single notes, such as `DebtInstrumentMaturityDate`.
  These stay as-is facts.

#### Not Reported Against Zero

- A bucket that the filer tags with zero is a row with the value 0. The annual ladders of the
  frame `CY2024Q4I` hold 1,082 bucket values of zero.
- A bucket that the filer does not tag has no row. Silver never writes a zero for it, and no rule
  derives it.
- A reader shows a bucket with no row as "not reported in machine-readable form". It never shows
  zero for it. A missing row can mean no debt, or a schedule that the filer did not tag. Silver
  cannot tell the two apart.

#### Sum Check

`core/sum/debt-maturities@1` compares the sum of the six buckets with
`LongTermDebtIncludingCurrentMaturities`.

- The check runs only if all seven concepts have a value at the instant. A missing bucket is not
  reported, so it never counts as zero.
- A total with a scope gets no check. The buckets hold no finance leases, so the two differ by the
  leases.
- The tolerance is ±5% of the largest absolute value in the group (ADR 0028). The buckets hold
  principal. The total holds the carrying amount, net of discounts, premiums, and issuance costs.
- All seven values must have the same unit. Otherwise the check does not run.
- A failure is a `SumMismatch` finding. `concepts` holds the total first, then the buckets in
  the order of the table. `periods` holds the instant. `reason` holds the `SUM_NAME` of the sum,
  here `debt-maturities`.
  `confidence` holds the weakest confidence of the inputs.
- The check derives no value, and the ladder has no other line. The gap between principal and
  carrying amount is no line that the filer presents.
- `check_sums` in `core/sum_check.rs` runs the check on the series of one entity, next to
  `check_roll_ups`. It reads the role, the name, and the tolerance from the trait `Summed`. It
  holds nothing that belongs to the ladder alone. `check_all_sums` calls it (see "The Traits
  `Summed` and `Timed`"). `sum_rule` gives the rule ID `core/sum/<SUM_NAME>@1`.

Measured on 2026-11-15 in the frame `CY2024Q4I`, without dimensions, on annual ladders only. A
bucket value counts if its accession is a 10-K, 10-KT, 20-F, or 40-F, or an amendment of one, and
the report date equals the instant. This drops 678 values of interim reports. The bucket concept
is the first alias, or the rolling alias if the filer tags only that. 1,634 filers tag a bucket.
1,252 of them also tag `LongTermDebt` at the same instant.

| Group | Base | Filers | Findings at ±0.1% | At ±1% | At ±5% |
| ----- | ---- | ------ | ----------------- | ------ | ------ |
| All six buckets | `LongTermDebt` | 723 | 446 (62%) | 230 (32%) | 65 (9%) |
| Any bucket, a missing bucket as zero | `LongTermDebt` | 1,252 | 772 (62%) | 494 (39%) | 223 (18%) |

The base `LongTermDebt` fits the ladder best. For the 1,161 filers with the years one to five, the
sum agrees within 0.1% with these bases:

| Base | Filers with the base | Within 0.1% |
| ---- | -------------------- | ----------- |
| `LongTermDebt` | 874 | 329 |
| `LongTermDebt` + `FinanceLeaseLiability` | 376 | 37 |
| `LongTermDebtNoncurrent` + `LongTermDebtCurrent` | 544 | 78 |
| `LongTermDebtNoncurrent` | 647 | 12 |

Of the 545 filers outside 0.1% of `LongTermDebt`, 276 tag a net discount or issuance cost. Adding
it brings 136 of them within 0.1%.

#### The Traits `Summed` and `Timed`

```rust
/// The role of a concept in the sum of its disclosure.
#[non_exhaustive]
pub enum SumRole {
    /// The total that the parts add up to.
    Total,
    /// A part of the total.
    Part,
}

/// A concept of a disclosure whose values add up to a total of the same disclosure.
pub trait Summed: Concept {
    /// The name of the sum, such as `debt-maturities`: the `reason` of its finding.
    const SUM_NAME: &'static str;
    /// The tolerance of the check in basis points of the largest absolute value in the group.
    const TOLERANCE_BASIS_POINTS: u32;
    /// Returns whether the concept is the total or a part.
    fn role(self) -> SumRole;
}

/// The dates at which a concept has values.
#[non_exhaustive]
pub enum Cadence {
    /// Every period that the entity reports.
    EveryPeriod,
    /// Only the fiscal year ends.
    FiscalYearEnd,
    /// Any period, and no period is expected. A period without a value is no gap.
    WhenFiled,
}

/// A concept whose enum gives the cadence of each variant.
pub trait Timed: Concept {
    /// Returns the dates at which the concept has values.
    fn cadence(self) -> Cadence;
}
```

- `DebtMaturityConcept` implements `Concept`, `Summed`, and `Timed`. `SUM_NAME` is
  `debt-maturities`, and `TOLERANCE_BASIS_POINTS` is 500. The six buckets have the cadence
  `FiscalYearEnd`, and the total has `EveryPeriod`. `PerShareConcept` implements `Concept` only.
- The middle macro registers the traits of each innermost enum, as in
  `DebtMaturities(DebtMaturityConcept): Summed + Timed`. From this list it generates
  `CanonicalElementKind::cadence`, which gives `EveryPeriod` for an enum without `Timed`. It also
  generates `check_all_sums`, which calls `check_sums` once for each enum with `Summed`. The helper
  macro `sum_check_of!` reads the trait list of one entry, as `cadence_of!` does for `Timed`.
  `check_all_sums` lives in `core::elements`, and `core::sum_check` re-exports it.
- The filter after `resolve_aliases` and the gap check call `CanonicalElementKind::cadence`. The
  series step calls `check_all_sums`. A second disclosure with a sum, such as lease maturities,
  adds its enum, its impls, and its macro entry. None of the three callers changes.
- A test in each module with `impl Timed` walks `ALL` and compares
  `c.element().cadence()` with `c.cadence()`. A test in each module with
  `impl Summed` shows that `check_all_sums` gives a `SumMismatch` for a sum that does not add up.
  So a missing macro entry fails a test.
- `SumMismatch` is the finding of every sum. Its `reason` holds the `SUM_NAME`, so a reader
  filters on the kind and the reason.
- `Summed` and `Timed` are subtraits of `Concept`, because every such concept also has a name and
  a label. `Timed` is not a subtrait of `Summed`, because a concept can have a cadence without a
  sum.
- `Summed` is not `Placed`. A group of the roll-up tree has a tolerance of ±0.1%, an other line,
  and Tier 3 derivation. The ladder has none of these.

#### Other Financing Values

Financing data, as this section uses the term, is the ladder, the notes, the average interest
rates, share classes, buybacks, and dividends. No type of the crate groups them. The MVP holds
these in the standardized layer:

| Value | In the MVP | Why |
| ----- | ---------- | --- |
| Maturity ladder | yes, `DebtMaturities` | 1,634 filers with an annual ladder in `CY2024Q4I` |
| Buybacks | yes, `ShareRepurchases` of the cash flow statement. If the filing reports no cash paid, the cost of the treasury shares | |
| Dividends paid | yes, `DividendsPaid` of the cash flow statement | |
| Average interest rates | no, as-is facts | `LongtermDebtWeightedAverageInterestRate` has 87 filers and `ShortTermDebtWeightedAverageInterestRate` 187, of 2,219 filers of `LongTermDebt` |
| Dividends per share declared | no, as-is facts | `CommonStockDividendsPerShareDeclared` has 1,245 filers in `CY2024`. A later round can add it to `PerShare` |
| Notes, with amount and coupon | no, as-is facts | Each note is a member of `DebtInstrumentAxis` that the company defines. `DebtInstrumentAxis` is no segment axis (see "Segment Values") |
| Share classes | no, as-is facts | Each class is a member of `StatementClassOfStockAxis` |

The as-is layer keeps every value of the table. A view can show the as-is values per company.

#### Fit With the Segments Design

- The ladder has no dimensions. A ladder per legal entity, such as a bank that splits its debt
  between the parent and its subsidiaries, stays as-is.
- A fact on `DebtInstrumentAxis` is no segment fact (see "Segment Values"). So the notes per
  company stay as-is facts in the MVP.
- A later design for values per note adds its own trait next to `SegmentAxes`, as "Segment Values"
  says. The ladder concepts and `Summed` do not change for it.

#### Other Taxonomies

- The seven concepts belong to `CanonicalElementKind`, not to US GAAP. A plug-in maps its own
  concepts to them through `Taxonomy::aliases()`. `Summed`, `Timed`, the filter, and the sum check
  then apply with no new code. The filter reads the fiscal period of `Filing`, which every adapter
  fills.
- A plug-in maps a concept to a bucket only if the concept holds the principal of long-term debt
  due in that span. Otherwise the concept stays an as-is fact (see "Standard Concept Set").
- The 5% tolerance rests on US GAAP filings only (ADR 0028). A plug-in maps no ladder alias until
  its design measures its own filings against this tolerance.

### Total Debt

> **Status:** designed, not built. [ADR 0150](../docs/adr/0150-total-debt-as-its-own-concept.md)
> records why the concept exists.

`TotalDebt` is the short-term and long-term debt of a company in one figure. It is the one concept of
`DebtConcept`, a disclosure in `elements/disclosure/debt.rs` with the variant `Debt(DebtConcept)`.

| Order | Alias | Scope |
| ----- | ----- | ----- |
| 1 | `DebtLongtermAndShorttermCombinedAmount` | None |
| 2 | `DebtAndCapitalLeaseObligations` | `IncludesFinanceLeases` |

- The rule ID is `us-gaap/alias/total-debt@1`. The concept has no part and no line total.
- It is an instant in one currency. It is not required, and it has no sum.
- It implements `Concept` and `Timed`, with the cadence `WhenFiled`. A filer can report it only in the
  annual report, so the gap check expects no period.
- A segment value can carry it, unlike every other disclosure concept (see "Concepts a Segment Can
  Carry").
- It differs from `LongTermDebtIncludingCurrentMaturities`, which leaves out short-term borrowings.
- No rule adds `ShortTermDebt` and `LongTermDebt` into it.

### Shares Outstanding

The disclosure `ShareCount` holds the share counts of a company (see "Share Counts as Filed"). One
of them is `SharesOutstanding`: the number of common shares outstanding at
an instant, in the unit `shares`. Its alias list holds `CommonStockSharesOutstanding`, with the rule
`us-gaap/alias/shares-outstanding@1`. [ADR 0115](../docs/adr/0115-shares-outstanding-as-a-disclosure-concept.md)
records why it is a disclosure with a fixed unit.

- It has no placement, so no group, no roll-up check, and no derivation of the tree reads it. It
  does not implement `Summed`. Its cadence is `EveryPeriod`.
- `core/period/q4-from-fy@2` skips it, because each value is an instant.
- `resolve_aliases` gives it no candidate from a fact with dimensions, as for every disclosure.
  "Share Total" says what a filing with a count per class of stock gives.
- `ShareCountConcept` implements `Concept`, `Timed`, and `Measured`, the trait of a concept whose
  values all have one unit. Its unit is `shares`.
- The middle macro entry `ShareCount(ShareCountConcept): Measured + Timed` generates
  `CanonicalElementKind::unit`, which gives `None` for an enum without `Measured`. The helper
  macro `unit_of!` reads the trait list of one entry, as `cadence_of!` does for `Timed`.
- `resolve_aliases` gives a concept with a unit no candidate from a fact in another unit. A filing
  that tags `CommonStockSharesOutstanding` in `USD` gives no `SharesOutstanding`.
- `Measured` is a subtrait of `Concept`, because every such concept also has a name and a label.

### Segment Values

A segment value is the value of a standard concept for one part of the company, such as a business
segment, a region, or a product line. The standardized layer holds it as a `StandardizedFact` whose
`dimensions` hold the axis and member pairs as filed. A value without dimensions is the consolidated
value. [ADR 0029](../docs/adr/0029-segment-values-keep-their-dimensions.md) records why segment
values keep their dimensions and stay out of the tree.
[ADR 0030](../docs/adr/0030-segment-reconciliation-per-report.md) records why the reconciliation
runs per report. The code holds the rules of "Segment Axes", "Concepts a Segment Can Carry",
"Resolution of a Segment Value", and "Reconciliation".

#### Segment Axes

The plug-in of a concept names the axes whose members split the company, through the trait
`SegmentAxes` (see "The `SegmentAxes` Trait"). A fact is a **segment fact** if it has dimensions
and the plug-in that resolves its concept names each of its axes. `core` names no axis and no
member. It reads the kind of each axis:

| Kind | What the members are |
| ---- | -------------------- |
| `BusinessSegment` | Business segments |
| `Geography` | Countries and regions |
| `Product` | Products and services |
| `ConsolidationItems` | The role of a value in the reconciliation |
| `Subsegment` | Parts of one segment |
| `SubsegmentConsolidationItems` | Eliminations below one segment |

The segment axes of `us_gaap`, written as in `dimensions`, without prefix (see "Decisions for the
Transform Design"):

| Axis in `dimensions` | Axis in the taxonomy | Kind |
| -------------------- | -------------------- | ---- |
| `BusinessSegments` | `us-gaap:StatementBusinessSegmentsAxis` | `BusinessSegment` |
| `SegmentReportingInformationBySegment` | `us-gaap:SegmentReportingInformationBySegmentAxis`, in filings of 2011 | `BusinessSegment` |
| `Geographical` | `srt:StatementGeographicalAxis` | `Geography` |
| `ProductOrService` | `srt:ProductOrServiceAxis` | `Product` |
| `ConsolidationItems` | `srt:ConsolidationItemsAxis` | `ConsolidationItems` |
| `Subsegments` | `us-gaap:SubsegmentsAxis` | `Subsegment` |
| `SubsegmentsConsolidationItems` | `us-gaap:SubsegmentsConsolidationItemsAxis` | `SubsegmentConsolidationItems` |

- A fact with any other axis, such as `LegalEntity` or `DebtInstrument`, is no segment fact. It
  stays an as-is fact. The one exception is the `LegalEntity` member of the filer (see "Coregistrants").
- Members stay as filed, with no mapping. `US` from the `country` namespace and a company member
  such as `AmazonWebServices` both keep their names.
- A company that reports its segments only on an axis of its own gets no segment values.
- A fact whose concept routes to a plug-in without `SegmentAxes` gives no segment value. An `ifrs`
  plug-in names the axes of `ifrs-full` in the same way (see "What `ifrs` Needs on Top").
- A design that needs another axis for its own concepts, such as values per debt note, adds its
  own trait next to `SegmentAxes`.

#### Concepts a Segment Can Carry

A segment value can carry every standard concept of a statement, with the alias lists of the
consolidated value. It carries no concept of a disclosure. A per-share value counts the shares of
the whole company, so `EarningsPerShareBasic` with a segment member gives no candidate.
[ADR 0029, Amendment 1](../docs/adr/0029-segment-values-keep-their-dimensions.md#amendment-1-a-segment-fact-gives-no-candidate-of-a-disclosure-concept)
records why. `TotalDebt` is the one exception (see "Total Debt"). Amendment 4 of the same ADR decides
it, and the code does not hold it yet.

In the Notes file `2026_10_notes.zip`, 665 of 978 10-K and 10-Q filings report a value on
`BusinessSegments` (2026-11-15). The concepts that most filings use:

| Concept | Filings | Standard concept |
| ------- | ------- | ---------------- |
| `RevenueFromContractWithCustomerExcludingAssessedTax` | 371 | `Revenue` |
| `OperatingIncomeLoss` | 267 | `OperatingIncome` |
| `Assets` | 259 | `Assets` |
| `SegmentReportingOtherItemAmount` | 237 | None |
| `Goodwill` | 234 | `Goodwill` |
| `Revenues` | 218 | `Revenue` |
| `SegmentExpenditureAdditionToLongLivedAssets` | 208 | None |
| `DepreciationDepletionAndAmortization` | 207 | `DepreciationAmortization` |
| `CostOfGoodsAndServicesSold` | 189 | `CostOfRevenue` |
| `SellingGeneralAndAdministrativeExpense` | 160 | `SellingGeneralAdmin` |

`SegmentReportingOtherItemAmount` and `SegmentExpenditureAdditionToLongLivedAssets` exist only for
segments. No standard concept holds them, so they stay as-is facts.

#### Resolution of a Segment Value

- **Tiers 1 and 2** run on each segment fact as on a fact without dimensions. A filing gives at
  most one candidate per standard concept, period, and set of dimensions. The rule IDs and the
  confidence levels are the same.
- A fact with an axis that the plug-in of its concept does not name gives no candidate.
- In the part rule, an other part in the same dimensions as a segment fact blocks its part. So
  does an other part in dimensions that add axes to them. An other part anywhere else lies outside the
  segment, such as one without dimensions, on a sibling segment, or on an axis the segment lacks.
  It blocks only if its absolute value is at least 1% of the consolidated value of the standard
  concept. If the standard concept has no consolidated value, it always blocks. So the hedging
  gains of Alphabet, 0.03% of its revenue, do not block the revenue of Google Cloud. The net interest
  income of a bank still blocks the fee revenue of its segments.
  [ADR 0029](../docs/adr/0029-segment-values-keep-their-dimensions.md), Amendment 2, records why.
- A part of `parts_checked_for_segments` gives a segment value only if the filing shows that the
  part is the whole. The filing must report the part without dimensions in the same span, and that
  value must lie within 0.5% (`WHOLE_PART_ALLOWANCE_BASIS_POINTS`) of the consolidated value. If
  the standard concept has no consolidated value, the part gives no segment value. The check reads
  the facts of one filing only. The alias `RegulatedAndUnregulatedOperatingRevenue` has the same check. The checked
  parts of `Revenue` are the five parts below
  `SalesRevenueNet`: `SalesRevenueGoodsNet`, `SalesRevenueServicesNet`, `UtilityRevenue`,
  `ElectricUtilityRevenue`, and `OilAndGasRevenue`. The checked part of `InterestExpense` is
  `InterestExpenseDebt`, the checked part of `LeaseIncome` is `OperatingLeaseLeaseIncome`, and the
  checked part of `FuturePolicyBenefits` is
  `LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense`. The rules are
  `us-gaap/part/revenue@2`, `us-gaap/narrow-part/interest-expense@2`,
  `us-gaap/narrow-part/lease-income@1`, and `us-gaap/part/future-policy-benefits@1`. So the
  goods revenue of a segment whose other revenue the filing tags `ContractsRevenue` gives no
  segment value. [ADR 0116](../docs/adr/0116-segment-revenue-from-a-part-needs-the-whole.md)
  records why.
- A conflict on a segment fact blocks the candidate of its own dimensions. The candidate of the
  consolidated value stays.
- **`core/dedup/newest-filing@1`** keys on the dimensions already. A segment series is one entity,
  standard concept, period end, length in quarters, unit, and set of dimensions.
- **The tree, the identities, the period identity, and Tier 4** run only on values without
  dimensions: `core/roll-up/<group>@1`, `core/identity/balance-sheet@1`, `core/period/q4-from-fy@2`,
  the sums along the calculation tree of a plug-in, and the checks of "Checks the Tree Gives". A
  segment value gets no derived or computed value, no check, no other line, and no `MixedStarts`
  finding. A line total is the one exception: it runs with the parts, on each set of dimensions.
- **The segment sum** and the **line sum** read segment values and give a consolidated value (see
  "Segment Sum" and "Line Sum").
- **Chronology** runs only on values without dimensions. A segment value still gets `restated`.
- `FactSet` and the statement output types take only values without dimensions. A segment value
  enters no statement.

#### Reconciliation

The reconciliation shows how the business segments add up to the consolidated value. It runs on
the candidates of one filing, for one standard concept, period, and unit. A **business-segment
axis** is an axis of kind `BusinessSegment`. The plug-in that resolved a candidate gives the role of
each member of its axis of kind `ConsolidationItems`. Each value takes a role from its dimensions:

| Role | Dimensions | Role rule ID |
| ---- | ---------- | ------------ |
| Segment | A business-segment axis = *m* alone, or with a member of role `Segment` | None |
| Elimination | A member of role `Elimination`, alone | `core/segment/elimination@1` |
| Corporate | A member of role `Corporate`, alone | `core/segment/corporate@1` |
| Unreconciled | None, a line of the reconciliation | `core/segment/unreconciled@1` |

A member with a role sits on an axis of kind `ConsolidationItems`.

The roles of `us_gaap`, all on `ConsolidationItems`:

| Member | Role |
| ------ | ---- |
| `OperatingSegments` | `Segment` |
| `IntersegmentElimination`, `ConsolidationEliminations` | `Elimination` |
| `CorporateNonSegment`, `MaterialReconcilingItems` | `Corporate` |

```
unreconciled = consolidated − Σ segment − Σ elimination − Σ corporate
```

- A segment, elimination, or corporate line is a reported candidate. It keeps the rule that
  resolved it, such as `us-gaap/alias/revenue@1`. An elimination or corporate line carries its role
  rule ID next to it. A segment line carries none.
- The unreconciled line has no candidate. Its role rule ID is its only rule. So a reader tells the
  derived line from a reported one by the role rule ID `core/segment/unreconciled@1`.
- Each role has the weight `+1`, and each value keeps the sign of the filing. An elimination is
  mostly negative.
- If a segment *m* has both forms, the value without a pair on an axis of kind `ConsolidationItems`
  counts, even if it is blocked.
- A plug-in gives a role only to a member of its own taxonomies. A value with a member of the
  company on `ConsolidationItems`, such as `CorporateAndEliminations`, has no role. Its amount lands
  in the unreconciled line.
- The unreconciled line exists only if the filing has the consolidated candidate and at least one
  segment candidate, and neither the consolidated candidate nor a candidate with a role is blocked.
  A blocked candidate shows as blocked, so a reader tells a block from an untagged item.
- The unreconciled line holds every reconciling item that the filer does not tag with a role.
- A corporate value exactly equal to the sum of the segment lines repeats the segment total. It
  gets no line, and the unreconciled line does not count it. If a segment is blocked, each
  corporate value keeps its line. Some filers tag the segment total with
  `MaterialReconcilingItems`, such as Coca-Cola in its 10-K for fiscal year 2025
  ([ADR 0030](../docs/adr/0030-segment-reconciliation-per-report.md), "Amendment 1").
- A segment value with any other pair, such as `ConsolidationItems` = `IntersegmentElimination`
  (the inter-segment revenue of *m*), has no role. "Values With Two Axes" shows it below *m*.
- A single-segment company gets the same reconciliation with one segment.
- Axes of kind `Geography` and `Product` get no reconciliation. Their members can overlap, such as
  `US`, `NonUs`, and `Americas` in one filing, so a sum counts an amount twice. "Segment Sum" adds them
  only after a test. A reader shows their values as reported.
  "Product Levels" below marks the totals among the product members.
- An unreconciled line other than zero gives no finding. The line itself shows the difference.
- **Silver stores no line of the reconciliation**, as for the other lines. `reconcile` in
  `core/segment.rs` builds the reconciliations of each filing from its candidates. For each candidate, it
  takes the axes and the roles from the plug-in that resolves the family of the first input.

Measured on `2026_10_notes.zip` on 2026-11-15. A group is one filing, concept, period, and unit
with two or more segments on `BusinessSegments`. A group adds up if the difference is within 0.1%
of the larger absolute value:

| Concept | Groups | Segments alone add up | Add up with elimination and corporate | Do not add up | No elimination or corporate tagged |
| ------- | ------ | --------------------- | ------------------------------------- | ------------- | ---------------------------------- |
| `Revenue` | 1,817 | 1,246 (69%) | 243 (13%) | 328 (18%) | 1,014 (56%) |
| `OperatingIncome` | 851 | 204 (24%) | 189 (22%) | 458 (54%) | 509 (60%) |
| `Assets` | 479 | 131 (27%) | 222 (46%) | 126 (26%) | 201 (42%) |

- Operating income fails to add up in 54% of the groups, so the unreconciled line holds a value in
  most filings. A check would give a finding for most filers.
- Of the 590 revenue values with an elimination role alone, 444 are negative, 88 positive, and 58
  zero. A flip of the sign of the positive ones closes 7 more groups. So the sign stays as filed.
- Of 6,819 cases of one filing, concept, period, and unit with a corporate role, 343 carry both
  `CorporateNonSegment` and `MaterialReconcilingItems`. In 49 of them the two values are equal, so
  the corporate role likely counts one amount twice. The unreconciled line then holds that amount
  with the opposite sign.
- Of 1,750 segment values filed in both forms, 1,103 are equal. Plain values close more revenue
  groups than values with `OperatingSegments`: 1,489 against 1,430.
- Of 456 cases of one filing, revenue, period, and unit with one segment, 425 (93%) equal the
  consolidated value.

#### Segment Sum

> **Status:** `sum_segments` in `core/segment_sum.rs` holds the rule, and `standardize_series` runs it.
> `TotalDebt` is no concept, so it gets no value.
> [ADR 0149](../docs/adr/0149-segment-sum-fills-a-missing-value.md) records the options and the
> measurements.

The segment sum fills a consolidated value that a company reports only per member. For example,
Berkshire Hathaway files its cash, property, and debt only for `InsuranceAndOther` and
`RailroadUtilitiesAndEnergy`. The rule adds the two.

**Members.** A member value is a candidate with exactly one pair, on an axis of kind
`BusinessSegment`, `Geography`, or `Product`. A candidate with a second pair, such as
`ConsolidationItems` = `OperatingSegments`, is no member value.

**Coverage.** The rule tests one axis of one filing, at one date and in one unit. The members
that have a candidate of `Assets` there are the **covering members** if all of these hold:

1. There are at least two of them.
2. None of their `Assets` candidates is blocked or negative.
3. The filing has a consolidated candidate of `Assets`. It agrees with the newest consolidated
   candidate of `Assets` for the date, by the rule of "Agreement of copies" (see "Dedup Rules").
   Neither candidate is blocked. So a later restatement of `Assets` ends the coverage, and another
   rounding does not.
4. Their `Assets` add up exactly to it. No tolerance applies.

A member without `Assets` is ignored. Berkshire also files property for `Railroad` and for
`UtilitiesAndEnergy`, the two parts of `RailroadUtilitiesAndEnergy`, on the same axis. They report
no `Assets`, so the sum does not count that property twice.

**Eliminations.** The rule never adds a value with the role `Elimination` or `Corporate` (see
"Reconciliation"), for `Assets` or for the concept. If the members reach `Assets` only with one, coverage
fails. A member on the tested axis itself counts, whatever its name, such as `CorporateAndOther` on
`BusinessSegments`.

**Concepts.** The rule fills each concept below `Assets` in the roll-up tree, at any depth, and
`TotalDebt`. `core` finds the first set from the placements, so a new concept below `Assets`
joins without a change of the rule. The set holds only concepts in the groups of every company. A concept of a
template group, such as `LoansNet` in `bank-assets`, gets no sum. The rule does not fill `Assets`, `Liabilities`,
another liability, equity, or a flow.

**The value.** For one concept, the rule gives the sum over the covering members. Three
conditions apply:

- Each covering member has a candidate of the concept, and it is not blocked. A member that reports
  zero counts.
- The candidates all have the same `Scope`, or none has one.
- Each candidate agrees with the newest candidate of its own series, by the rule of "Agreement of
  copies". That candidate is not blocked. So a later restatement of a member value ends the sum, and a
  repeated value does not.

If one condition fails, the rule gives no value.

**Order.** The rule is the last one in `standardize_series` that gives a value, after
`derive_from_closed_groups` and before the checks:

- `standardize_series` takes the `Registry`, because the plug-in gives the kind of an
  axis. The state `StandardizeSeries` of `sec` passes it.
- A slot is a concept, a date, and a unit, without dimensions. If the slot has a value from any
  filing or any other rule, the rule gives nothing. So a filed consolidated value always wins.
- If a conflict blocks the slot, the rule also gives nothing.
- One filing decides each slot. It is the newest, in the order of `core/dedup/newest-filing@1`, that has
  two things for members of one axis: a candidate of the concept, and a candidate of `Assets`. A
  blocked candidate counts here. If the members of this filing do not cover the company, or if it gives
  no sum, the slot gets no value. The rule does not try an older filing.
- If several axes of that filing give the same sum, the first axis gives the rule ID. Axes sort by
  their kind, in the order of the table in "Segment Axes", and then by name. If two sums differ, that
  filing gives no value.
- The result joins the values that the checks and chronology read. No rule derives another
  value from it.

**The fact.** It has no dimensions, and these fields:

| Field | Value |
| ----- | ----- |
| `rule` | `core/segment-sum/business-segment@1`, `core/segment-sum/geography@1`, or `core/segment-sum/product@1` |
| `confidence` | `Computed` |
| `inputs` | The inputs of the member candidates of the concept, sorted by member. The `Assets` of the test are no inputs |
| `scope` | The scope of the members |
| `restated` | True if the series fact of a covering member for the concept has `restated`, as for the other derived values |
| `release` | The release of the first member candidate |

**Results.** ADR 0149, "Consequences", holds the values for Berkshire Hathaway, and says why Ford gets
none. PACCAR covers its assets on `BusinessSegments`, so it gets `CashAndEquivalents` of 6,307.9 million
USD at 2025-12-31. It gets no `Liabilities` from this rule.

**Known limits.**

- `Assets` proves nothing about debt that sits outside the members. The ADR names this risk.
- A company that splits its balance sheet on an axis that is no segment axis gets no value, such as
  Textron on `ConsolidatedEntities`.
- A member that reports `Assets` only next to a second pair does not count.
- If a newer filing renames its members, `restated` stays false, because each new name starts a series.

#### Product Levels

A filing can tag a total and its parts on one product axis, such as `Product` next to `IPhone`,
`Mac`, and `IPad`. `mark_product_levels` in `core/product_level.rs` marks each product value as a
total or a part, so a reader can leave out the totals
([ADR 0120](../docs/adr/0120-product-totals-by-their-values.md)).

- A **product value** is a candidate with exactly one member on an axis of kind `Product`, and
  each other pair on a segment axis of its plug-in.
- A **group** is one filing, entity, standard concept, period, unit, and set of other pairs, such
  as one business segment.
- In a group, a member is a **total** if its value lies within 0.5% of the sum of a set of at
  least two other members with its sign. Every other member is a **part**. A member with the value
  zero is a part and joins no set.
- A blocked candidate gets no mark and takes part in no sum.
- A group with more than 16 members gets no mark, because the check tries each set of members.
- The rule ID is `core/segment/product-level@1`. The rule names no axis and no member.
- `product_total_findings` gives one `Finding::ProductTotal` per total, with the series key and
  the filing of the value. The series step of `sec` writes them to `findings`.

#### Values With Two Axes

`Dimensions` holds a set of pairs. No axis comes first in storage. A value with two segment axes,
such as segment × product, is a series of its own. It takes no role in the reconciliation, except
the segment form with a member of role `Segment`. A reader shows it below the value whose
dimensions are its own less the axis whose kind comes last in the table of kinds in "Segment
Axes". `BusinessSegments` = `Cloud` and `ProductOrService` = `Software` sit below
`BusinessSegments` = `Cloud`.

Of 142,142 values in `2026_10_notes.zip` whose axes are all segment axes, 73,383 have two or more
axes. Most pair a segment with a role: 46,452 values are `BusinessSegments` × `ConsolidationItems`.
Segment × product has 6,776 values, and segment × geography 2,983.

#### Renamed and Merged Segments

- **Per report.** The reconciliation and the segment view of a report read the candidates of its
  filing. ASC 280 requires a company to recast its earlier years when its segments change. So one
  report shows every year under one structure.
- **As a series.** A segment series is keyed on the member. A renamed member starts a new series,
  and the series of the old name ends. The newest filing recasts its comparative years under the
  new name, so the new series reaches back two or three years.
- A merged segment ends the series of the old members. The series of the new member starts with
  the recast comparative years.
- No table links an old member to a new one. A member name that a company reuses for another
  structure keeps one series. The newest filing replaces the values of the years it covers and sets
  `restated`. Earlier years keep the old structure.

---

## 1) Taxonomy Plug-ins

### The `Taxonomy` Trait

The core resolves facts through this trait only. A plug-in implements it with static data that is
compiled into the binary.

```rust
pub trait Taxonomy: Send + Sync {
    /// The release that the tables of this plug-in come from, for example `us-gaap/2026`.
    fn release(&self) -> &TaxonomyRelease;
    /// Every family this plug-in declares: its URI patterns, its Notes `version` prefix, and
    /// whether the plug-in resolves its facts.
    fn families(&self) -> &[FamilyDeclaration];
    /// Per standard concept, the taxonomy concepts in priority order, with the alias rule ID.
    fn aliases(&self) -> &[ConceptAliases];
    /// The parent, child, and weight arcs of the calculation linkbase.
    fn calculation_tree(&self) -> &CalculationTree;
    /// The reference data of one element: label, data type, balance, period type.
    fn element(&self, concept: &ConceptName) -> Option<&ElementReference>;
    /// The reference data of every element of the release, the deprecated ones included.
    fn elements(&self) -> &[ElementReference];
}

pub struct TaxonomyRelease {
    id: TaxonomyReleaseId,   // "us-gaap/2026"
    checksum: Sha256,        // SHA-256 of the MANIFEST files of the vendored folders
}
```

Accounting identities and period identities are not part of the trait. They are core rules, the same
for every taxonomy.

**Registry.** The core holds a list of plug-ins. Each one is a `&dyn Taxonomy`, or a
`&dyn SegmentAxes` (see "The `SegmentAxes` Trait"). The caller owns the plug-ins, and the
registry borrows them. The
registry routes each as-is fact to the plug-in that resolves the namespace family of its concept. A
filing can mix families, for example a 20-F with `ifrs-full` and `dei`, so the routing works per
fact. The registry checks these rules when it starts. A test checks each one:

- At most one plug-in resolves a family. Two resolvers fail with `DuplicateFamilyResolver`.
- Every declaration of a family agrees with the others. Two declarations agree only if both the
  URI patterns and the Notes `version` prefix match. If one of them differs, the split of a URI
  would depend on the order of the plug-ins, so the registry fails with
  `InconsistentFamilyDeclaration`. Whether a plug-in resolves the family does not count.
- Two different families do not overlap. They share no Notes `version` prefix, and no URI can
  match a pattern of each. Otherwise the split would depend on the order of the families, so the
  registry fails with `OverlappingFamilyDeclaration`.
- A plug-in declares each family once. Otherwise it fails with `RepeatedFamilyDeclaration`.

So one plug-in can declare, without resolving, a family that another plug-in resolves, if the two
declarations agree. For example, an `ifrs` plug-in and `us_gaap` can both declare `country`, and
`ifrs` can declare `dei` while a `dei` plug-in resolves it.

Alternatives:

| Option | Pro | Con |
| ------ | --- | --- |
| Trait object in a registry (chosen) | One fact set can hold facts of several taxonomies | Methods must be object safe |
| Generic `Resolver<T: Taxonomy>` | No dynamic call | One pass per taxonomy and a merge for a mixed filing |
| Enum of all taxonomies in the core | Simple match | The core names every taxonomy |

### The `SegmentAxes` Trait

A plug-in that knows the segment axes of its taxonomy implements this trait next to `Taxonomy`.
"Segment Values" gives the rules that read it.

```rust
/// The axes whose members split a company, and the role of each member in the reconciliation.
pub trait SegmentAxes: Taxonomy {
    /// Each segment axis, as written in `dimensions`, with its kind.
    fn segment_axes(&self) -> &[SegmentAxis];
    /// Each member of an axis of kind `ConsolidationItems` that has a role.
    fn member_roles(&self) -> &[MemberRole];
}

pub struct SegmentAxis {
    name: &'static str,          // "BusinessSegments"
    kind: SegmentAxisKind,       // BusinessSegment | Geography | Product | ConsolidationItems | …
}

pub struct MemberRole {
    axis: &'static str,          // "ConsolidationItems"
    member: &'static str,        // "IntersegmentElimination"
    role: ReconciliationRole,    // Segment | Elimination | Corporate
}
```

- `SegmentAxes` is a subtrait of `Taxonomy`. The registry routes a fact to the plug-in that
  resolves its concept, so a segment axis without a resolving plug-in has no fact to apply to.
- `Taxonomy` does not change (`AGENTS.md`, "Open-Closed Principle"). A plug-in without segment data
  implements only `Taxonomy`.
- The registry reaches the segment axes through a second constructor. `Registry::new` keeps its
  signature, so none of its 90 calls changes:

  ```rust
  pub enum Plugin<'a> {
      Taxonomy(&'a dyn Taxonomy),
      WithSegmentAxes(&'a dyn SegmentAxes),
  }

  impl<'a> Registry<'a> {
      /// Takes plug-ins with or without segment axes. `new` wraps each plug-in in `Plugin::Taxonomy`.
      pub fn with_plugins(plugins: Vec<Plugin<'a>>) -> Result<Self, RegistryError>;
      /// The plug-in that resolves the family, as `&dyn Taxonomy`, by trait upcasting.
      pub fn resolver(&self, family: &NamespaceFamily) -> Option<&'a dyn Taxonomy>;
      /// The segment axes of the plug-in that resolves the family, or `None`.
      pub fn segment_axes(&self, family: &NamespaceFamily) -> Option<&'a dyn SegmentAxes>;
  }
  ```

- The transform builds its registry with `with_plugins` and `Plugin::WithSegmentAxes(&us_gaap)`. A
  registry from `new` gives no segment values and no finding. So every caller that standardizes
  facts moves to `with_plugins` in the PR that admits segment facts: the transform, the test
  fixtures of the two adapters, and the integration tests on real filings.
- Each `MemberRole` names an axis of `segment_axes` of kind `ConsolidationItems`. A test of each
  plug-in checks this, so a typo in an axis name cannot send every elimination to the unreconciled
  line.
- `SegmentAxisKind` and `ReconciliationRole` are `#[non_exhaustive]` enums in `core`. The names of
  axes and members are data of the plug-in.
- A name in `dimensions` has no prefix. So the axes of a fact come from the plug-in of its concept,
  never from a search over all plug-ins.

### The `ShareClassAxes` Trait

A plug-in that knows the share-class axes of its taxonomy implements this trait next to
`Taxonomy`. The total of shares outstanding of a filing reads it
([ADR 0128](../docs/adr/0128-share-total-as-a-standardized-fact.md)).

```rust
/// The axes whose members split the shares of a company, and the role of each equity component.
pub trait ShareClassAxes: Taxonomy {
    /// Each share-class axis, as written in `dimensions`, with its kind.
    fn share_class_axes(&self) -> &[ShareClassAxis];
    /// Each member of an axis of kind `EquityComponents` that can hold the total of shares.
    fn component_members(&self) -> &[ComponentMember];
}

pub struct ShareClassAxis {
    name: &'static str,          // "ClassOfStock"
    kind: ShareClassAxisKind,    // ClassOfStock | EquityComponents
}

pub struct ComponentMember {
    axis: &'static str,          // "EquityComponents"
    member: &'static str,        // "CommonStock"
    role: ComponentRole,         // CommonStock | CommonStockWithCapital, in priority order
}
```

- `ShareClassAxes` is a subtrait of `Taxonomy`, for the reason `SegmentAxes` is. It is not a
  subtrait of `SegmentAxes`: a plug-in can have share classes and no segments.
- `Plugin` does not change. A variant per set of axes would need a variant for each combination,
  such as segments and share classes for US GAAP. So `Registry::with_share_class_axes` attaches
  the axes to the plug-in that is the same object, and `Registry::share_class_axes` returns the axes of the plug-in that resolves
  a family, or `None`.
- Each `ComponentMember` names an axis of `share_class_axes` of kind `EquityComponents`. A test of
  each plug-in checks this.

### Line Sum

A company can report a line of its revenue only per member. Berkshire Hathaway reports its premiums only
for `InsuranceAndOther`, and its other group has none. `core::line_sum::add_line_sums` runs after
`resolve_aliases` and gives the value of the company
([ADR 0171](../docs/adr/0171-line-sum-fills-a-line-of-revenue.md)).

The rule tests one axis of kind `BusinessSegment`, `Geography`, or `Product`, for one alias of `Revenue`,
one entity, one period, and one unit. A value of a member has the pair of this axis as its only dimension:

1. At least two members report the revenue, and they add up exactly to the revenue of the company.
2. In each of them, exactly one set of two or more lines adds up exactly to its revenue.

The second test proves that the listed lines fill the revenue of the member. So a line that a member does not report is zero, and
the sum over the other members is the value of the company. For Berkshire Hathaway in 2025, the lines of the
second group are freight, energy, and service revenue, so its premiums are zero.

- **A line** is a value of the member above zero and below its revenue. A cost and a profit also add up to the
  revenue, so these concepts are no line:
  - a concept with a debit balance
  - a concept that the release in use does not hold
  - an alias or a part of a standard concept outside the lines of revenue, such as the net income

  An alias of a line of revenue and a part of `Revenue` always count. So does
  `RegulatedAndUnregulatedOperatingRevenue`, because a filer can report it for one line. So does an extension concept, although its
  balance is unknown.
- **The output** is one candidate per standard concept in an open group below `Revenue`, in any template. A closed
  group, such as `bank-revenue`, derives its one missing line instead. If the
  concept has a candidate of the company for the period, blocked or not, the rule adds nothing.
- **A member whose set lacks the line** stops the sum in two cases:
  - It reports the line, another alias of it, or a concept below one of them in the calculation tree, with a value
    other than zero. For example, `DirectPremiumsEarned` is below `PremiumsEarnedNet`.
  - Its set holds a concept above one of them, as `NoninterestIncome` is above `PremiumsEarnedNet`.
- **An approved extension concept** also stands for a standard concept, but only in the filings of one company.
  `us_gaap::mappings::EXTENSION_CONCEPTS` holds one entry: `InvestmentIncomeInterestDividendAndOther` of Berkshire
  Hathaway is `NetInvestmentIncome`. The entry counts as one more alias in the tests above. The candidate has the rule of the entry, `us-gaap/extension/net-investment-income@1`. Each
  entry needs the approval of the project owner
  ([ADR 0174](../docs/adr/0174-an-approved-extension-concept-of-one-company.md)).
- **Another part in the set** stops the sum on this axis. A set can hold the line and a relative of it. A relative is
  another alias, or a concept above or below an alias in the calculation tree. Each holds only a part of the amount.
- **A conflict** on a line leaves the member without a set.
- **Two axes** with different sums give nothing, also if they use two aliases of one standard concept. If the sums
  are equal, the first alias in the list decides. For one alias, the first kind names the rule:
  `core/line-sum/business-segment@1`, `core/line-sum/geography@1`, or `core/line-sum/product@1`.
- The candidate has the confidence `Computed`, and its inputs are the summed facts. It joins the series as
  any other candidate, so `core/period/q4-from-fy@2` can use it.

**Known limits.**

- A member with more than 16 lines gives no set.
- The rule gives no cost, because the costs of a group hold subtotals.
- A line can hold an amount of another line. The rule sees this only through the calculation tree. If an extension
  concept or a concept without an arc holds the amount, the sum is too low. An example of a concept without an arc
  is `PremiumsEarnedNetPropertyAndCasualty`.
- The balance of an extension concept is unknown. If a company uses extension concepts for a cost and a
  profit, the two can add up to the revenue, and the sum is then wrong.
- If one axis gives no sum because a set holds another part of the line, a sum of another axis still counts. It is too
  low if that axis reports only one part.
- If a company keeps the name of an approved extension concept and changes what the line holds, the value is wrong,
  and no check reports it. The exact sum proves that the lines fill the revenue, not what each line means.
- A real line of revenue can have a mapping to another standard concept, as `InterestAndDividendIncomeOperating`
  has. It is no line, so the member gets no set.

### Share Total

A filing can give no count without dimensions, but give one on the equity component of common stock.
`core::share_total::add_share_totals` runs after `resolve_aliases` and gives one candidate of
`SharesOutstanding` without dimensions per entity and date that has none
([ADR 0128](../docs/adr/0128-share-total-as-a-standardized-fact.md)):

1. The value without dimensions from the alias list wins, even if the alias rule blocks it. The
   rule adds nothing.
2. Else the equity component of the first `ComponentRole` gives its value, with the rule
   `core/share-total/common-stock@1` and confidence `Synonym`. A conflict on that component
   blocks the total, and the next role does not fill in.
3. If that component counts the issued shares, the total is its value less the treasury shares, with
   the rule `core/share-total/issued-less-treasury@1` and confidence `Derived`. See "Issued Shares on
   the Component".

No rule adds the classes of stock. So a filing that counts its shares only per class has no total
([ADR 0143](../docs/adr/0143-share-counts-as-filed.md)).

A fact counts if its plug-in lists its concept for the shares outstanding, its unit is `shares`, and
it has exactly one pair, a component with a role of that plug-in. The rule names no axis and no
member.

#### Issued Shares on the Component

Some companies tag the issued shares as `CommonStockSharesOutstanding` on the component of common
stock, and the shares they hold themselves as treasury shares on another component. Example: Fiserv
at 2025-12-31 gives 784M on the component and holds 250M, so 534M shares are outstanding.
`core::issued_shares` finds such a filing and subtracts the treasury shares
([ADR 0128](../docs/adr/0128-share-total-as-a-standardized-fact.md), Amendment 3).

**One decision per filing and entity.** The statement of equity repeats earlier dates, for which the
filing gives no issued count. So one date decides for every date of the filing. Only dates with
treasury shares count, and the first row that applies wins:

| The date that decides | The component counts the issued shares if |
| --------------------- | ----------------------------------------- |
| The latest date with a plain value of the shares outstanding | The subtraction of the treasury shares closes more than half of the gap to the plain value |
| The latest date with an issued count | The component lies within 0.5% of the issued count, and the component less the treasury shares lies closer to the latest basic weighted average shares. Without an average above zero, the issued count alone decides |
| No such date | Never |

- **The average is a guard.** Some companies leave the treasury shares out of the issued count. PBF
  Energy gives 117M issued shares and holds 32M, but its average is 114M. So 117M is the count
  outstanding, and a component with that count stays.
- **Limit of the guard.** The average lags the balance sheet date. If a company bought most of its
  treasury shares in the period of the average, the total can stay at the issued count. If the
  issued count already leaves out a few treasury shares, the average can support a wrong subtraction.
  The total of Cheniere for 2014-09-30 is 4.1% too low for this reason.
- **The treasury shares of a date** come from a component of equity, else from the value without
  dimensions. If two components disagree, the value without dimensions counts. A negative count
  loses its sign.
- **No usable treasury shares, no total.** If a date of such a filing has none, or has at least as
  many as issued shares, the filing gives no total for the date. An earlier filing can still give
  one.
- **Limit of the plain value.** A plain value always wins. If a company tags its issued shares as the
  plain value, the other dates of the filing keep the issued count too.
- **Limit of the comparison.** A filing with neither a plain value nor an issued count keeps the
  component. The 10-Qs of Avient are such filings.

### Share Counts as Filed

> **Status:** decided in [ADR 0143](../docs/adr/0143-share-counts-as-filed.md) and
> [ADR 0144](../docs/adr/0144-one-concept-per-filed-share-count.md). The code holds the 17
> concepts and the rules.

Silver gives each share count of the 17 elements below as a candidate, with its class as filed. The
disclosure `ShareCount` holds one standard concept per element. Other share elements, such as
`TreasuryStockSharesRetired` and the shares issued in a period, stay in `as_is_facts`.

| Standard concept | Kind | Measure | US GAAP element |
| ---------------- | ---- | ------- | --------------- |
| `SharesOutstanding` | common | outstanding | `CommonStockSharesOutstanding` |
| `CommonSharesIssued` | common | issued | `CommonStockSharesIssued` |
| `CommonSharesAuthorized` | common | authorized | `CommonStockSharesAuthorized` |
| `PreferredSharesOutstanding` | preferred | outstanding | `PreferredStockSharesOutstanding` |
| `PreferredSharesIssued` | preferred | issued | `PreferredStockSharesIssued` |
| `PreferredSharesAuthorized` | preferred | authorized | `PreferredStockSharesAuthorized` |
| `RedeemableSharesOutstanding` | redeemable | outstanding | `TemporaryEquitySharesOutstanding` |
| `RedeemableSharesIssued` | redeemable | issued | `TemporaryEquitySharesIssued` |
| `RedeemableSharesAuthorized` | redeemable | authorized | `TemporaryEquitySharesAuthorized` |
| `UnspecifiedSharesOutstanding` | none | outstanding | `SharesOutstanding` |
| `UnspecifiedSharesIssued` | none | issued | `SharesIssued` |
| `TreasurySharesHeld` | treasury | held | `TreasuryStockShares`, in filings before its removal |
| `CommonTreasurySharesHeld` | treasury | held | `TreasuryStockCommonShares` |
| `PreferredTreasurySharesHeld` | treasury | held | `TreasuryStockPreferredShares` |
| `SharesBoughtIntoTreasury` | none | bought into treasury | `TreasuryStockSharesAcquired` |
| `SharesBoughtBack` | none | bought back | `StockRepurchasedDuringPeriodShares` |
| `SharesBoughtAndRetired` | none | bought and retired | `StockRepurchasedAndRetiredDuringPeriodShares` |

- **The kind and the measure** are the methods `ShareCountConcept::kind` and
  `ShareCountConcept::measure`. `kind` gives `None` where the element does not name the stock.
- **Redeemable** shares are stock that the company can be forced to buy back for cash or other
  assets. US GAAP calls them temporary equity. Many blank-check companies report shares this way.
- **One element per concept.** The alias rule keeps only the first element of a list. A filing can
  report two of the three buyback elements for one period with different values, so each has its
  own concept.
- **`SharesOutstanding`** is the standard concept of common shares. It does not hold the US GAAP
  element of the same name, which can count any stock.

**Balances and flows.** The three buyback counts, `SharesBoughtIntoTreasury`, `SharesBoughtBack`,
and `SharesBoughtAndRetired`, are flows. The other 14 are balances: each holds at one date
(`quarters` 0). A flow covers a period, from `period_start` to `period_end`. It keeps the period as
filed, such as three months, nine months, or a year. `core/period/q4-from-fy@2` runs on currency
values only, so it derives no fourth quarter of a flow.

**No `Gap` findings.** `ShareCountConcept` implements `Timed`. Each concept has the cadence
`WhenFiled`: `keep_by_cadence` keeps each candidate, and `check_chronology` expects no period. A
filing that counts its shares only per class has no `SharesOutstanding` for the whole company.
The checks for overlaps, restatements, and suspicious periods still run. A quarter without a buyback is
no gap.

**Places.** A fact gives a candidate if its unit is `shares` and if it has one of these shapes:

| Pairs of the fact | Rule of the candidate | Pair of the candidate |
| ----------------- | --------------------- | --------------------- |
| None | The alias rule of the concept | None |
| One, on an axis of kind `ClassOfStock` | `core/share-total/class@3` | As filed |
| One, on an axis of kind `EquityComponents` | `core/share-total/component@1` | As filed |

A fact with another axis, or with two or more pairs, gives no candidate. It stays in `as_is_facts`.
A conflict blocks only the candidate of its own concept, period, and pair. The two place rules run
in `core::share_place::add_share_places`.

**The total.** `SharesOutstanding` is the only concept with a rule for a total from a component
(see "Share Total"). A filing with a count on the component of common stock then has two candidates
with this value: the total, and the component as filed.

The count on the cover page, `dei:EntityCommonStockSharesOutstanding`, is not in the list. It holds
at a date after the end of the period
([ADR 0115](../docs/adr/0115-shares-outstanding-as-a-disclosure-concept.md)).

### Weighted Average Shares

The disclosure `AverageShares` holds the average number of common shares outstanding over a period,
weighted by time. A company divides its earnings by it to get earnings per share. The diluted average
also counts securities that can become common shares.

| Standard concept | US GAAP elements, in order |
| ---------------- | -------------------------- |
| `WeightedAverageSharesBasic` | `WeightedAverageNumberOfSharesOutstandingBasic`, `WeightedAverageNumberOfShareOutstandingBasicAndDiluted`, then the units of a partnership |
| `WeightedAverageSharesDiluted` | `WeightedAverageNumberOfDilutedSharesOutstanding`, `WeightedAverageNumberOfShareOutstandingBasicAndDiluted`, then the units of a partnership |

- **The second element** is one value for both concepts, as for earnings per share. The 2026 schema
  does not hold it, but older filings report it.
- **The units of a partnership**, such as `WeightedAverageLimitedPartnershipUnitsOutstanding`, count as shares
  ([ADR 0216](../docs/adr/0216-a-partnership-unit-stands-for-a-share.md)).
- **The unit** is `shares`. A fact in another unit gives no candidate.
- **A fact with a dimension**, such as an average per class of stock, gives no candidate. It stays in
  `as_is_facts`. So a company that files the average only per class has no value, and the cadence is
  `WhenFiled`.
- **The values do not add over periods.** `core/period/q4-from-fy@2` runs on currency values only,
  so it derives no fourth quarter.

[ADR 0148](../docs/adr/0148-weighted-average-shares-show-a-split.md) records why silver holds the
two concepts.

### Industry Templates

> **Status:** decided in [ADR 0142](../docs/adr/0142-industry-template-per-filing.md). The code
> holds the types, the `TemplateRules` trait, the rules of `UsGaap`, and `assign_template`. The
> standardize filing step of `sec` calls it and writes the silver dataset `filing_templates`.
> The series step of `sec` reads the dataset and passes the assignments to `standardize_series`.

A template says which rules of the standardized layer fit the statements of a filing. It is a core
type, because it names standard concepts.

```rust
/// The industry whose statement layout a filing follows.
#[non_exhaustive]
pub enum Template {
    Industrial,    // "industrial"
    Bank,          // "bank"
    Insurer,       // "insurer"
    BrokerDealer,  // "broker_dealer"
    RealEstate,    // "real_estate"
}

impl Template {
    /// The name in silver, such as `broker_dealer`.
    pub const fn as_str(self) -> &'static str;
    /// The concepts that a filing of the template must fill, next to the 11 core concepts.
    pub const fn required_concepts(self) -> &'static [CanonicalElementKind];
    /// The roll-up groups of the template: those of `statement::groups()`, then its own.
    pub fn groups(self) -> impl Iterator<Item = &'static Group>;
    /// The checks between standard concepts that hold only for the template.
    pub const fn checks(self) -> &'static [TemplateCheck];
    /// The concepts that the layout of the template leaves out by name.
    pub const fn concepts_without_row(self) -> &'static [CanonicalElementKind];
    /// Planned: the lines that the template shares with a group of another template.
    pub const fn shared_members(self) -> &'static [SharedMember];
    /// Planned: the `Top` concepts that only this template shows.
    pub const fn own_tops(self) -> &'static [CanonicalElementKind];
}

/// Planned: a concept that counts as a child of one more group, for one template only.
pub struct SharedMember {
    group: &'static str,            // "broker-net-revenue"
    concept: CanonicalElementKind,
    weight: Weight,
}

/// A signed sum of standard concepts that equals another concept, or is at most that concept.
pub struct TemplateCheck {
    name: &'static str,                                // "insurer-claims"
    terms: &'static [(CanonicalElementKind, Weight)],  // Weight: Plus | Minus
    relation: Relation,                                // Equal | AtMost
    whole: CanonicalElementKind,
}
```

- **Resolution does not depend on the template.** Every filing resolves every standard concept, from
  one alias list per concept. The template chooses only the required concepts, the groups, and the
  checks.
- **Contents.** The industrial template adds nothing. "Statement Lines of Each Template" fixes the
  concepts, groups, and checks of the bank, the insurer, real estate, the broker-dealer, the lender, the finance
  company, the investment fund, and the asset manager. The code holds only those of the bank and the insurer. Metrics are
  part of gold.
- **Concepts without a row.** Rules 4 and 6 of "Layout of a Template" remove rows by a rule.
  `Template::concepts_without_row` names each further concept that is no row and no term of an other
  line. Only the insurer has one: `ShortTermInvestments`. The concept still resolves.
- **Groups.** No template removes a group. Whether a balance sheet is classified is a fact of the
  filing, not of its template. If a filing is not classified, the closed groups `assets` and
  `liabilities` give no derivation and no check for its period of report.
- **Template of a period.** `PeriodTemplates` in `core/period_template.rs` reads the filings with a template whose period of report
  lies within 7 days of the end of the period, as `check_required` does. The newest one,
  in the order of `core/dedup/newest-filing@1`, gives the template and the `classified` flag. A period without such a filing follows "No template".
- **Use.** `check_required` takes the required concepts of the template of each filing.
  `derive_from_closed_groups` takes the groups of the template of each period, and `check_roll_ups` takes
  the groups and the checks. A `TemplateCheck` that fails gives a `RollUpMismatch` finding with the name
  of the check.
- **No template.** A filing or a period without a template gets the 11 core required concepts, the groups of
  `statement::groups()`, and no template check.

### Statement Lines of Each Template

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md) and
> [ADR 0152](../docs/adr/0152-bank-income-groups-are-closed.md). The code holds the concepts of
> "Lines of Every Template", of "Lines of the Bank", and of "Lines of the Insurer", and the required
> concepts, the groups, and the checks of both templates, and the stop rule of "Lines of the Bank".
> It does not hold the negative other check of `assets` and `liabilities` yet.

A statement must name the lines that make up its totals, for every template. The measure is the
**other share**: the part of a total that no named line holds. A new line is worth a concept if it
decreases the other share of a template.

The table gives the median other share of the 10-Ks of fiscal year 2025, first without the lines of
this section and then with them. The base of `Assets` and `Liabilities` is the total. The base of a
cash flow total is the sum of the absolute values of its lines and its other line. For both shares
of a cash flow total, this base includes the lines of this section.

| Template | 10-Ks | `Assets` | `Liabilities` | `InvestingCashFlow` | `FinancingCashFlow` |
| -------- | ----- | -------- | ------------- | ------------------- | ------------------- |
| `bank` | 331 | 94%, then 5% | 100%, then 6% | 29%, then 10% | 55%, then 10% |
| `insurer` | 107 | 96%, then 13% | 100%, then 19% | 13%, then 4% | 23%, then 6% |
| `industrial` | 1,539 | 23%, then 18% | 69%, then 33% | 24%, then 8% | 25%, then 12% |
| `real_estate` | 119 | 96%, then 95% | 100%, then 100% | 100%, then 100% | 16%, then 7% |

The row of `real_estate` leaves out the lines of "Lines of Real Estate". That section, "Lines of the Broker-Dealer",
and "Lines of the Asset Manager" have their own tables, from a later sample.

Each template counts its own lines and the lines of "Lines of Every Template". An amount in two lines decreases the
other share without a new name, so the overlaps count too. The other line is negative here:

| Template | `Assets` | `Liabilities` |
| -------- | -------- | ------------- |
| `bank` | 5 of 331 | 1 of 331 |
| `insurer` | 0 of 107 | 3 of 107 |
| `industrial` | 2 of 1,530 | 17 of 1,253 |
| `real_estate` | 0 of 118 | 0 of 118 |

`assets` and `liabilities` join the groups of the negative other check, for every template (see
"Checks the Tree Gives"). The check reads the one other line of each parent. So it also covers a
balance sheet without current subtotals. Rules 1, 6, and 7 of "Layout of a Template" hold for the
check too. The finding names the parent and each concept that counts in the other line, such as
`LoansNet`. Its confidence is the weakest of these values. An overlap that leaves the other line positive gives no
finding. "Lines of Every Template" names the lines that can overlap.

The target is a median other share of at most 25% for each of the four totals. The bank and the insurer meet it. Real
estate meets it with its planned lines. The asset manager meets it for `Assets` and
`InvestingCashFlow`, and its `Liabilities` are too close to the limit to tell ("Lines of the Asset Manager").
The utility, oil and gas, and health plan templates meet it with their planned lines. `Liabilities` of the health plan is at 24%, close to
the limit. Three cases miss it:

- **Investing cash flow of the broker-dealer.** It is at 26%. "Lines of the Broker-Dealer" says why.
- **Financing cash flow of the asset manager.** It is at 27.5%. "Lines of the Asset Manager" says why.
- **Liabilities of the industrial template.** The rest is debt and other lines that filers tag with
  many concepts.

#### Lines of Every Template

These concepts join the groups of `statement::groups()`, so every company gets them.

| Concept | Group | Weight | Type | Alias list |
| ------- | ----- | ------ | ---- | ---------- |
| `OperatingLeaseAssets` | `non-current-assets` | +1 | balance | `OperatingLeaseRightOfUseAsset` |
| `AccruedLiabilities` | `current-liabilities` | +1 | balance | `AccruedLiabilitiesCurrent` |
| `DeferredRevenue` | `current-liabilities` | +1 | balance | `ContractWithCustomerLiabilityCurrent` |
| `OperatingLeaseLiabilitiesCurrent` | `current-liabilities` | +1 | balance | `OperatingLeaseLiabilityCurrent` |
| `OperatingLeaseLiabilitiesNonCurrent` | `non-current-liabilities` | +1 | balance | `OperatingLeaseLiabilityNoncurrent` |
| `DeferredTaxLiabilities` | `non-current-liabilities` | +1 | balance | `DeferredIncomeTaxLiabilitiesNet` |
| `Acquisitions` | `investing-cash-flow` | −1 | flow | `PaymentsToAcquireBusinessesNetOfCashAcquired` |
| `InvestmentPurchases` | `investing-cash-flow` | −1 | flow | `PaymentsToAcquireInvestments`, then the sum of filed lines |
| `InvestmentProceeds` | `investing-cash-flow` | +1 | flow | `ProceedsFromSaleMaturityAndCollectionsOfInvestments`, then the sum of filed lines |
| `DebtIssued` | `financing-cash-flow` | +1 | flow | sum of filed lines |
| `DebtRepaid` | `financing-cash-flow` | −1 | flow | sum of filed lines |
| `DebtChange` | `financing-cash-flow` | +1 | flow | `ProceedsFromRepaymentsOfDebt`, `ProceedsFromRepaymentsOfShortTermDebt`, `ProceedsFromRepaymentsOfCommercialPaper` |
| `StockIssued` | `financing-cash-flow` | +1 | flow | `ProceedsFromIssuanceOrSaleOfEquity`, `ProceedsFromIssuanceOfCommonStock` |

Each balance sheet concept resolves through its alias rule, such as
`us-gaap/alias/accrued-liabilities@1`.

**Known limit: accrued liabilities can hold another line.** Some filers include the current lease
liability or the deferred revenue in `AccruedLiabilitiesCurrent` and also report it in a note. Then
`current-liabilities` counts the amount twice. If the other line falls below zero, the check reports
a `NegativeOther` finding. On 2026-12-23, 4 of the 105 fixture filings had this finding: Emerson
2025, Amazon 2025, and Procter & Gamble 2025 and 2026.

**Sum of filed lines.** Filers split a cash flow such as debt repaid over several concepts, and no
filer reports all of them. So this line total adds the lines that the filing reports, and it needs at least
one. A line that the filing reports with a concept outside the list lands in the other line. The rule
ID is `us-gaap/total/<standard concept>@1`, and the confidence is `Computed`. The lines are:

| Concept | Lines |
| ------- | ----- |
| `InvestmentPurchases` | `PaymentsToAcquireAvailableForSaleSecuritiesDebt`, `PaymentsToAcquireHeldToMaturitySecurities`, `PaymentsToAcquireMarketableSecurities`, `PaymentsToAcquireShortTermInvestments`, `PaymentsToAcquireEquitySecuritiesFvNi`, `PaymentsToAcquireOtherInvestments`, `PaymentsToAcquireMortgageNotesReceivable`, `PaymentsToAcquireEquityMethodInvestments` |
| `InvestmentProceeds` | `ProceedsFromSaleOfAvailableForSaleSecuritiesDebt`, `ProceedsFromMaturitiesPrepaymentsAndCallsOfAvailableForSaleSecurities`, `ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities`, `ProceedsFromMaturitiesPrepaymentsAndCallsOfHeldToMaturitySecurities`, `ProceedsFromSaleAndMaturityOfMarketableSecurities`, `ProceedsFromSaleMaturityAndCollectionOfShorttermInvestments`, `ProceedsFromSaleOfEquitySecuritiesFvNi`, `ProceedsFromSaleAndCollectionOfMortgageNotesReceivable`, `ProceedsFromSaleAndMaturityOfOtherInvestments` |
| `DebtIssued` | `ProceedsFromIssuanceOfDebt`, `ProceedsFromIssuanceOfLongTermDebt`, `ProceedsFromLinesOfCredit`, `ProceedsFromLongTermLinesOfCredit`, `ProceedsFromIssuanceOfUnsecuredDebt`, `ProceedsFromIssuanceOfSecuredDebt`, `ProceedsFromIssuanceOfSeniorLongTermDebt`, `ProceedsFromIssuanceOfSubordinatedLongTermDebt`, `ProceedsFromNotesPayable`, `ProceedsFromFederalHomeLoanBankBorrowings`, `ProceedsFromShortTermDebt` |
| `DebtRepaid` | `RepaymentsOfDebt`, `RepaymentsOfLongTermDebt`, `RepaymentsOfLinesOfCredit`, `RepaymentsOfLongTermLinesOfCredit`, `RepaymentsOfUnsecuredDebt`, `RepaymentsOfSecuredDebt`, `RepaymentsOfSeniorDebt`, `RepaymentsOfConvertibleDebt`, `RepaymentsOfSubordinatedDebt`, `RepaymentsOfNotesPayable`, `RepaymentsOfFederalHomeLoanBankBorrowings`, `RepaymentsOfShortTermDebt` |

Some lines are above others in the 2026 calculation tree, such as `RepaymentsOfLongTermDebt`
above `RepaymentsOfSecuredDebt`. The table compares two readings, for the filings that report the upper
line and at least one other line of the list. The better reading leaves the smaller other line in the
cash flow total. The remaining filings of each row show no difference.

| Upper line | The sum is better | The upper line alone is better | Rule |
| ---------- | ----------------- | ------------------------------ | ---- |
| `RepaymentsOfLongTermDebt` | 78 | 13 | sum |
| `RepaymentsOfDebt` | 25 | 14 | sum |
| `ProceedsFromIssuanceOfLongTermDebt` | 40 | 23 | sum |
| `ProceedsFromIssuanceOfDebt` | 16 | 7 | sum |
| `PaymentsToAcquireInvestments` | 9 | 7 | alias, because the tree makes it the total |
| `ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities` | 12 | 26 | it replaces its two parts |

- **Replaced parts.** If a filing reports `ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities`
  with a value other than zero, the sum leaves out `ProceedsFromSaleOfAvailableForSaleSecuritiesDebt` and
  `ProceedsFromMaturitiesPrepaymentsAndCallsOfAvailableForSaleSecurities`.
- **Net and gross debt lines.** `DebtChange` is a net flow, and `DebtIssued` and `DebtRepaid` are gross
  flows. 3 filings report a net line and a gross line below it in the tree. In all 3, the total of the
  cash flow fits better with both. So both count, and no rule drops one.
- **Parts in an alias list.** The later concepts of `DebtChange` and `StockIssued` are parts of the
  first. They get `Synonym` also if the filing reports a sibling, such as preferred stock issued. A
  sibling that no other concept maps lands in the other line. If a later filing reports the total, the
  new values cover more than the old ones, and no `Scope` shows it. Amendment 1 of ADR 0151 says why
  the two concepts do not use the part rule
  ([ADR 0151](../docs/adr/0151-statement-lines-per-template.md)).
- **Known limit: the filed total of investments.** `PaymentsToAcquireInvestments` and
  `ProceedsFromSaleMaturityAndCollectionsOfInvestments` win over the sum. Some lines of the sum, such
  as the short-term investments, are not below these totals in the calculation tree. If the filing
  reports the total, they land in the other line.
- **Known limit: an amount counts twice.** This happens where the upper line alone is better. The
  other line then has the wrong sign. For example, the 10-Q of Disney for June 2025 reports the
  long-term debt repaid of 2,969 million USD and, in a note, the debt repaid of 5,497 million USD.
  `DebtRepaid` is 8,466 million USD. The 10-Q of the next year reports only the first line, so
  `DebtRepaid` of the same period becomes 2,969 million USD.
- **Known limit: fourth quarter.** `core/period/q4-from-fy@2` subtracts nine months from the year. If
  the 10-K and the 10-Q report different lines, the two sums cover different lines.

**Sum of the capital expenditures.** `PaymentsToAcquireProductiveAssets` is the total. If the filing does
not report it, `us-gaap/total/capital-expenditures@1` adds the lines that the filing reports
([ADR 0166](../docs/adr/0166-sum-of-the-capital-expenditure-lines.md)):

- **The needed line** is `PaymentsToAcquirePropertyPlantAndEquipment`. Without it, this sum gives no value,
  and the parts total below runs.
- **The other lines** are `PaymentsForSoftware`,
  `PaymentsToDevelopSoftware`, `PaymentsToAcquireSoftware`, `PaymentsToAcquireEquipmentOnLease`,
  `PaymentsToAcquireMineralRights`, and `PaymentsToAcquireOtherProductiveAssets`.
- **Replaced parts.** `PaymentsForSoftware` holds the software that the company develops and the
  software that it buys. If it has a value other than zero, the sum leaves out these two lines.
- **Blocking line.** `PaymentsForDelayedTaxExemptExchange` stops the sum.
- **Intangible assets and crypto assets.** The sum leaves out `PaymentsToAcquireIntangibleAssets` and
  `PaymentForAcquisitionCryptoAsset`, although the calculation tree puts them below the total. They do
  not block the sum. The amounts land in the other line.
- **Known limit: a filed total can hold intangible assets.** So the values of two companies can differ in
  what they cover.
- **Known limit: software inside the intangible assets.** If a filer reports its software as intangible
  assets, the sum leaves that software out. Comcast is such a filer.
- **One line alone** also gets this rule and `Computed`. So the year and the nine months are of one
  kind, even if only the year reports a second line. The fourth quarter then gets a value.
- **Known limit: fourth quarter.** If only the year reports a second line, the fourth quarter holds that
  line for the whole year. It is too high if the filer paid a part of it in an earlier quarter. The sum of
  the four quarters equals the year.
- **Known limit: a line in a note.** If a filer reports a line only in a note, and property and
  equipment already holds the amount, the sum counts it twice.
- **Known limit: segments.** The sum runs on each segment. A segment that reports only property and
  equipment gets that value, so the segments can add up to less than the company.

**Parts total of the capital expenditures.** Some filers report no
`PaymentsToAcquirePropertyPlantAndEquipment`. They report their whole purchases of property and equipment
with an element below it in the calculation tree. For these filings,
`us-gaap/parts-total/capital-expenditures@1` adds the parts ([ADR 0173](../docs/adr/0173-capital-expenditures-from-the-parts-of-property-and-equipment.md)):

- **The needed parts** are `PaymentsToAcquireOtherPropertyPlantAndEquipment`,
  `PaymentsToAcquireMachineryAndEquipment`, `PaymentsForCapitalImprovements`,
  `PaymentsToAcquireFurnitureAndFixtures`, and `PaymentsForConstructionInProcess`. At least one needs a
  value.
- **The other lines** and the replaced parts are those of the sum above.
- **Only without the line.** If the filing reports property and equipment or the total without dimensions
  in any period, the sum gives no value. A 10-Q can report property and equipment only for the year to
  date, and a part in a note for the quarter. A value of a segment stops the sum only if it is above the
  sum in the same period.
- **Blocking lines.** The sum gives no value next to the net of the payments and the proceeds. It also
  gives none next to purchases of aircraft, oil and gas properties,
  mines, timberlands, water systems, land, buildings, or real estate. Such a line shows that the parts are
  not the whole.
- **Weakest kind.** The sum knows only some of the parts. So a newer sum also gives way to an equal or higher line total of an
  older filing (see "Weaker Value of a Newer Filing").
- **An element of the filer.** The sum gives no value if the filing reports another purchase under an element
  of the filer, with a value other than zero in any period. A balance or a value with another unit does not
  count, and a value of a segment counts only for its own period. The name of such an element starts with `Payment`
  or contains `Procurement`, and contains one of the words of `own_payment_words`, such as `Software`.
- **Known limits of the words.** An own element with another name does not stop the sum, and the sum is then
  too low. `Property` also matches a purchase of intellectual property, `Equipment` matches the repayment of
  an equipment loan, and `ServicesAgreement` matches a fee for services. The sum then gives no value, although it is right.

**Flow parts.** Some filers report no cash flow total, only the flow of the continuing and the flow of the discontinued
operations. `core::flow_part` gives such a filing the total of the operating, the investing, or the financing cash flow
([ADR 0182](../docs/adr/0182-a-cash-flow-total-from-its-two-filed-parts.md)). It runs after tiers 1 and 2, before the line sum. A total with a
candidate, blocked or not, stays as it is, unless "Total of the continuing operations" replaces it.

- **Linkbase.** If the calculation linkbase of the filer adds both flows up to one parent, `us-gaap/proven-sum/<flow>@1` gives
  their sum with the confidence `Computed`. If it places the discontinued flow below the continuing flow,
  `us-gaap/proven-part/<flow>@1` gives the continuing flow with the confidence `Synonym`. If two roles differ, it proves
  nothing.
- **Change in cash.** If the linkbase proves nothing, the flows and the effect of exchange rates must give the net change in
  cash, within the rounding. If they match it only with the discontinued flows, the total is the sum. If they match it only
  without them, this proves nothing, because a filer can reconcile only the continuing cash.
- **Contradiction.** If the linkbase places the discontinued flow below the continuing flow, but the flows match the change in
  cash only with both, the total stays empty.
- **No proof.** The total stays empty.
- **Total of the continuing operations.** Some filers give the continuing flow the element of the total. The rule replaces
  this filed value with its sum with the discontinued flow, `us-gaap/proven-sum/<flow>@1`. Each discontinued flow other than
  zero must have a filed total, and no conflict blocks it. The totals, the effect of exchange rates, and all discontinued
  flows must give the change in cash. No selection of the discontinued
  flows without the flow of this total can also give it. If the linkbase adds a total and its discontinued flow up to one
  parent, only the selections with this flow count. If a role of the linkbase places a
  discontinued flow below its total, all filed totals of the period stay. In 0001618755-26-000009, the operating cash flow
  is 1,714 - 100 = 1,614 million USD.
- **Discontinued flow of the filer.** Some filers report a discontinued flow with another element, for example an element
  of their own. The line stands for the flow of its activity if a label names the activity and the discontinued
  operations, and holds no word outside `DISCONTINUED_FLOW_WORDS`. The filing must not report the element of the rule. A
  line that already gives a cash flow total does not count as such a line. If two lines have such a label, or the labels
  of the line name two activities, the line does not count. The line needs the same proof as the element of the rule. In
  0000085961-26-000007, the operating cash flow is 2,594 - 1 = 2,593 million USD.

  If the filing reports no total and the line has an element of the filer, the part rule already gives the continuing flow.
  Then only the change in cash can correct it. `NetCashProvidedByUsedInDiscontinuedOperations` stops the part rule, so the
  linkbase can also prove its sum.
- **Known limit.** The label counts only if the calculation linkbase has the line, because the reader keeps no other labels.
- **Effect of exchange rates that a note repeats.** A filer can report the effect in the cash flow statement and again in a
  note, as the effect on disposal groups. The part rule then gives no `ExchangeRateEffect`. `core::proven_part` takes the
  effect of the statement if all of these conditions hold:
  - A sum of the filer adds it to the change in cash with the weight 1, and the lines give the filed change.
  - No sum of the filer adds the effect on disposal groups with a value.
  - No other line of the sum with a value is or holds an effect, by its name or by the sums of the filer below it.

  So Plains All American Pipeline, which adds both effects, gets no value from this rule. In 0001618755-26-000009, the effect
  is 16 million USD, and the change in cash then proves the operating cash flow
  ([ADR 0188](../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md), Amendment 4).
- **Registry.** The rules come from the trait `FlowPartRules`. A registry without them gives no total from flow parts.

**Filed sum of the capital expenditures.** After the rules above, `core::filed_sum` reads
the calculation linkbase of the filer ([ADR 0177](../docs/adr/0177-capital-expenditures-from-the-filed-sums.md)). Its sum
decides before the elements. The caller
passes its arcs. Without arcs, the rule gives nothing. Only the state `StandardizeFiling` of the crate `sec` calls it. The arcs come
from the `cal` rows of a Notes filing or from the calculation file of an instance filing.

- **Proof.** The lines of an investing total, each times its weight, must give the filed value of the total. The
  difference is at most the sum of half a unit of the last place of each value. A line without a value counts as 0,
  and at least one line needs a value. A line with a conflict proves nothing.
- **Lines filed as cash in or cash out.** For some filers, the lines of the investing total add up only without their weights, as
  for Sonic Automotive, which reports its purchases below zero. The sign of each value then gives the direction of its cash.
  If the lines also add up with their weights, the weights decide. A total that adds up only from its subtotal for continuing
  operations is no such proof. This case needs a counted line, so it never gives a zero (Amendment 6 of the same ADR).
- **Some cash out filed below zero.** Other filers report only some of the subtracted lines below zero, as Olin does. If the lines
  add up neither with nor without the weights, each subtracted line lowers the cash, whatever its sign. A subtotal that adds up as
  the filer reports it keeps its weights. This case also needs a counted line (Amendment 11 of the same ADR).
- **Lines filed only by member.** If the values without dimensions give no result, each line without a value takes the sum of its
  members on one axis (`core::member_total`). The proof then shows that the members are the whole line. A total never takes
  such a sum. Each member adds half a unit of its last place to the allowed difference.
- **A subtotal without a value.** If the filed values give no result, and the investing total has one line only, that line can take
  the value of the total. Its own lines must give this value, with their members if a line has no value.
- **The own line of the filer.** The label of a counted line can be only "Capital expenditures" or "Capital
  expenditures, net". Then the lines next to it that count only through the word `realestate` do not count, and neither
  do the lines below them. If the filer's own line stands below such a line, the rule applies to each line there on its
  own. The filer shows the real estate as an investment. The structure of the statement decides, so the rule holds in
  every period of the filing ([ADR 0177](../docs/adr/0177-capital-expenditures-from-the-filed-sums.md), Amendment 4).
- **Whole statement.** If the filing reports no investing total, or 0 with no line other than 0, the sum with the
  operating cash flow as a line takes the place of the investing total.
- **Labels.** A name that counts only through a word of `general`, such as `productiveasset`, does not say what the filer
  bought. If a label of the filer has a word of `other_purchases` and no label names a counted line, the line does not count. A label
  with a word of `general` repeats the name of the element, so it names no other purchase. The
  caller passes the labels as `LineLabels`: from the `pre` rows of the statements, from the label file, or
  from the schema of a filer without a label file.
- **Unclear names.** If the filing has no value of any rule for the period, `LineWords::sort_unclear` reads more about each
  line with an unclear name. A counted word before "net of", "excludes", or "excluding" counts, because the rest of the name
  says only what the amount leaves out. Otherwise the words for labels sort the name and the labels: a counted word
  counts the line, and a word of `other_labels`, such as `trustaccount`, leaves it out. A label with a word of `unclear` or
  `unclear_labels`, such as `other`, says nothing clear, so another label can still count the line. A label with a word of
  `unclear_labels` or `possible_purchases`, such as `miners` or `computer`, stops the zero, whatever another label says. A
  word of `vague_labels`, such as `other`, that the name also has does not stop it, because a label file can repeat the name.
  If the label also has a counted word, it stops the zero. So does a label with a counted word that the name lacks. The name
  also lacks a word that it has only inside another asset, such as `realestateloan`, or after "net of". A counted word next to a word of `possible_purchases` still counts. This fills only a gap, so it changes no value (Amendment 7 of the same ADR).
- **No investing section.** Some statements have no investing section. If the steps above give no value and the other flows give the
  net change in cash, the value is zero, with the rule of the empty statement. `core::cash_balance` tests the flows. A value that
  only a member has counts too. Three kinds of values other than zero stop the zero (Amendment 9 of the same ADR):
  - An investing total, or any line below one.
  - A line of the whole statement that can count, at any depth, without the lines of the other sections.
  - An element with the name of a payment for a counted line, such as `PurchaseOfMachinery`.
- **Lines.** `CAPITAL_EXPENDITURES_WORDS` sorts the name of each line as counted, not counted, or unclear. A
  name that starts like cash in decides only for a line that is cash in. A line that is
  not counted gives way to its own lines if these are proven. A counted line does the same if its own
  lines split it into a counted purchase and the proceeds of a sale. A purchase that is not counted, such as one of
  intangible assets, also splits it, if every own line is clear. For proceeds, the rule also checks the name, because the
  lines below a purchase can deduct debts that the buyer assumed. An assumed debt is not cash. The lines of the operating and the financing cash flow
  are no lines of the statement here.
- **`us-gaap/filed-sum/capital-expenditures@1`** adds the counted lines that are cash out. It replaces a candidate of the
  rules above with another value or with a conflict. It replaces a higher value even if a line of the
  statement is unclear.
- **Confirmed value.** If a candidate of the rules above has the same value as the filed sum, within the rounding, it
  stays, and the kind of its rule gets the start `confirmed-`, as in `us-gaap/confirmed-total/capital-expenditures@1`.
- **`us-gaap/none-reported/capital-expenditures@1`** gives 0 and names no inputs. It replaces a candidate only if the
  rule leaves out each input, by its labels or because of the own line of the filer. It needs a proven sum with no
  counted line and no unclear line, or the balance of the other flows ("No investing section" above). A counted line that is cash out below any investing sum or whole statement of the
  filing stops it, also if that sum proves nothing.
- **Registry.** The rules come from the trait `FiledSumRules`. A registry without them gives no filed sum.
- **Across filings.** A filed sum and a confirmed value win over every other value, unless a newer value is higher. The
  zero is the weakest value. In a fourth quarter, two confirmed values fit, whatever their kinds. Nine months with none
  reported fit every year. A year with none reported fits only nine months with none reported.

#### Lines of the Bank

A filing that reports a concept of this table gets its value, whatever its template.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `OperatingInterestIncome` | Interest income | `net-interest-income` | +1 | flow | `InterestAndDividendIncomeOperating`, `InterestIncomeOperating` |
| `OperatingInterestExpense` | Interest expense | `net-interest-income` | −1 | flow | `InterestExpenseOperating`, `InterestExpense` |
| `NetInterestIncome` | Net interest income | `bank-revenue` | +1 | flow | `InterestIncomeExpenseNet` |
| `NoninterestIncome` | Noninterest income | `bank-revenue` | +1 | flow | `NoninterestIncome` |
| `ProvisionForCreditLosses` | Provision for credit losses | `bank-pretax-income` | −1 | flow | the difference below, then `ProvisionForLoanLeaseAndOtherLosses` |
| `NoninterestExpense` | Noninterest expense | `bank-pretax-income` | −1 | flow | `NoninterestExpense` |
| `CompensationExpense` | Salaries and benefits | `noninterest-expense` | +1 | flow | `LaborAndRelatedExpense` |
| `OccupancyExpense` | Occupancy | `noninterest-expense` | +1 | flow | `OccupancyNet` |
| `CashAndDueFromBanks` | Cash and due from banks | `bank-cash` | +1 | balance | `CashAndDueFromBanks` |
| `InterestBearingDepositsInBanks` | Interest-bearing deposits in banks | `bank-cash` | +1 | balance | `InterestBearingDepositsInBanks` |
| `DepositsOutsideCash` | Interest-bearing deposits in banks | `bank-assets` | +1 | balance | None. The candidate of the line above, if the cash leaves the deposits out |
| `AvailableForSaleSecurities` | Securities available for sale | `bank-assets` | +1 | balance | `DebtSecuritiesAvailableForSaleExcludingAccruedInterest`, `AvailableForSaleSecuritiesDebtSecurities` |
| `HeldToMaturitySecurities` | Securities held to maturity | `bank-assets` | +1 | balance | `DebtSecuritiesHeldToMaturityExcludingAccruedInterestAfterAllowanceForCreditLoss`, `HeldToMaturitySecurities` |
| `LoansNet` | Loans, net of the allowance | `bank-assets` | +1 | balance | `FinancingReceivableExcludingAccruedInterestAfterAllowanceForCreditLoss`, `LoansAndLeasesReceivableNetReportedAmount`, `NotesReceivableNet` |
| `Deposits` | Deposits | `bank-liabilities` | +1 | balance | `Deposits`. Part: `DepositsDomestic`, other part `DepositsForeign` and each concept below it |
| `LoansOriginatedNet` | Net change in loans | `bank-investing-cash-flow` | −1 | flow | `PaymentsForProceedsFromLoansAndLeases`, `PaymentsForProceedsFromLoansReceivable` |
| `DepositsChange` | Net change in deposits | `bank-financing-cash-flow` | +1 | flow | `IncreaseDecreaseInDeposits` |

The groups of the bank template:

| Group | Kind | Parent | Start | Closed |
| ----- | ---- | ------ | ----- | ------ |
| `net-interest-income` | breakdown | `NetInterestIncome` | | yes |
| `bank-revenue` | breakdown | `Revenue` | | yes |
| `bank-pretax-income` | step | `PretaxIncome` | `Revenue` | yes |
| `noninterest-expense` | breakdown | `NoninterestExpense` | | no |
| `bank-cash` | breakdown | `CashAndEquivalents` | | no |
| `bank-assets` | breakdown | `Assets` | | no |
| `bank-liabilities` | breakdown | `Liabilities` | | no |
| `bank-investing-cash-flow` | breakdown | `InvestingCashFlow` | | no |
| `bank-financing-cash-flow` | breakdown | `FinancingCashFlow` | | no |

- **Required concepts:** `NetInterestIncome`, `NoninterestIncome`, `NoninterestExpense`, and
  `Deposits`.
- **Provision.** The provision is `InterestIncomeExpenseNet` less
  `InterestIncomeExpenseAfterProvisionForLoanLoss`, with the rule
  `us-gaap/total/provision-for-credit-losses@1`. So a line total can subtract a line. Both lines need
  a value. This line total runs before the alias list, unlike the one of `Revenue`. The
  difference is what the filing takes from its income. `ProvisionForLoanLeaseAndOtherLosses` can
  cover another amount: it differs in 12 of 177 filings. With the difference first,
  `bank-pretax-income` holds in 271 filings, and with the element first, in 260. The difference has
  the confidence `Computed`, also if the filed element agrees.
- **Elements for loans only are no alias of the provision.** With elements such as
  `ProvisionForLoanLossesExpensed`, 47 of 297 filings differ from the difference.
- **`NoninterestIncomeOtherOperatingIncome` is no alias of `NoninterestIncome`.** 184 of the 331
  banks report it as one line of noninterest income. BancPlus reports its total with it.
- **`InterestExpense` and `InterestExpenseOperating` serve two concepts.** Both are aliases of
  `OperatingInterestExpense`. The first is also the alias of the standard concept
  `InterestExpense`, and the second is a part of it
  ([ADR 0153](../docs/adr/0153-interest-expense-of-banks-and-insurers.md)). The layout of a bank
  shows only `OperatingInterestExpense`.
- **Bank cash.** If a bank reports no total, its closing cash decides (see "The closing cash of a bank"). Without that proof,
  the sum of both children is `CashAndEquivalents` if the bank reports both and no blocking line ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md)). If
  `CashAndEquivalents` has no value, its two children take its place under `Assets`, because a parent
  without a value is transparent. If the cash leaves the deposits out, they are a line of `Assets`.
- **No deposit check.** `Deposits` at most `Liabilities` holds in all 325 filings with both. The
  rule `us-gaap/template/deposits@1` tests it before it assigns the template.

**Closed groups of the bank.** On the 331 10-Ks, `net-interest-income` holds in all 295 filings with
every member. `bank-revenue` holds in 292 of 313, and `bank-pretax-income` in 271 of 295. In 21 of
these 24 failures, `Revenues` is not net revenue (see "Known limits" below). The members in million
USD:

| Filing | `NetInterestIncome` | `NoninterestIncome` | `Revenue` | Provision | `NoninterestExpense` | `PretaxIncome` |
| ------ | ------------------- | ------------------- | --------- | --------- | -------------------- | -------------- |
| JPMorgan Chase 2025 | 95,443 | 87,004 | 182,447 | 14,212 | 95,640 | 72,595 |
| Regions Financial 2025 | 4,991 | 2,535 | 7,526 | 470 | 4,313 | 2,743 |
| Banner 2025 | 587.919 | **72.814** | **660.733** | 13.045 | 408.774 | 238.914 |
| BancPlus 2025 | 269.123 | **69.777** | **338.900** | 5.728 | 228.424 | 104.748 |
| Central Plains Bancshares, March 2026 | **18.674** | 2.667 | **21.341** | **0.306** | 16.044 | 4.991 |
| Metro Bancorp 2014 | 97.803 | **29.721** | **127.524** | 6.750 | 90.548 | 30.226 |
| Franklin Financial, September 2014 | 26.381 | **20.880** | **47.261** | 9.942 | 20.103 | 17.216 |

A bold value is derived. Each derived value equals the amount on the statement of the filing, which
the filer tags with its own concept or with a wrong one.

**Rules for the derivation.** The three groups derive as "Derivation From a Closed Group" says, with
two more rules:

1. The order is `net-interest-income`, `bank-revenue`, `bank-pretax-income`.
2. If one of these groups fails its check, each closed group that shares a member with it derives
   nothing. The rule holds in each pass, with the values
   derived so far. It stops a wrong `Revenue` from spreading. For example, Zions files a `Revenue`
   of 662 million USD, and `bank-revenue` fails. So `bank-pretax-income` derives nothing.

Only the three groups above stop another group. They also stop `gross-profit`, which starts from
the same `Revenue`. So the three groups run before `gross-profit` in each pass. A failed
`gross-profit` stops no group
([ADR 0152](../docs/adr/0152-bank-income-groups-are-closed.md), Amendment 1). `failed_inputs` in `core/closed_group.rs` decides whether a group fails, for the
derivation and for `check_roll_ups`. So the group that stops another one also gets a
`RollUpMismatch` finding.

To test the groups, each filed value was removed and derived again. The result equals the filed value in 278 of 281 cases for `NoninterestIncome`, 304 of 306
for `NetInterestIncome`, and 270 of 273 for `PretaxIncome`. The 495 10-Ks of fiscal year 2014 agree:
`bank-pretax-income` holds in 423 of 447.

**A calculation can prove the net income of the parent.** Some filers report no `NetIncomeLoss`, only the net income
available to common shareholders. This amount is the net income of the parent if the filer subtracts only amounts of
the owners of its subsidiaries. `core::proven_part::add_proven_parts` checks three points in one sum of the calculation
linkbase:

- The sum adds the net income with its whole value.
- Each other line with a value names a noncontrolling interest, a minority, or a subsidiary, in its name or in a label.
- The lines give the filed value, within the rounding.

A line of preferred stock counts only if a text names a subsidiary. WEC Energy is an example, with "Preferred stock dividends of
subsidiary". A preferred dividend of the parent stops the rule. So does a line of accretion, redemption, an adjustment, a repurchase, a
deemed dividend, participating securities, or dilution. Such an amount is no share of the net income, or the owners of the parent also
have a part of it. The adjustment of a redeemable noncontrolling interest is the exception. The net income of the parent is the amount
after it. A text with ordinary, common, class A, or "possible redemption" stops the exception, because the shares of the parent then have a part of the
amount. FirstService is an example, with "Non-controlling interest redemption increment". A line of temporary equity counts only if a text names a noncontrolling or minority interest, because the
redeemable shares of the parent are also temporary equity. The value can differ from the net income less the filed noncontrolling interest, because that interest can leave
out some owners ([ADR 0193](../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md)).

Two other lines can take the place of the net income available to common shareholders with the same proof. They are
`NetIncomeLossAttributableToParentDiluted` and the only line that the filer named itself. The name of that line starts with
`NetIncome` and names no continuing or discontinued operations. No text of it names other owners. The sum must subtract an
amount of other owners (Amendment 2 of the same ADR).
A line whose name says diluted and not basic also needs a sum that adds no line to the net income. Otherwise the sum can hold the share of
partners who can convert their units. A line of the filer needs such a sum too if the period has no value
for `ProfitLoss`.

The proven amount also replaces a filed `NetIncomeLoss` that holds the net income of all owners (Amendment 1 of the same ADR). That
is so if `ProfitLoss` has exactly the same value, or if the filing has no value for `ProfitLoss` and the sum starts from `NetIncomeLoss`. If
`ProfitLoss` has another value, the filed `NetIncomeLoss` stays. For example, Olin reports 452.0 million USD for 2023 with both
elements, and 460.2 million as the income of its shareholders. The replaced amount becomes the `NetIncome` if that concept has no
candidate.

A replacing value and a filed `NetIncomeLoss` give no fourth quarter, because the filed one can hold the net income of all owners.
`core::dedup::Coverage` holds this rule. For a period that ends at most 371 days before or after one with a replacing value, a missing
noncontrolling interest does not count as zero. So `core/roll-up` does not give the net income of all owners to the parent there. If the
period has a net income of the parent of another kind, the interest still counts as zero, so `NetIncome` keeps its value.

**A calculation can prove the equity of the parent.** Some filers report no `StockholdersEquity`, only a line with a name of
their own. WEC Energy is an example, with "Total common shareholders' equity". `core::parent_equity::add_parent_equity` checks
two sums in one role of the calculation linkbase. Both must give their filed value, within the rounding:

- The line adds the retained earnings. No line of its sum with a value names other owners, in its name or in a label. None has a name
  of a debt, a liability, or temporary equity.
- A sum adds the line. Next to it stand only totals of the liabilities and lines of other owners, as for the net income.

If a line of the first sum has no value, only the second sum must give its filed value. For example, Full Truck Alliance reports its
common stock only per class of shares. The second sum must then add a noncontrolling interest with the weight 1 and a value other than
zero. A debt, a liability, or temporary equity does not count as this interest. The retained earnings must have a value. The line without a value must not name other owners, a debt, a liability, or temporary
equity (Amendment 1 of the ADR below).

So a line next to treasury stock or to preferred stock of the parent does not count, because it is only a part of the equity.
A redeemable interest "at redemption value" next to the line stops the rule too. The exception for the net income does not hold here.
The rule only fills a gap, and if two lines pass, neither counts
([ADR 0194](../docs/adr/0194-the-equity-of-the-parent-from-a-line-of-the-filer.md)).

**`PretaxIncome` gets one more part.**
`IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic` counts if the filing reports no
`IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign`. It comes after the existing part. A
filing with the alias or the existing part does not reach it, also if
`IncomeLossFromEquityMethodInvestments` blocks the existing part. An existing part of zero is the
exception: if it is blocked, the domestic amount counts. In the sample, 15 filings of all templates
reach it. In the 14 that report tax and net income, the value less tax equals net income.
Banner is one of the 15. The rule ID is `us-gaap/part/pretax-income@2`.
`IncomeLossFromEquityMethodInvestments` blocks the existing part, but not the domestic amount alone
([ADR 0162](../docs/adr/0162-domestic-pretax-income-next-to-equity-method-income.md)).

**A calculation can prove a blocked part of `PretaxIncome`.** The filer taxes the existing
part itself if one sum of its calculation linkbase adds the part and subtracts the income tax. Both must have their
whole value. The lines must give the filed value of the sum, within the rounding. In the order of the linkbase, the part
must be the only line with a value before the tax. Two cases need no order (Amendment 3 of the ADR below). In the first, no other line of the
sum has a value, as for Caterpillar. In the second, each label of the filer with the word `before` names the tax first.
Fiserv uses "Income before income taxes and income from investments in unconsolidated affiliates". The part then counts with the rule
`us-gaap/proven-part/pretax-income@2`, and the income of equity method investments lands in the line "Other items after
tax". `core::proven_part::add_proven_parts` holds the rule
([ADR 0185](../docs/adr/0185-the-tax-line-proves-a-pretax-income-part.md)).

**The income statement wins over the tax note.** A filer can report two pretax incomes: one in its income statement, and one in its tax
note with the income of equity method investments. The proven part replaces the filed total if both values differ by more than the rounding. The total
stays if a sum of the filer subtracts the income tax from a total of the pretax income. For example, Advanced Micro Devices shows
4,140 million USD for 2025 in its income statement, and 4,166 million in its tax note (0000002488-26-000018). A line that the
filer names itself and a standard element with another meaning never replace a filed total (Amendment 4 of the same ADR).

If the filing does not prove this part, a line that the filer names itself can take its place, as for Oracle and
McDonald's. It needs the same proof, and its name must hold `BeforeIncomeTaxes`, with no gain or loss after
these words.
A gain or a loss with a value in the sum of the tax also stops the line. The rule does not see one in a sum above, unless
the name of the line says it. If two lines of the filer pass the proof, neither counts (Amendment 2 of the same ADR).

If no such line counts, a standard element with another meaning can take the place, as for PayPal and Phillips 66. It must be
the only line of the filing that passes the proof, with no gain or loss in the sum. Each label of the filer with
the word `before` must say that it is the income before the income tax, such as "Income before income taxes". A label that names something else after `before`,
such as "and other items", does not count. A noncontrolling interest can stand there, because the pretax income always holds
it. An investment income does not count, because a fund leaves the gains on its investments out of it. The label of the
taxonomy decides only if the filer has no label of its own (Amendment 3 of the same ADR).

**A filed `PretaxIncome` can have the wrong sign.** Some filers give a loss in the tax note as a positive amount. Arbe Robotics
reports 46,421 thousand USD for 2025, next to an operating loss and a net loss (0001213900-26-035653).
`core::wrong_sign::reverse_wrong_signs` runs after the proven part and reverses the sign if both of these hold:

- The operating income and the net income have the other sign.
- The reversed amount less the income tax is the net income, within the rounding and within 1% of the amount.

The value then has the rule `us-gaap/reversed-sign/pretax-income@1`, or `@2` for a part. A filing without an operating income
keeps its value, because the net income can be the wrong one
([ADR 0217](../docs/adr/0217-two-lines-reverse-the-sign-of-a-pretax-income.md)).

**A filed `ExchangeRateEffect` can have the wrong sign too.** HUYA reports -7,685 thousand CNY for 2024. Its cash flows add up to
668,147 thousand, and its cash grows by 675,832 thousand (0001104659-26-048944). The same function reverses the sign if all of
these hold:

- The filing reports the three cash flows, and the `CashAndRestrictedCash` at the start and at the end of the period.
- The flows plus the reversed effect are the change between the balances, within the rounding and within 1% of the effect.
- The flows plus the filed effect are not this change.
- A filed `NetChangeInCash`, if there is one, is the change between the balances.

The value then has the rule `us-gaap/reversed-sign/exchange-rate-effect@1` (Amendment 1 of the same ADR).

**A filing can prove that it reports no `OperatingIncome`.** Many filers subtract all costs from the revenue in one step.
Johnson & Johnson and Exxon Mobil are examples. The empty value is then right. `core::unreported_line::find_unreported_lines`
gives a `Finding::NotReported`, and never a value. A **result** is a sum of the calculation linkbase that a revenue adds to
and another line lowers. The proof has four parts:

- No fact of the filing is an operating income, for any period and in any dimensions.
- At least one result with a label is the pretax income, or comes after it. A line of the filer is also the pretax income if
  a sum holds only this line and subtracts the income tax.
- No role has another result, apart from the gross profit and a net revenue. Such a result can be the operating income under
  another name.
- No label of a sum names an operating result, such as "Income from operations". The same holds for each line
  below the pretax income or below a result after it.

A filing without a calculation linkbase or without labels proves nothing, so its empty value has no reason
([ADR 0211](../docs/adr/0211-a-filing-proves-that-it-has-no-operating-income.md)).

**A filing can prove that it reports no earnings per share.** A company whose shares all belong to one parent, such as Qwest, reports
none. `core::unreported_per_share::find_unreported_per_share` gives a `Finding::NotReported` for the basic and for the diluted
amount. The proof has three parts (Amendment 2 of the same ADR):

- A sum of the calculation linkbase has the net income as its total or as a line, so the filing holds the statements.
- No fact is an income per share or per unit, for any period and in any dimensions. The name of the element decides.
- No fact is an average number of shares or units.

**A filing can prove that it has no cash other than restricted cash.** Sabine Pass Liquefaction and Antero Resources are examples.
`core::unreported_cash::find_unreported_cash` gives a `Finding::NotReported` for `CashAndEquivalents`. The proof has two parts
(Amendment 3 of the same ADR):

- The filing names no other cash. No fact at an instant has an element that starts with `Cash` or is a part of the cash, apart from the
  closing cash with restricted cash. Apart from restricted cash, no line of the total assets or the current assets has the word
  "cash" in its name.
- At each date of the balance sheet, the lines with restricted cash add up to the closing cash, within the rounding. If one of
  these dates has no closing cash, the filing proves nothing.

The name of a line with restricted cash starts with `RestrictedCash`. A name or a label ends the proof if it has the word "cash"
before "restricted" or without it. It also ends the proof if it negates "restricted", as in "unrestricted". So "Cash, restricted"
also ends it, although it names no free cash.

**A bank shows no `OperatingIncome`.** Its elements mean something else in the filing of a bank.
Banner tags its noninterest income as `OperatingIncomeLoss`, Peoples Bancorp its pretax income, and
MDB Capital its revenue. The layout rule below leaves the line out.

**Known limits:**

- 21 of the 313 10-Ks with every member of `bank-revenue` report a `Revenues` that is not net
  revenue: gross revenue with the interest income, or an amount of a note. Zions reports 662 million
  USD next to a net revenue of 3,385 million USD. `Revenue` keeps the filed value, and the
  `RollUpMismatch` finding of `bank-revenue` names it.
- MDB Capital gets no `Revenue`. It is the holding company of a broker-dealer and reports no net
  interest income. The bank template is wrong for it: it tags a deposit that it paid, an asset
  of 2.0 million USD, as `Deposits`, which is 63% of its liabilities.
- Arrow Financial and New Peoples Bankshares report too few members in their 10-Ks of 2025, so their
  `Revenue` stays open for that year.
- 5 of 331 banks report an amount in two lines of the balance sheet, so the lines are more than
  `Assets`. No check finds them yet. The planned negative other check of `assets` covers them (see
  "Statement Lines of Each Template").
- If `Revenue` is wrong and `bank-revenue` and `bank-pretax-income` each lack a member, no check can
  fail. The derived members are then wrong, with no finding. The same holds for a `Revenue` that
  `gross-profit` derives from a filed `GrossProfit` and `CostOfRevenue`.
- `Deposits` has no value for a filing that reports no total and splits its deposits into lines, such
  as `DepositsDomestic` next to `DepositsForeign`. The template rule adds these two lines, so the
  filing can still have the template `bank`.
- `HeldToMaturitySecurities` can hold the amount before the allowance. Its second alias is that amount,
  and it counts if the filing does not report the first. The list does not hold
  `DebtSecuritiesHeldToMaturityAmortizedCostAfterAllowanceForCreditLoss`.
- `PretaxIncome` from the domestic amount is too low for a filer that leaves the income of equity
  method investments out of its split by country, as Air Products does. It reports the alias, so its
  own value is right.
- `AvailableForSaleSecurities` has no value for a filing that reports only the element
  `AvailableForSaleSecurities`, which is deprecated since 2023. That element can also hold equity
  securities.

#### Lines of the Insurer

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `PremiumsEarned` | Premiums earned | `insurer-revenue` | +1 | flow | `PremiumsEarnedNet` |
| `NetInvestmentIncome` | Net investment income | `insurer-revenue` | +1 | flow | `NetInvestmentIncome`, `InvestmentIncomeNet`. One approved extension concept (see "Line Sum") |
| `CustomerRevenue` | Revenue from customers | `insurer-revenue` | +1 | flow | `RevenueFromContractWithCustomerExcludingAssessedTax`, `RevenueFromContractWithCustomerIncludingAssessedTax` |
| `LeaseIncome` | Lease income | `insurer-revenue` | +1 | flow | `LeaseIncome`. Part: `OperatingLeaseLeaseIncome`, only if the filing reports no `NetInvestmentIncome` and no `InvestmentIncomeNet`. Other parts: `DirectFinancingLeaseLeaseIncome`, `SalesTypeLeaseLeaseIncome` |
| `BenefitsLossesAndExpenses` | Total benefits, losses, and expenses | `insurer-pretax-income` | −1 | flow | `BenefitsLossesAndExpenses`, `CostsAndExpenses` |
| `PolicyholderBenefitsAndClaims` | Benefits and claims | `benefits-losses-and-expenses` | +1 | flow | `PolicyholderBenefitsAndClaimsIncurredNet`, `LiabilityForUnpaidClaimsAndClaimsAdjustmentExpenseIncurredClaims1` |
| `PolicyAcquisitionCostAmortization` | Amortization of policy acquisition costs | `benefits-losses-and-expenses` | +1 | flow | `DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1`, `DeferredPolicyAcquisitionCostAmortizationExpense` |
| `InterestCreditedToPolicyholders` | Interest credited to policyholders | `benefits-losses-and-expenses` | +1 | flow | `InterestCreditedToPolicyholdersAccountBalances` |
| `Investments` | Total investments | `insurer-assets` | +1 | balance | `Investments` |
| `PremiumsReceivable` | Premiums receivable | `insurer-assets` | +1 | balance | `PremiumsReceivableAtCarryingValue`, `PremiumsAndOtherReceivablesNet` |
| `ReinsuranceRecoverables` | Reinsurance recoverables | `insurer-assets` | +1 | balance | `ReinsuranceRecoverables`, `ReinsuranceRecoverablesOnPaidAndUnpaidLosses` |
| `DeferredPolicyAcquisitionCosts` | Deferred policy acquisition costs | `insurer-assets` | +1 | balance | `DeferredPolicyAcquisitionCosts` |
| `SeparateAccountAssets` | Separate account assets | `insurer-assets` | +1 | balance | `SeparateAccountAssets` |
| `UnpaidClaims` | Unpaid claims and claim expenses | `insurer-liabilities` | +1 | balance | `LiabilityForClaimsAndClaimsAdjustmentExpense` |
| `FuturePolicyBenefits` | Future policy benefits | `insurer-liabilities` | +1 | balance | `LiabilityForFuturePolicyBenefits`. Part: `LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense`, other part `LiabilityForClaimsAndClaimsAdjustmentExpense` |
| `UnearnedPremiums` | Unearned premiums | `insurer-liabilities` | +1 | balance | `UnearnedPremiums` |
| `PolicyholderFunds` | Policyholder account balances | `insurer-liabilities` | +1 | balance | `PolicyholderContractDeposits`, `PolicyholderFunds` |
| `SeparateAccountLiabilities` | Separate account liabilities | `insurer-liabilities` | +1 | balance | `SeparateAccountsLiability` |
| `PolicyholderDeposits` | Deposits of policyholders | `insurer-financing-cash-flow` | +1 | flow | `AdditionsToContractHoldersFunds`, `ProceedsFromAnnuitiesAndInvestmentCertificates` |
| `PolicyholderWithdrawals` | Withdrawals of policyholders | `insurer-financing-cash-flow` | −1 | flow | `WithdrawalFromContractHoldersFunds`, `RepaymentsOfAnnuitiesAndInvestmentCertificates` |

The groups of the insurer template. All are open:

| Group | Kind | Parent | Start |
| ----- | ---- | ------ | ----- |
| `insurer-revenue` | breakdown | `Revenue` | |
| `insurer-pretax-income` | step | `PretaxIncome` | `Revenue` |
| `benefits-losses-and-expenses` | breakdown | `BenefitsLossesAndExpenses` | |
| `insurer-assets` | breakdown | `Assets` | |
| `insurer-liabilities` | breakdown | `Liabilities` | |
| `insurer-financing-cash-flow` | breakdown | `FinancingCashFlow` | |

- **Required concepts:** `PremiumsEarned` and `BenefitsLossesAndExpenses`.
- **`insurer-pretax-income` is open.** `Revenue` less `BenefitsLossesAndExpenses` equals
  `PretaxIncome` in 77 of 87 10-Ks. The other 10 report income outside both totals. Allstate sold a
  business, Arch Capital holds affiliates, and Berkshire Hathaway shows its investment gains
  apart. The other line holds these amounts.
- **Customer revenue and lease income** hold the other businesses of an insurer, such as the railroad and the
  retailers of Berkshire Hathaway. Amendment 5 of [ADR 0151](../docs/adr/0151-statement-lines-per-template.md)
  records why.
- **Known limit.** An insurer can count its premiums as revenue from customers. The lines are then more than `Revenue`.
  This holds for 3 of 23 insurer filings with a customer revenue. No check finds them, because the negative other
  check reads no group of a template.
- **`OperatingExpenses` is no alias of `BenefitsLossesAndExpenses`.** In 22 of 27 filings, it leaves
  out the claims.
- **Short-term investments.** `Investments` is the total and holds them. So `ShortTermInvestments` is
  no row and no term for an insurer (rule 7 of "Layout of a Template").
- **A company of another template can have these values.** An industrial company that reports
  `CostsAndExpenses` gets `BenefitsLossesAndExpenses`, and one that reports `InvestmentIncomeNet` gets
  `NetInvestmentIncome`. `Statement` gives them no line
  ([ADR 0159](../docs/adr/0159-template-concepts-in-unlisted-groups.md)).
- **Known limit.** `PolicyholderBenefitsAndClaims` can be too low. Its second alias holds only the
  claims, and it counts if the filing does not report the first.
- **`PolicyAcquisitionCostAmortization`** can also hold the amortization of the value of acquired insurance
  contracts. Its first alias holds both amounts. No `Scope` shows it, and the value has the confidence
  `Exact`. If an insurer reports both aliases with two amounts, its
  income statement shows the first or none of them. Amendment 7 of
  [ADR 0151](../docs/adr/0151-statement-lines-per-template.md) gives the counts.
- **Known limit.** The two aliases of `PolicyAcquisitionCostAmortization` can differ. If a 10-K reports only one and
  its 10-Qs only the other, the derived fourth quarter mixes the two.
- **Known limit.** `NetInvestmentIncome` and `InvestmentIncomeNet` can differ: Progressive reports 3,549
  and 4,276 million USD for 2025. If a 10-K reports the first and its 10-Qs only the second, the
  derived fourth quarter mixes the two.
- **Known limit.** `ReinsuranceRecoverables` leaves out the prepaid reinsurance premiums if the filing
  reports no total. They land in the other line. Amendment 2 of
  [ADR 0151](../docs/adr/0151-statement-lines-per-template.md) says why this part is an alias.
- **Known limit.** `PremiumsReceivable` can also hold other receivables. Its second alias is wider, and
  it counts if the filing does not report the first. No `Scope` shows it.
- **Known limit.** `PolicyholderFunds` can also hold other policyholder funds and the dividends payable
  to policyholders. Its second alias is wider, and it counts if the filing does not report the first.
  No `Scope` shows it.
- **Known limit.** `FuturePolicyBenefits` can also hold the unpaid claims. Its part is one line for both,
  and it counts only if the filing reports no unpaid claims apart. If the filing reports them,
  `FuturePolicyBenefits` gets no value. The combined line has the scope `IncludesUnpaidClaims`. "Weaker Value of
  a Newer Filing" gives the rule across filings. Amendment 4 of
  [ADR 0151](../docs/adr/0151-statement-lines-per-template.md) records why.
- **Known limit.** The two aliases of `PolicyholderDeposits` are separate lines in the calculation tree.
  If a filing reports both, the value leaves out the second. The same holds for
  `PolicyholderWithdrawals`. Amendment 2 of
  [ADR 0151](../docs/adr/0151-statement-lines-per-template.md) holds the count.
- **Known limit.** Some insurers, for example Voya Retirement Insurance and UTG, report one liability in two of the lines, such as
  future policy benefits with the claims. No check finds them yet. The planned negative other check of
  `liabilities` covers them (see "Statement Lines of Each Template").
- **Template check.** One check holds for the insurer:

| Check | Terms | Relation | Whole | Holds in |
| ----- | ----- | -------- | ----- | -------- |
| `insurer-claims` | `PolicyholderBenefitsAndClaims` | `AtMost` | `BenefitsLossesAndExpenses` | 82 of 82 10-Ks |

- **`Revenue` gets no check against its lines.** Premiums plus investment income are more than
  `Revenue` in 18 of 92 10-Ks, among them Chubb, Aflac, and AIG. Investment losses decrease
  `Revenue`. In a year of large losses, `Revenue` can fall below the premiums alone.

The members in million USD, for the 10-K of 2025:

| Filing | `Revenue` | `PremiumsEarned` | `NetInvestmentIncome` | Claims | `BenefitsLossesAndExpenses` | `PretaxIncome` |
| ------ | --------- | ---------------- | --------------------- | ------ | --------------------------- | -------------- |
| Progressive | 87,671 | 81,661 | 3,549 | 53,959 | 73,448 | 14,223 |
| Travelers | 48,828 | 43,914 | 3,959 | 27,221 | 41,032 | 7,796 |
| Chubb | 59,402 | 53,014 | 6,465 | 26,700 | 46,358 | 13,044 |
| MetLife | 77,084 | 49,779 | 22,559 | 49,718 | 72,423 | 4,661 |
| Aflac | 17,164 | 13,548 | 4,076 | 7,293 | 12,631 | 4,533 |

#### Shared Lines and Statement Sums

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 8. Not
> built. No ticket for the shared lines exists yet, so STA-1126 builds them.

Three rules serve every template. A template uses a rule only if its own section says so.

**Shared lines.** A concept has one placement, so it is a child of one group. A template often needs a line
that belongs to another group, such as `InterestExpense`, `LoansNet`, or `CompensationExpense`.
`Template::shared_members()` lists them. Each entry names a group of the template, a concept, and a weight.
The concept then counts as a child of that group, for the layout and the checks of this template only. Its own
placement does not change. If a step of the template spans the group of that placement, the line stays in the
step.

**Statement sum.** Filers split one line, such as debt, over many elements, and repeat amounts in notes. A
statement sum adds only the lines of the statement itself. The section of the template lists the elements. The
rule ID is `us-gaap/statement-sum/<standard concept>@1`, and the confidence is `Computed`:

1. Take the **statement role** of the root. This is the role of the calculation linkbase where the most elements
   with a value without dimensions lie below the root. If two roles have the same number, take the first role URI in
   alphabetical order. No other role counts in the next steps.
2. Take each element of the list that lies below the root in this role, directly or through subtotals. The element needs
   a value.
3. Leave out each element that lies below another taken element. So a total hides its parts.
4. Add the rest. If no element is left, the concept has no value.

- **Roots.** The root is the total of the statement. A sum of assets has the root `Assets`, and one of debt has
  `Liabilities`. If `Liabilities` gives no sum, the root of the debt is `LiabilitiesAndStockholdersEquity`. Only 26 of 80
  utilities place their debt below `Liabilities`, and 79 have a value with both roots. A sum of cash flows has the filed total of its section, such as
  `NetCashProvidedByUsedInInvestingActivities`. The income sums take the first of `ProfitLoss`, `NetIncomeLoss`,
  `NetIncomeLossAvailableToCommonStockholdersBasic`, the two comprehensive incomes, and `OperatingIncomeLoss`
  that gives a sum.
- **A filing without a calculation linkbase gives no value.** All 220 10-Ks of real estate and the
  broker-dealer have one. Of the 409 10-Ks of lenders and funds, only that of Sachem
  Capital has none.
- **Segments.** The linkbase has no dimensions, so a segment gets no statement sum.
- **Elements of the filer do not count.** The amount lands in the other line. For the fuel of a utility, an interim rule counts
  them ("Lines of the Utility").
- **Known limit: fourth quarter.** The 10-K and the 10-Qs can place different elements below the root. Gold reads each
  statement sum as a filed total. So a derived quarter can mix two sets of lines, and no finding shows it.

**Overlapping lines.** A breakdown adds its lines to its total, and a step adds its lines to its start. Two of these amounts can overlap, and
then the group counts one twice. The calculation linkbase of the filing shows this, and the group leaves one line out. One rule serves
every template. It reads one filing.

> **Status:** not built. No design says yet how the result reaches the roll-up checks, gold, and a reader.
> [STA-1234](https://linear.app/state-machine/issue/STA-1234), accessed 2027-01-02, designs it.
> Without that design, a page counts such a line twice. `layouts.json` shows each group of a template as soon as the
> crate lists it in `own_groups()`. So STA-1126 and STA-1127 can add the concepts and the rule after STA-957 ("Order"), but the groups of
> real estate and of the broker-dealer only after STA-1234 is built. The same holds for STA-1128 to STA-1133, and for the
> groups of the asset manager, the lender, the finance company, the investment fund, the utility, the oil and gas company, and the health plan.
>
> - The measurements of the rule read one 10-K per company. They do not show what happens if the values of one period come
>   from several filings.
> - The Notes reader keeps only some groups of `cal.tsv`. It can drop a role that tests 1 to 3 need, also a role of a
>   note.
> - STA-1234 decides which filing counts, and which groups the reader must keep.

The rule uses these terms:

- **Group.** Breakdowns with the same parent count as one group here. So do steps with the same parent and start.
- **Line.** Each member of the group with a value other than 0. If a member has no value, each child that stands for it is a line. Its weight is then
  multiplied by the weight of that member. A line stands for the element that gives its value, and a statement sum for each element that it counts.
- **Start.** The elements that give the start of a step, such as `RevenuesNetOfInterestExpense` for `NetRevenue`. A start can be a sum or
  a difference of elements. Each has its sign in it.
- **Detail of the start.** An element with a value other than 0 that a role has below an element of the start. Its sign is the sign of that
  element times the product of the weights on the way.
- **Total.** The element that gives the filed value of the parent of the group. For a step, the parent is its end, such as the pretax income.
- **Statement role.** As in step 1 of the statement sum, with the total as the root. So on a tie, the first role URI in alphabetical order counts. If
  the parent has no filed value, or no role has an element below the total, the group has no statement role.
- **Inside.** A is inside B if a role leads from B to A, directly or through subtotals, and the signs agree. The signs agree if the sign of B times
  the product of the weights on the way is the sign of A. A line has its weight as its sign, and an element of the start has its sign in the start.

**One role decides for a line of the statement.** If a line lies below the total in the statement role, only this role says whether the line goes in tests 1 to 3.
It then also gives the details of the start. For any other line, each role counts, because a note can show an overlap. So a note alone never removes a line that the
statement adds. The statement role has a statement sum only if it has each element of the sum below the total. If it has only some of them, a note alone can
remove the sum. No measured filing has such a sum.

Four tests run in this order. Each one reads only the lines that the tests before it leave:

| Test | Group | A line goes if |
| ---- | ----- | -------------- |
| 1. The start holds the line | step | It is inside an element of the start |
| 2. The line holds the start, or a line of the statement | step | An element or a detail of the start is inside it. Or the statement role does not have it, and a line that the statement role has is inside it |
| 3. Another line holds the line | breakdown and step | It is inside another line, and that line is not inside it |
| 4. Line of a note | breakdown with a statement role | The lines that are left are more than the total by over 0.5%, and it does not lie below the total in the statement role |

- **Statement sum.** It is inside another amount only if each element that it counts is. It holds an amount if one of its elements does.
- **Why test 2 runs before test 3.** A line that test 2 leaves out holds nothing in the group any more. So a third line inside it stays, such as the
  tax inside the gains of Barings BDC.
- **Order in test 3.** The test compares all lines at once. So a line that goes can still hold a third line.
- **Why a breakdown has no test 2.** Victory Capital, an asset manager, has a line of 181.1 million USD for its receivables (0001193125-26-077057). Only a note
  has it, and it holds `OtherReceivables` of 4.8 of the balance sheet. The rest of it is two fee receivables, which have no line of their own. Without the larger line, 4.3% of `Assets` lose their name.
- **Why test 4 needs the excess.** The excess proves an overlap, and a line of a note is not in the sum of the statement.
- A line that is left out has no row and is no term of the other line. Its children do not take its place, also if it is a child that stands for
  a parent without a value. Its concept keeps its value in silver. After test 2, the other line of the step holds the part of the line that
  nothing else holds.
- Without an excess, a line of a note stays. To leave out each such line takes the real estate of VICI from
  its breakdown, because its linkbase does not place the line below `Assets`. It also moves the median other share of
  the assets of a broker-dealer from 14% to 26%.
- **Known limit: dimensions.** The linkbase has no dimensions. If a note splits a line by a dimension, tests 1 to 3
  can leave out a correct line. This line is one that the statement role does not have.
- **Known limit: several filings.** The values of one period can come from two filings, and their linkbases can place a line differently.
  STA-1234 decides which filing counts.
- **Derived quarter.** It uses the same lines as the filing that counts for it. The rule does not run again on its derived values. If the 10-K and the
  10-Qs leave out the same lines, the quarters add up to the year.
- **Known limit: a note as the statement role.** The role with the most elements below the total wins, and this can be the role of a note. Its lines then
  count as lines of the statement. No one counted such filings. They can only be among those with more than one role that has an element with a value
  below the total. For `Assets`, these are 68 of 628, and for `Liabilities`, 28 of 404. For the steps, they are 19 of 74 lenders and finance companies, 90 of
  197 funds, 44 of 183 real estate companies, and 5 of 8 broker-dealers. For asset managers, they are 9 of 35 in `Assets` and 7 of 35 in `Liabilities`.
  In the steps, they are 3 of 19 to the operating income and 16 of 22 to the pretax income. For utilities, oil and gas companies, and health plans, they
  are 31 of 161 in `Assets`, 8 of 87 in `Liabilities`, and 11 of 148 in `TotalCosts`. In their steps, they are 12 of 141 to the operating income
  and 27 of 105 to the pretax income.
- **Known limit: no arcs.** If the linkbase places nothing below the start, test 1 finds no overlap. Test 2 then sees only the elements of the start. This
  holds for TOP Financial, and for 56 of the 197 real estate companies with a revenue. It also holds for the step to the operating income in 58 of 143
  10-Ks of utilities, oil and gas companies, and health plans.
- **Known limit: no statement role.** Then a note alone can take a correct line from its group, and test 4 does not run:

| Group | No statement role | Among them |
| ----- | ----------------- | ---------- |
| Step of a lender or a finance company | 31 of 105 | AGNC and Armour without a pretax income. Four Federal Home Loan Banks, such as Dallas, with a pretax income but no element below it |
| Step of a fund | 23 of 220 | Barings BDC |
| Step of real estate | 14 of 197 | Getty Realty |
| Step of a broker-dealer | 2 of 10 | TOP Financial and Edward Jones, without a pretax income |
| `Assets` of lenders, finance companies, and funds | 1 of 409 | Sachem Capital, without a linkbase |
| `Liabilities` of lenders, finance companies, and funds | 5 of 409 | Sachem Capital and Fidelity Solana. Three funds report no `Liabilities`, such as 21Shares Dogecoin |
| `Assets` of real estate and broker-dealers | 0 of 220 | |
| `Assets` of asset managers | 1 of 36 | Franklin Resources, with no element below `Assets` |
| `Liabilities` of asset managers | 1 of 36 | Franklin Resources |
| Step of an asset manager to the operating income | 2 of 21 | Franklin Resources and Westwood |
| Step of an asset manager to the pretax income | 1 of 23 | Franklin Resources |
| `Assets` of utilities, oil and gas companies, and health plans | 0 of 161 | |
| `Liabilities` of utilities | 56 of 80 | They report no `Liabilities`, such as Duke Energy |
| `Liabilities` of oil and gas companies | 18 of 71 | They report no `Liabilities`, such as EOG Resources |
| `Liabilities` of health plans | 0 of 10 | |
| `TotalCosts` of the three templates | 5 of 153 | ONE Gas and Trupanion. The value is a sum of two elements |
| Step of the three templates to the operating income | 2 of 143 | Barnwell Industries and Elevance Health |
| Step of the three templates to the pretax income | 6 of 111 | Pinnacle West and Oncor |

Five of these filings lose a line in the group without a statement role. Redwood Mortgage Investors IX and three Barings funds lose it correctly, in the step by test 1 or 2.
Franklin Resources loses `EquityMethodInvestments` in `Assets` by test 3. That is correct too: a note adds it and two other amounts up to its `Investments`, 2,374.0 million USD.
Five more lose a line of `Liabilities` by test 3: Kosmos Energy, W&T Offshore, Occidental, California Resources, and Global Water Resources. A note places the lease or
customer liability inside the accrued liabilities, and the balance sheet does not show it as a line. So these are correct too.

**Known limits: layouts that the tests do not settle.** A script ran the tests on 200,000 made-up linkbases with up to four lines. It also ran them on
the 826 10-Ks that "Where the rule runs" and "Asset manager" name. No note removed a line of the
statement, and the order of the roles and the lines did not change the result. The
eight layouts below cover only overlaps that the linkbase shows. Outside them, no such overlap counts twice. Each line that
goes in tests 1 to 3 then overlaps the start or a line that stays. An overlap that no role
shows also stays, unless test 4 finds an excess. See "no arcs" above and "hidden overlap" in "Lines of Real Estate".

| Layout | Result | Measured 10-Ks |
| ------ | ------ | -------------- |
| Only a note shows an overlap of a line of the statement with the start or with another such line | The amount can count twice | 3: Beneficient, PennyMac Mortgage, and Victory Capital |
| Only several roles together show an overlap. For example, one leads from A to B, and another from B to C | The amount can count twice | 4: Ventas and Brookfield Oaktree in a step, EastGroup Properties and Victory Capital in `Assets` |
| A detail lies below two lines, and neither line is inside the other | The detail can count twice | 4, all in `Assets`: American Strategic Investment, Chiron Real Estate, Global Net Lease, and H2O America |
| A line of a note holds a line of the statement in a breakdown | The smaller line counts twice | 1: Victory Capital |
| Only some elements of a statement sum overlap the start or a line | This part counts twice | 1: Blue Dolphin Energy, in `TotalCosts` |
| Each of two lines is inside the other | Both stay | None |
| Three or more lines are inside each other in a ring | All go | None |
| Test 4 leaves out a line that held another one in test 3 | The inner line does not come back | None |

- **Only a note.** A note of Beneficient places the interest expense of 18.8 million USD below `OperatingExpenses`. A note of PennyMac Mortgage places 870.4 below 213.6, so it is
  no proof. A note of Victory Capital places the cash of 163.7 below receivables of 4.8, so it is no proof either.
- **Several roles together.** The rule does not join roles. A note of Ventas places its pretax income below its income tax expense, and the income statement places all
  lines below the pretax income. Together, the two put most lines of the step inside the tax. EastGroup Properties has a lease asset of 35.0 million USD in this layout.
  In Brookfield Oaktree, the layout concerns the revenue and the total expenses, not the line of the interest, which test 3 leaves out. Three roles together lead from
  the revenue to the interest expense of 88.6. But the income statement adds the revenue of 679.5 and other income of 20.8, and subtracts the total expenses of 177.2. Apart from rounding, this gives the
  pretax income of 523.2, so nothing counts twice. For Victory Capital, two notes together put the cash of 163.7 inside the receivables of 181.1. But these are the sum of 150.5, 25.9,
  and 4.8 million USD of receivables, apart from rounding, so they do not hold the cash.
- **A detail below two lines.** The gross intangible assets lie below both `RealEstateInvestments` and `IntangibleAssets`. They are 5.4 million USD at American
  Strategic Investment, 144.6 at Chiron Real Estate, and 523.4 at Global Net Lease. The lines of these three are not more than `Assets`, so test 4 leaves out nothing.
  At H2O America, the gross intangible assets of 51.7 lie below the utility plant and, in a note, below `IntangibleAssets` of 41.1. Its lines are not more than
  `Assets` either.
- **A part of a statement sum.** `DepreciationExpense` of Blue Dolphin Energy adds two elements. One of them, 2.6 million USD, lies inside its `CostOfSales` of 270.7.
- **Where the rule runs.** The table names the groups and the 10-Ks that lose a line, measured on 2027-01-02. This section
  has no measurement for another template or group:

| Template | Breakdowns | Steps | 10-Ks with a line left out |
| -------- | ---------- | ----- | -------------------------- |
| Real estate | `Assets` | `real-estate-net-income` | 19 of 210, all in `Assets` |
| Broker-dealer | `Assets` | `broker-pretax-income` | 2 of 10: LPL in `Assets`, and StoneX in the step |
| Lender and finance company | `Assets`, `Liabilities` | `lender-pretax-income`, `finance-pretax-income` | 8 of 113 |
| Investment fund | `Assets`, `Liabilities` | `fund-net-income` | 17 of 296 |
| Asset manager | `Assets`, `Liabilities` | `asset-manager-operating-income`, `pretax-income` | 17 of 36 |
| Utility | `Assets`, `Liabilities`, `TotalCosts` | `operating-income-from-costs`, `pretax-income` | 4 of 80 |
| Oil and gas company | `Assets`, `Liabilities`, `TotalCosts` | `operating-income-from-costs`, `pretax-income` | 11 of 71 |
| Health plan | `Assets`, `Liabilities`, `TotalCosts` | `operating-income-from-costs`, `pretax-income` | 0 of 10 |

- **Asset manager.** The rule also covers a cost inside another cost of a step. In 7 of 36 10-Ks of asset managers, test 3 leaves out the interest
  expense that is inside the total expenses, such as 508.3 million USD of Blackstone. In the 10-K of AllianceBernstein, test 1 leaves it out, because the
  operating income already subtracts it. In `Assets`, 5 of the 36 lose at
  least one line, and in `Liabilities` also 5. Invesco is in both counts, so 17 10-Ks lose a line. "Lines of the
  Asset Manager" names them.
- **Utility, oil and gas company, and health plan.** "Shared Lines of the Utility, Oil and Gas, and Health Plan Templates" names the 15 10-Ks, and the
  older 10-Ks that lose a cost line.

The tests of the rule need these filed values, in million USD. They come next to those of the broker-dealer section:

| Test | Input | Expected |
| ---- | ----- | -------- |
| 1. Interest below the revenue | Redwood Mortgage Investors IX, 0001193125-26-154932 | `InterestExpense` of 0.05 has no row |
| 1. Tax below the start | Hercules Capital, 0001280784-26-000009 | `InvestmentIncomeTax` of 5.8 has no row, and the other line is 0.0. Without the rule, it is 5.8 |
| 2. Expenses that hold the interest of a start from two elements | Consumer Portfolio Services, 0001683168-26-001856 | `OperatingExpenses` of 406.5 stands for an empty `NoninterestExpense`. It has no row, and the other line is −159.7. Without the rule, it is 246.7 |
| 2 before 3. A gain that holds the start and the tax | Barings BDC, 0001379785-26-000009 | `InvestmentGains` of 101.9 has no row, `InvestmentIncomeTax` of 3.8 stays, and the other line is −15.9. Without the rule, it is −117.8 |
| 3, and an overlap that only a note shows | Beneficient, 0001775734-26-000018 | The provision of 1.0 has no row, `OperatingExpenses` of 127.4 stays, and the other line is −28.1. Without the rule, it is −27.1 |
| 3. A provision inside the expenses | Chicago Atlantic Real Estate Finance, 0001193125-26-103027 | The provision of 0.7 has no row, and the other line is 0.2 |
| 3. Interest inside the total expenses, for STA-1128 | Blackstone, 0001193125-26-082531 | `InterestExpense` of 508.3 has no row |
| A note against the statement | PennyMac Mortgage, 0001193125-26-057041. A note puts its interest of 870.4 below `OperatingExpenses` of 213.6, and the income statement does not | `OperatingExpenses` stays |
| A detail on the statement | Made-up. The statement role adds the start and the expenses, with the compensation below the expenses. A note leads from the start to the expenses with −1, and from the expenses to the compensation | The expenses stay |
| A detail only in the note | As above, but the statement role does not have the compensation | The expenses stay |
| A third line only in a note | Made-up. The statement role adds the start with +1 and the expenses with −1. A note places the expenses below a third line with the weight +1. The step has this third line with −1, and the statement role does not have it | The third line goes, and the expenses stay |
| 2. A line of a note that holds a line of the statement and a third line | Made-up. As above, but the note also places the compensation below the third line with +1. The step has the compensation with −1, and the statement role does not have it | The third line goes. The expenses and the compensation stay |
| The same two lines in a breakdown | Made-up. As "A third line only in a note", but the group is a breakdown. Both lines have the weight +1, and they are not more than the total | Both stay |
| 2. A line of a note that holds a detail of the start | Made-up. The statement role has the start, and the interest expense below it with −1. A note places the interest expense below the expenses with +1. The step has the expenses with −1, and the statement role does not have them | The expenses go |
| 2. A detail of the start that only a note shows | Made-up. As above, but the statement role does not have the interest expense. A second note places it below the start with −1 | The expenses go |
| 2. A detail below the start and below a line | Made-up. As in "A line of a note that holds a detail of the start", but the statement role also has the expenses. The interest expense is below them there too | The expenses go |
| A line of the statement that holds a detail only in a note | Made-up. As in "A detail below the start and below a line", but only the note has the interest expense below the expenses | The expenses stay |
| 2. A line only in a note | Made-up. The statement role has the start, but not the line. The line has the weight +1. A note places the start below the line with +1 | The line goes |
| A step without a value at its end | Made-up. A note places a cost below the start with −1 | The cost goes |
| 3. Two lines, each below the other in one of two notes | Made-up. The statement role has neither | Both stay |
| 3. A ring of three lines | Made-up. The statement role has none of the three, and all weights are +1. One note places the second line below the first, another the third below the second, and another the first below the third | All three go |
| 3. A detail below two lines | Made-up. The statement role adds the expenses, with the compensation below them. The compensation is no line of the step. A note places it below another line of the step, which the statement role does not have. All signs agree | Both lines stay |
| 4. After test 3 | Made-up breakdown. The statement role has one line, and it is equal to the total. A note places a third line below a second one. All weights are +1, and the second line is 10% of the total | The third line goes in test 3, and the second in test 4 |
| 3. A line below another one with the other sign | Made-up | Both stay |
| 4. A line of a note | Dynex, 0000826675-26-000017. Its securities available for sale of 734.4 are in a note | They have no row, and the lines are not more than `Assets` |

#### Lines of Real Estate

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 8. Not
> built. STA-1126 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built. STA-1134 builds the metrics.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `RealEstateInvestments` | Real estate, net | `real-estate-assets` | +1 | balance | `RealEstateInvestmentPropertyNet`, `RealEstateInvestments`, `PropertyPlantAndEquipmentNet` |
| `EquityMethodInvestments` | Investments in joint ventures | `real-estate-assets` | +1 | balance | `InvestmentsInAffiliatesSubsidiariesAssociatesAndJointVentures`, `RealEstateInvestmentsUnconsolidatedRealEstateAndOtherJointVentures`. Part: `EquityMethodInvestments` |
| `LoansNet` | Loans, net of the allowance | `real-estate-assets`, shared | +1 | balance | As for the bank |
| `Borrowings` | Debt | `real-estate-liabilities` | +1 | balance | Statement sum, see below |
| `PayablesAndAccruedLiabilities` | Accounts payable and accrued liabilities | `real-estate-liabilities` | +1 | balance | `AccountsPayableAndAccruedLiabilitiesCurrentAndNoncurrent`, `AccountsPayableAndOtherAccruedLiabilities` |
| `LeaseIncome` | Rental revenue | `real-estate-revenue`, shared | +1 | flow | As for the insurer |
| `PropertyCosts` | Property operating costs | `real-estate-net-income` | −1 | flow | Statement sum, see below |
| `DepreciationExpense` | Depreciation and amortization | `real-estate-net-income` | −1 | flow | Statement sum, see below |
| `SellingGeneralAdmin` | General and administrative | `real-estate-net-income`, shared | −1 | flow | As for every company |
| `ImpairmentExpense` | Impairment | `real-estate-net-income` | −1 | flow | Statement sum, see below |
| `InterestExpense` | Interest expense | `real-estate-net-income`, shared | −1 | flow | As for every company |
| `RealEstateGains` | Gains on sales of real estate | `real-estate-net-income` | +1 | flow | Statement sum, see below |
| `EquityMethodIncome` | Income of joint ventures | `real-estate-net-income` | +1 | flow | `IncomeLossFromEquityMethodInvestments` |
| `IncomeTaxExpense` | Income tax expense | `real-estate-net-income`, shared | −1 | flow | As for every company |
| `RealEstatePurchases` | Purchases of real estate | `real-estate-investing-cash-flow` | −1 | flow | Statement sum, see below |
| `RealEstateImprovements` | Development and improvements | `real-estate-investing-cash-flow` | −1 | flow | Statement sum, see below |
| `RealEstateSales` | Proceeds from sales of real estate | `real-estate-investing-cash-flow` | +1 | flow | Statement sum, see below |
| `NoncontrollingDistributions` | Distributions to noncontrolling interests | `real-estate-financing-cash-flow` | −1 | flow | `PaymentsToMinorityShareholders`, `PaymentsOfDividendsMinorityInterest` |

The elements of each statement sum:

| Concept | Elements |
| ------- | -------- |
| `Borrowings` | `DebtLongtermAndShorttermCombinedAmount`, `DebtAndCapitalLeaseObligations`, `LongTermDebt`, `LongTermDebtAndCapitalLeaseObligations`, `LongTermDebtNoncurrent`, `LongTermDebtCurrent`, `DebtCurrent`, `SecuredDebt`, `SecuredLongTermDebt`, `UnsecuredDebt`, `UnsecuredLongTermDebt`, `SeniorNotes`, `SeniorLongTermNotes`, `NotesPayable`, `NotesPayableCurrent`, `LongTermNotesPayable`, `OtherNotesPayable`, `NotesAndLoansPayable`, `LineOfCredit`, `LongTermLineOfCredit`, `LinesOfCreditCurrent`, `LoansPayable`, `LoansPayableToBank`, `LongTermLoansPayable`, `OtherLoansPayable`, `ConstructionLoan`, `ConvertibleDebt`, `ConvertibleNotesPayable`, `SubordinatedDebt`, `JuniorSubordinatedNotes`, `CommercialPaper`, `ShortTermBorrowings`, `OtherShortTermBorrowings`, `OtherLongTermDebt`, `OtherBorrowings`, `SecuredDebtRepurchaseAgreements`, `OtherSecuredFinancings`, `srt:BankLoans`, `SecuredDebtOther`, `WarehouseAgreementBorrowings`, `CollateralizedFinancings`, `LoansPayableFairValueDisclosure`, `NotesPayableFairValueDisclosure`, `LongTermDebtFairValue`, `FederalHomeLoanBankConsolidatedObligations`, `FederalHomeLoanBankConsolidatedObligationsBonds`, `FederalHomeLoanBankConsolidatedObligationsDiscountNotes` |
| `PropertyCosts` | `CostOfRevenue`, `CostOfGoodsAndServicesSold`, `CostOfGoodsAndServiceExcludingDepreciationDepletionAndAmortization`, `OtherCostOfOperatingRevenue`, `OperatingCostsAndExpenses`, `DirectOperatingCosts`, `DirectCostsOfLeasedAndRentedPropertyOrEquipment`, `CostOfOtherPropertyOperatingExpense`, `CostOfPropertyRepairsAndMaintenance`, `RealEstateTaxExpense`, `RealEstateTaxesAndInsurance`, `RealEstateInsurance`, `GeneralInsuranceExpense`, `UtilitiesOperatingExpense`, `OperatingLeaseExpense`, `OperatingLeaseInitialDirectCostExpenseOverTerm`, `OccupancyNet` |
| `DepreciationExpense` | `DepreciationAndAmortization`, `DepreciationDepletionAndAmortization`, `DepreciationAmortizationAndAccretionNet`, `CostOfGoodsAndServicesSoldDepreciationAndAmortization`, `CostDepreciationAmortizationAndDepletion`, `Depreciation`, `AmortizationOfIntangibleAssets`, `OtherDepreciationAndAmortization`, `UtilitiesOperatingExpenseDepreciationAndAmortization`, `ResultsOfOperationsDepreciationDepletionAmortizationAndAccretion`, `ResultsOfOperationsDepreciationDepletionAndAmortizationAndValuationProvisions`, `DepletionOfOilAndGasProperties` |
| `ImpairmentExpense` | `ImpairmentOfRealEstate`, `AssetImpairmentCharges`, `ImpairmentOfLongLivedAssetsToBeDisposedOf`, `ImpairmentOfLongLivedAssetsHeldForUse`, `ImpairmentOfOilAndGasProperties`, `ResultsOfOperationsImpairmentOfOilAndGasProperties`, `UtilitiesOperatingExpenseImpairments` |
| `RealEstateGains` | `GainsLossesOnSalesOfInvestmentRealEstate`, `GainLossOnSaleOfProperties`, `GainLossOnDispositionOfAssets1`, `GainLossOnDispositionOfAssets`, `GainLossOnSaleOfPropertyPlantEquipment`, `GainLossOnDispositionOfRealEstateDiscontinuedOperations` |
| `RealEstatePurchases` | `PaymentsToAcquireRealEstate`, `PaymentsToAcquireCommercialRealEstate`, `PaymentsToAcquireResidentialRealEstate`, `PaymentsToAcquireRealEstateHeldForInvestment`, `PaymentsToAcquireOtherRealEstate`, `PaymentsToAcquireRealEstateAndRealEstateJointVentures`, `PaymentsToAcquireAndDevelopRealEstate`, `PaymentsToAcquireLand`, `PaymentsToAcquireBuildings` |
| `RealEstateImprovements` | `PaymentsForCapitalImprovements`, `PaymentsToDevelopRealEstateAssets`, `PaymentsForConstructionInProcess`, `PaymentsForTenantImprovements`, `PaymentsForLeasingCosts`, `PaymentsForLeasingCostsCommissionsAndTenantImprovements`, `PaymentsToAcquireProductiveAssets`, `PaymentsToAcquirePropertyPlantAndEquipment`, `PaymentsToAcquireOtherPropertyPlantAndEquipment`, `PaymentsToAcquireOtherProductiveAssets`, `PaymentsToAcquireFurnitureAndFixtures` |
| `RealEstateSales` | `ProceedsFromSaleOfRealEstateHeldforinvestment`, `ProceedsFromRealEstateAndRealEstateJointVentures`, `ProceedsFromSaleOfRealEstate`, `ProceedsFromSaleOfOtherRealEstate`, `ProceedsFromSaleOfPropertyHeldForSale`, `ProceedsFromSaleOfProductiveAssets`, `ProceedsFromSaleOfPropertyPlantAndEquipment`, `ProceedsFromSaleOfLandHeldForUse`, `ProceedsFromSaleOfBuildings` |

Before step 3 of the statement sum, `PropertyCosts` leaves out each element with a line of depreciation, impairment,
general and administrative expense, or interest below it. Such an element is a total of all expenses, so it must not
hide its parts.

The groups of the real estate template. All are open:

| Group | Kind | Parent | Start | Closed |
| ----- | ---- | ------ | ----- | ------ |
| `real-estate-revenue` | breakdown | `Revenue` | | no |
| `real-estate-net-income` | step | `NetIncome` | `Revenue` | no |
| `real-estate-assets` | breakdown | `Assets` | | no |
| `real-estate-liabilities` | breakdown | `Liabilities` | | no |
| `real-estate-investing-cash-flow` | breakdown | `InvestingCashFlow` | | no |
| `real-estate-financing-cash-flow` | breakdown | `FinancingCashFlow` | | no |

- **Required concepts:** `RealEstateInvestments`. 197 of 210 10-Ks report it. The other 13, among them Camden and
  Macerich, have no value of the listed elements.
- **The step leads to `NetIncome`, not to `PretaxIncome`.** Only 101 of 210 report a pretax income, and 206
  report a net income. So the layout leaves out `GrossProfit`, `OperatingIncome`, and `PretaxIncome`.
- **Concepts without a row:** `PropertyPlantEquipment`, `ShortTermDebt`, `LongTermDebt`, and
  `CapitalExpenditures`. `RealEstateInvestments`, `Borrowings`, and `RealEstateImprovements` hold their amounts. With a
  row for property next to real estate, the two lines are more than `Assets` in 5 filings, among them
  DiamondRock. Current subtotals have no row, as rule 6 of "Layout of a Template" says for a bank.
- **Checks.** Each holds on the 10-Ks with both values:

| Check | Terms | Relation | Whole | Holds in |
| ----- | ----- | -------- | ----- | -------- |
| `real-estate-property` | `RealEstateInvestments` | `AtMost` | `Assets` | 197 of 197 10-Ks |
| `real-estate-borrowings` | `Borrowings` | `AtMost` | `Liabilities` | 187 of 187 |
| `real-estate-rent` | `LeaseIncome` | `AtMost` | `Revenue` | 120 of 122 |

- **Customer revenue gets no row.** With `CustomerRevenue` next to the rent, the two lines are more than
  `Revenue` in 12 of 122 10-Ks. Hotels and other services land in "Other revenue".
- **Known limit: no rent.** 128 of 210 10-Ks give a `LeaseIncome`. 70 report no element of it. Of these, 37
  report only a total `Revenues`, 26 a customer revenue, as hotels do, and 7 no revenue element. The other 12, among them
  Vornado and W. P. Carey, also report investment income or finance lease income, and the part then gives no value.
- **Known limit: debt under an element of the filer.** 23 of 210 10-Ks give no `Borrowings`. Some have
  no debt. Others, such as Ventas and Brixmor, use an element of their own.
- **Rent.** `LeaseIncome` is the rental revenue, and it covers operating leases. The two failures of
  `real-estate-rent` are Camden and Agree Realty.
- **Known limit: part of the property costs.** `PropertyCosts` of Kimco holds only its real estate taxes. Kimco
  reports 368.1 million USD of other costs under `OtherCostAndExpenseOperating`. That element is too general
  for the list, so the amount stays in the other line.
- **No line inside the revenue.** Test 1 of "Overlapping lines" leaves out no line in the 210 10-Ks. No cost, gain, or income of
  joint ventures of the step lies below the element of `Revenue`, in any role, with any sign.
- **Overlapping assets.** "Overlapping lines" leaves out a line in 19 of 210 10-Ks: 13 by test 3 and 6
  by test 4. 10 of the 13 lines of test 3 lie below the real estate in the statement role of `Assets` itself. The
  other 3, of Pebblebrook, Blackstone Real Estate, and Starwood Real Estate, lie below it only in a note. Of these, only
  Pebblebrook has an excess. The statement role of `Assets` does not have the lease assets of these 3, so a note decides. After the
  rule, the lines are more than `Assets` in no 10-K. Without it, they are in these 7:

| Company | Excess, million USD | Line left out | Cause in the linkbase |
| ------- | ------------------- | ------------- | --------------------- |
| Pebblebrook | 213.3 | `OperatingLeaseRightOfUseAsset` | Below the real estate |
| FRP Holdings | 38.3 | `EquityMethodInvestments` | Not below `Assets`. The equity method element is below the real estate |
| Getty Realty | 36.6 | `IntangibleAssets` | Not below `Assets`. Its gross amount is below the real estate |
| Generation Income | 3.9 | `IntangibleAssets` | Not below `Assets`. In-place leases are below the real estate |
| STORE Capital | 258.3 | `IntangibleAssets` | Not below `Assets` |
| W. P. Carey | 142.5 | `LoansNet` | Not below `Assets`. An element of the filer with loans is below the real estate |
| Net Lease Office | 38.5 | `IntangibleAssets`, `LoansNet` | Not below `Assets`. Elements of in-place leases and loans are below the real estate |

- **Known limit: hidden overlap.** 116 of 210 10-Ks keep a line that does not lie below `Assets` in the statement role
  of `Assets`. If such a line overlaps without an excess, the other line is too low, and no check finds it.

The median other share of the 210 10-Ks, and the number with at most 25%:

| Total | Before | With these lines | At most 25% |
| ----- | ------ | ---------------- | ----------- |
| `Assets` | 94% | 7% | 190 of 210 |
| `Liabilities` | 100% | 11% | 151 of 209 |
| `InvestingCashFlow` | 100% | 8% | 137 of 205 |
| `FinancingCashFlow` | 8% | 8% | 143 of 204 |

The absolute value of the other line of `real-estate-net-income` has a median of 15.5% of `Revenue`, on 196 10-Ks.

The members in million USD, for the 10-K of 2025. An empty cell has no value:

| Line | Realty Income | AvalonBay | BXP | Kimco |
| ---- | ------------- | --------- | --- | ----- |
| `LeaseIncome` | 5,437.3 | 3,033.7 | 3,236.0 | 2,121.4 |
| `Revenue` | 5,749.4 | 3,040.7 | 3,482.3 | 2,140.1 |
| `PropertyCosts` | 428.8 | 1,120.9 | 1,335.1 | 277.5 |
| `DepreciationExpense` | 2,524.2 | 913.4 | 912.1 | 627.1 |
| `SellingGeneralAdmin` | 202.6 | 86.7 | 168.8 | 133.0 |
| `ImpairmentExpense` | 471.3 | 1.3 | 85.8 | 9.5 |
| `InterestExpense` | 1,134.9 | 259.2 | 653.1 | 330.2 |
| `RealEstateGains` | 177.6 | 335.7 | 176.7 | |
| `EquityMethodIncome` | 13.3 | | −103.6 | 96.8 |
| `IncomeTaxExpense` | 85.3 | −1.1 | | 1.0 |
| Other line | −23.4 | 60.5 | −16.6 | −265.8 |
| `NetIncome` | 1,069.8 | 1,056.6 | 384.0 | 592.8 |
| `RealEstateInvestments` | 53,413.9 | 20,806.2 | 20,899.9 | 16,769.3 |
| `Borrowings` | 26,771.3 | 8,588.9 | 16,609.5 | 8,185.9 |

#### Lines of the Broker-Dealer

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 8. Not
> built. STA-1127 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built. STA-1134 builds the metrics.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `CommissionRevenue` | Commissions | `broker-net-revenue` | +1 | flow | `BrokerageCommissionsRevenue` |
| `NetInterestIncome` | Net interest income | `broker-net-revenue`, shared | +1 | flow | As for the bank, with its group `net-interest-income` |
| `NetRevenue` | Net revenue | top, and the start of `broker-pretax-income` | | flow | `RevenuesNetOfInterestExpense`, `Revenues`, `RevenueFromContractWithCustomerExcludingAssessedTax` |
| `CompensationExpense` | Compensation and benefits | `broker-pretax-income`, shared | −1 | flow | As for the bank |
| `ClearingExpense` | Brokerage, clearing, and exchange fees | `broker-pretax-income` | −1 | flow | `FloorBrokerageExchangeAndClearanceFees` |
| `TechnologyExpense` | Communications and technology | `broker-pretax-income` | −1 | flow | `CommunicationsAndInformationTechnology` |
| `OccupancyExpense` | Occupancy | `broker-pretax-income`, shared | −1 | flow | As for the bank |
| `SegregatedCash` | Cash and securities segregated for customers | `broker-dealer-assets` | +1 | balance | `CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations`. Part: `CashAndSecuritiesSegregatedUnderSecuritiesExchangeCommissionRegulation` |
| `ReceivablesFromCustomers` | Receivables from customers | `broker-dealer-assets` | +1 | balance | `ReceivablesFromCustomers` |
| `ReceivablesFromBrokers` | Receivables from brokers and clearing organizations | `broker-dealer-assets` | +1 | balance | `ReceivablesFromBrokersDealersAndClearingOrganizations` |
| `SecuritiesBorrowed` | Securities borrowed | `broker-dealer-assets` | +1 | balance | `SecuritiesBorrowed` |
| `ReverseRepurchaseAgreements` | Securities purchased under agreements to resell | `broker-dealer-assets` | +1 | balance | `SecuritiesPurchasedUnderAgreementsToResell` |
| `TradingAssets` | Financial instruments owned | `broker-dealer-assets` | +1 | balance | `FinancialInstrumentsOwnedAtFairValue`, `SecurityOwnedAndSoldNotYetPurchasedFairValueSecurityOwned`, `TradingSecurities` |
| `PayablesToCustomers` | Payables to customers | `broker-dealer-liabilities` | +1 | balance | `srt:PayablesToCustomers`, `PayablesToCustomers` |
| `PayablesToBrokers` | Payables to brokers and clearing organizations | `broker-dealer-liabilities` | +1 | balance | `srt:PayablesToBrokerDealersAndClearingOrganizations`, `PayablesToBrokerDealersAndClearingOrganizations` |
| `SecuritiesLoaned` | Securities loaned | `broker-dealer-liabilities` | +1 | balance | `SecuritiesLoaned` |
| `RepurchaseAgreements` | Securities sold under agreements to repurchase | `broker-dealer-liabilities` | +1 | balance | Statement sum, see "Lines of the Lender" |
| `TradingLiabilities` | Financial instruments sold, not yet purchased | `broker-dealer-liabilities` | +1 | balance | `FinancialInstrumentsSoldNotYetPurchasedAtFairValue`, `SecurityOwnedAndSoldNotYetPurchasedFairValueSecuritySoldNotYetPurchased` |
| `AccruedCompensation` | Accrued compensation | `broker-dealer-liabilities` | +1 | balance | Statement sum, see "Lines of the Asset Manager" |
| `Borrowings` | Debt | `broker-dealer-liabilities`, shared | +1 | balance | As for real estate |
| `NoncontrollingDistributions` | Distributions to noncontrolling interests | `broker-financing-cash-flow`, shared | −1 | flow | As for real estate |

The groups of the broker-dealer template:

| Group | Kind | Parent | Start | Closed |
| ----- | ---- | ------ | ----- | ------ |
| `net-interest-income` | breakdown | `NetInterestIncome` | | yes |
| `broker-net-revenue` | breakdown | `NetRevenue` | | no |
| `broker-pretax-income` | step | `PretaxIncome` | `NetRevenue` | no |
| `broker-dealer-assets` | breakdown | `Assets` | | no |
| `broker-dealer-liabilities` | breakdown | `Liabilities` | | no |
| `broker-financing-cash-flow` | breakdown | `FinancingCashFlow` | | no |

- **`srt` elements.** The FASB keeps the two payables in the SEC Reporting Taxonomy (`srt`) since the release of
  2019. Filings before it use the `us-gaap` element, so both names are in the list. The rule `broker-assets` of
  "Planned Template Rules" needs both names too.
- **`NetRevenue` only shows for a broker-dealer.** Its placement is `Top`, and `Revenues` is one of its aliases. So
  silver gives it a value for many other companies. `Template::own_tops()` lists the `Top` concepts that belong to one template,
  such as `NetRevenue` for `broker_dealer`. `statement_layout` leaves out the own tops of every other template. Until the
  groups of the broker-dealer exist, it leaves out `NetRevenue` for every template.
  `Statement::build` knows no template, so it leaves out the own tops of all templates.
- **Required concepts:** `NetRevenue` and `CompensationExpense`. 10 of 10 and 9 of 10 10-Ks report them.
- **`NetRevenue` replaces `Revenue` in the layout.** Four of the 10 report a revenue after interest expense.
  StoneX reports `Revenues` of 132,378 million USD with the sales of its physical commodities, and a net revenue of
  2,053 million. `Revenue` keeps its value in silver, and it has no row.
- **Interest without a pair.** Jefferies reports only the interest expense. So `NetInterestIncome` has no value, and
  the amount stays in the other line of `broker-net-revenue`.
- **Costs inside `NetRevenue`.** Test 1 of "Overlapping lines" leaves out one line in the 10 10-Ks: `ClearingExpense` of
  StoneX. Its linkbase takes four costs from the gross profit of 4,126.9 million USD: interest of 1,402.7 and 77.8,
  clearing fees of 382.2, and commissions of 211.4. This gives the net revenue of 2,052.8
  (0000913760-25-000196). So the rule gives the clearing fees no row, and the value stays in silver.
  - The 382.2 and the 211.4 are negative amounts in "Other revenue", the other line of `broker-net-revenue`.
  - Every role of the 10 linkbases was checked. No other line of `broker-pretax-income` is inside the element of
    `NetRevenue`.
  - The three 10-Qs of fiscal year 2026 (0000913760-26-000017, 0000913760-26-000031, and 0000913760-26-000038) put the
    clearing fees below the net revenue too.
- **Overlapping assets.** Test 3 leaves out one line in the 10 10-Ks: `TradingAssets` of LPL, 76.1 million USD. A note puts it
  below `ShortTermInvestments` of 91.5, and the statement role of `Assets` does not have it.
- **Concepts without a row:** `Revenue`, `ShortTermDebt`, `LongTermDebt`, and `SellingGeneralAdmin`. The layout
  has no current subtotals.
- **Checks.** Each holds on the 10-Ks with both values:

| Check | Terms | Relation | Whole | Holds in |
| ----- | ----- | -------- | ----- | -------- |
| `broker-compensation` | `CompensationExpense` | `AtMost` | `NetRevenue` | 9 of 9 10-Ks |
| `broker-borrowings` | `Borrowings` | `AtMost` | `Liabilities` | 9 of 9 |

- **Small group.** 10 active companies have the template, so each share and count rests on few filings.
- **Known limit: advisors.** LPL tags its largest cost, the pay of its advisors, with an element of its own.
  `CompensationExpense` holds only its employees, and the other line is 13,413 million USD, or 79% of net revenue.
- **Known limit: partnerships.** Edward Jones reports no pretax income element, so the step has no other line there.
  TOP Financial reports none either.
- **Known limit: gross and net.** Six companies report no `RevenuesNetOfInterestExpense`, and `NetRevenue` takes another
  revenue element. For LPL, Oppenheimer, and Virtu, this revenue is before interest expense, which is a part of their
  operating expenses. For Cohen & Company, it is already after 35.2 million USD of interest on repurchase agreements and short-term
  borrowings. So no rule subtracts the interest expense, because it then counts twice for Cohen. MarketAxess
  reports 1.5 million USD of interest expense outside its operating expenses, and TOP Financial reports no interest expense.
  - The ratios are not fully comparable. The `compensation_ratio` of Oppenheimer is 0.620551. After its interest expense
    of 86.6 million, it is 0.655172.
  - `NetRevenue` of StoneX is also after clearing fees and commissions. With the two added back, its `compensation_ratio` is
    0.418569 and not 0.539604.
  - The interest expense of Oppenheimer counts in two places. `NetInterestIncome` already subtracts it, so "Other revenue" is
    86.6 million too high, and "Other items" holds the same expense. Each group adds up, so no check finds this. Of the
    three, only Oppenheimer reports the pair of interest lines that gives a `NetInterestIncome`.
- **Known limit: two bases.** If a 10-K reports `RevenuesNetOfInterestExpense` and its 10-Qs only `Revenues`, the
  derived fourth quarter mixes the two. So does the growth of the TTM value.
- **Known limit: years before 2019.** `SalesRevenueNet` is an alias of `Revenue` and not of `NetRevenue`. In the US GAAP
  trees of 2011 to 2017, it is a part of `Revenues`, next to `InvestmentBankingRevenue` and `FinancialServicesRevenue`. So
  it can leave out revenue of a broker-dealer. A filing with only this element has no `NetRevenue`, and the company
  file shows no revenue for that year.
- **Known limit: revenue by kind.** Most brokers report commissions and trading revenue only with a dimension. So
  `CommissionRevenue` has a value in 3 of 10 10-Ks.

The median other share of the 10 10-Ks, and the number with at most 25%:

| Total | Before | With these lines | At most 25% |
| ----- | ------ | ---------------- | ----------- |
| `Assets` | 84% | 14% | 6 of 10 |
| `Liabilities` | 100% | 6% | 8 of 10 |
| `InvestingCashFlow` | 26% | 26% | 5 of 10 |
| `FinancingCashFlow` | 34% | 17% | 5 of 9 |

`InvestingCashFlow` misses the target by one point. The rest is mostly capitalized software, net purchases of
productive assets, and loans to related parties, and each has a large amount in only one or two
filers. So it gets no new line.

The members in million USD, for the 10-K of fiscal year 2025. An empty cell has no value:

| Line | Jefferies | Interactive Brokers | LPL | StoneX | Oppenheimer |
| ---- | --------- | ------------------- | --- | ------ | ----------- |
| `NetRevenue` | 7,343.8 | 6,205.0 | 16,989.5 | 2,052.8 | 1,638.1 |
| `CompensationExpense` | 3,860.3 | 626.0 | 1,586.0 | 1,107.7 | 1,016.5 |
| `ClearingExpense` | 489.2 | | 178.1 | left out | 27.8 |
| `TechnologyExpense` | 598.2 | | 85.8 | | 105.8 |
| `OccupancyExpense` | 126.4 | | 577.2 | 55.7 | 63.7 |
| Other line | −1,398.7 | −808.0 | −13,412.7 | −480.6 | −213.1 |
| `PretaxIncome` | 871.0 | 4,771.0 | 1,149.5 | 408.8 | 211.2 |
| `PayablesToCustomers` | 5,216.7 | 154,336.0 | 2,308.3 | 19,864.1 | 393.7 |
| `Borrowings` | 20,549.0 | 19.0 | 7,258.7 | 1,941.0 | 76.8 |
| `Liabilities` | 65,369.7 | 182,768.0 | 13,148.3 | 42,890.6 | 2,725.4 |

The absolute value of the other line of `broker-pretax-income` has a median of 20.1% of `NetRevenue`, on the 8 10-Ks with a
pretax income.

The values of StoneX for fiscal year 2025, in million USD. The nine months are in the 10-Q of June 2026:

| Line | Year | Nine months | Fourth quarter, derived |
| ---- | ---- | ----------- | ----------------------- |
| `NetRevenue` | 2,052.8 | 1,467.7 | 585.1 |
| `CompensationExpense` | 1,107.7 | 786.9 | 320.8 |
| `OccupancyExpense` | 55.7 | 40.4 | 15.3 |
| `ClearingExpense`, left out | 382.2 | 273.2 | 109.0 |
| `PretaxIncome` | 408.8 | 299.6 | 109.2 |
| Other line | −480.6 | −340.8 | −139.8 |

The nine months and the fourth quarter add up to the year in each row. If only the fourth quarter keeps the clearing fees,
its other line is −30.8, and the sum is wrong by 109.0. So a derived quarter uses the lines of the filing that counts for it. STA-1234 decides which
filing this is.

The tests of the rule read one filing each, and need these filed values of fiscal year 2025, in million USD:

| Case | Input | Expected |
| ---- | ----- | -------- |
| Regression: a cost below the start, with the weight −1 | StoneX, 0000913760-25-000196 | `ClearingExpense` has no row, and the other line is −480.6. Without the rule, it is −98.4 |
| The value of a line that is left out | StoneX | Silver holds `ClearingExpense` of 382.2 |
| A cost below the start in a note, with −1. The statement role does not have the cost below the pretax income | A made-up linkbase | The cost goes |
| A cost below the start in a note, with −1. The statement role adds the cost beside the start | A made-up linkbase | The cost stays |
| A start from a sum of two elements. The statement role has a cost below the second one, with −1 | A made-up linkbase | The cost goes |
| A line inside another line | Pebblebrook. A note puts `OperatingLeaseRightOfUseAsset` below the real estate, and the statement role of `Assets` does not have the lease assets | The lease assets go, and the lines are not more than `Assets` |
| Two lines that the balance sheet adds | Victory Capital, 0001193125-26-077057. A note puts the cash of 163.7 below `OtherReceivables` of 4.8. Another note puts `OtherReceivables` below a line of 181.1 that the balance sheet does not have | With a line for each, all three stay |
| A cost that no role has below the start | Jefferies. Only its interest expense is below the start | `ClearingExpense` of 489.2 stays, and the other line is −1,398.7 |
| A start without arcs | TOP Financial | Each line stays |
| A cost below the start through a subtotal, and a line below the start with the other sign, both in the statement role | Made-up linkbases | The first goes, and the second stays |
| A statement sum with one element inside the start, and one that is not | A made-up linkbase | The sum stays |

The counts of these two sections were measured on 2027-01-02, on the latest 10-K of each active company in the SEC
Notes files of November 2025 to October 2026. The planned template rules chose the companies. A script outside the
repository measured them. It approximates the crate, so the build can differ by some points.

#### Lines of the Asset Manager

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 11. Not
> built. STA-1128 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built. STA-1134 builds the metrics.
> "Planned Template Rules" gives a company the template.

A reader of an asset manager looks for its fees, its compensation, and the share of other owners in its funds.
A gross profit does not exist there. New concepts are in bold. "Shared" means that `Template::shared_members`
("Shared Lines and Statement Sums") adds the line to the group.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| **`ManagementFeeRevenue`** | Management fees | `asset-manager-revenue` | +1 | flow | `Revenue` of a member, see "Fee lines" below |
| **`PerformanceFeeRevenue`** | Performance fees | `asset-manager-revenue` | +1 | flow | `Revenue` of a member, see "Fee lines" below |
| **`DistributionFeeRevenue`** | Distribution and service fees | `asset-manager-revenue` | +1 | flow | `Revenue` of a member, see "Fee lines" below |
| **`TotalExpenses`** | Total expenses | `asset-manager-operating-income` | −1 | flow | `CostsAndExpenses`. Part: `OperatingExpenses` |
| `CompensationExpense` | Compensation and benefits | `asset-manager-expenses`, shared | +1 | flow | As for the bank |
| `SellingGeneralAdmin` | General and administrative | `asset-manager-expenses`, shared | +1 | flow | As for every company |
| `OccupancyExpense` | Occupancy | `asset-manager-expenses`, shared | +1 | flow | As for the bank |
| `Investments` | Investments | `asset-manager-assets`, shared | +1 | balance | As for the insurer |
| `EquityMethodInvestments` | Equity method investments | `asset-manager-assets`, shared | +1 | balance | As for real estate |
| **`FeesReceivable`** | Fees and other accounts receivable | `asset-manager-assets` | +1 | balance | `AccountsReceivableNet`, `AccruedFeesAndOtherRevenueReceivable` |
| **`OtherReceivables`** | Other receivables | `asset-manager-assets` | +1 | balance | `OtherReceivables` |
| **`DeferredTaxAssets`** | Deferred tax assets | `asset-manager-assets` | +1 | balance | `DeferredIncomeTaxAssetsNet` |
| `SeparateAccountAssets` | Separate account assets | `asset-manager-assets`, shared | +1 | balance | As for the insurer |
| `Borrowings` | Debt | `asset-manager-liabilities`, shared | +1 | balance | Statement sum, as for real estate |
| `AccruedCompensation` | Accrued and deferred compensation | `asset-manager-liabilities`, shared | +1 | balance | Statement sum, see below |
| `PayablesAndAccruedLiabilities` | Accounts payable and accrued liabilities | `asset-manager-liabilities`, shared | +1 | balance | As for real estate |
| **`OperatingLeaseLiabilities`** | Operating lease liabilities | `asset-manager-liabilities` | +1 | balance | `OperatingLeaseLiability` |
| **`ContingentConsiderationLiability`** | Contingent consideration | `asset-manager-liabilities` | +1 | balance | Statement sum, see below |
| `PayablesToCustomers` | Payables to customers | `asset-manager-liabilities`, shared | +1 | balance | As for the broker-dealer |
| `SeparateAccountLiabilities` | Separate account liabilities | `asset-manager-liabilities`, shared | +1 | balance | As for the insurer |
| **`AffiliateInvestmentPurchases`** | Investments in affiliates and funds | `asset-manager-investing-cash-flow` | −1 | flow | Statement sum, see below |
| **`AffiliateInvestmentProceeds`** | Proceeds from affiliates and funds | `asset-manager-investing-cash-flow` | +1 | flow | Statement sum, see below |
| **`NoncontrollingContributions`** | Contributions of noncontrolling interests | `asset-manager-financing-cash-flow` | +1 | flow | `ProceedsFromMinorityShareholders` |
| `NoncontrollingDistributions` | Distributions to noncontrolling interests | `asset-manager-financing-cash-flow`, shared | −1 | flow | As for real estate |
| **`NoncontrollingFlowNet`** | Net contributions of noncontrolling interests | `asset-manager-financing-cash-flow` | +1 | flow | `ProceedsFromPaymentsToMinorityShareholders` |
| **`ShareTaxWithholding`** | Taxes paid for shares withheld | `asset-manager-financing-cash-flow` | −1 | flow | `PaymentsRelatedToTaxWithholdingForShareBasedCompensation` |

The elements of each statement sum. The first two have the root `Liabilities`, and the last two
`NetCashProvidedByUsedInInvestingActivities`. `AffiliateInvestmentPurchases` has one element. As a statement sum, it takes
no value of a note:

| Concept | Elements |
| ------- | -------- |
| `AccruedCompensation` | `EmployeeRelatedLiabilitiesCurrentAndNoncurrent`, `EmployeeRelatedLiabilitiesCurrent`, `AccruedEmployeeBenefitsCurrentAndNoncurrent`, `AccruedEmployeeBenefitsCurrent`, `AccruedSalariesCurrentAndNoncurrent`, `AccruedSalariesCurrent`, `AccruedBonusesCurrentAndNoncurrent`, `AccruedBonusesCurrent`, `AccruedSalesCommissionCurrentAndNoncurrent`, `DeferredCompensationLiabilityCurrentAndNoncurrent`, `DeferredCompensationLiabilityCurrent`, `DeferredCompensationLiabilityClassifiedNoncurrent`, `DeferredCompensationArrangementWithIndividualRecordedLiability`, `DeferredCompensationSharebasedArrangementsLiabilityCurrentAndNoncurrent` |
| `ContingentConsiderationLiability` | `BusinessCombinationContingentConsiderationLiability`, `BusinessCombinationContingentConsiderationLiabilityCurrent`, `BusinessCombinationContingentConsiderationLiabilityNoncurrent`, `AssetAcquisitionContingentConsiderationLiability` |
| `AffiliateInvestmentPurchases` | `PaymentsToAcquireInterestInSubsidiariesAndAffiliates` |
| `AffiliateInvestmentProceeds` | `ProceedsFromSaleOfEquityMethodInvestments`, `ProceedsFromDivestitureOfInterestInSubsidiariesAndAffiliates`, `ProceedsFromEquityMethodInvestmentDividendsOrDistributionsReturnOfCapital` |

The groups of the asset manager template. All are open:

| Group | Kind | Parent | Start |
| ----- | ---- | ------ | ----- |
| `asset-manager-revenue` | breakdown | `Revenue` | |
| `asset-manager-operating-income` | step | `OperatingIncome` | `Revenue` |
| `asset-manager-expenses` | breakdown | `TotalExpenses` | |
| `asset-manager-assets` | breakdown | `Assets` | |
| `asset-manager-liabilities` | breakdown | `Liabilities` | |
| `asset-manager-investing-cash-flow` | breakdown | `InvestingCashFlow` | |
| `asset-manager-financing-cash-flow` | breakdown | `FinancingCashFlow` | |

- **Required concept:** `TotalExpenses`. 34 of 36 10-Ks report it. Piper Sandler reports only
  `NoninterestExpense`, and AllianceBernstein Holding has no business of its own.
- **Layout of the income statement.** `asset-manager-operating-income` replaces `gross-profit`,
  `operating-income`, and `operating-expenses` (rule 4 of "Layout of a Template"). `pretax-income` stays.
- **Known limit: no operating income.** 22 of 36 10-Ks report an `OperatingIncome`. Without one, the check of `pretax-income`
  starts from `Revenue`, and `TotalExpenses` joins it. The layout depends only on the template, so the other line of
  `pretax-income` has no value there, and the page shows no amount for the gap.
- **Concepts without a row:** `CostOfRevenue`, `GrossProfit`, `ResearchDevelopment`, `ShortTermDebt`, and `LongTermDebt`.
  `Borrowings` holds the two debt lines. No 10-K of the 36 reports a gross profit.
- **Layout of the balance sheet.** Rule 6 of "Layout of a Template" holds here too: no current subtotals.
- **Net income of other owners.** `NetIncomeAttributableToNoncontrollingInterest` of every company is the line. It has a
  value in 20 of 36 10-Ks. BlackRock, Blackstone, and T. Rowe Price use other elements, so their line is empty. The closed group
  `net-income-attribution` does not derive it, because a missing interest counts as zero there. STA-1128 must decide
  this gap for every template before it adds the line.
- **Purchases of equity method investments.** `PaymentsToAcquireEquityMethodInvestments` is an element of
  `InvestmentPurchases`, which every company has. So `AffiliateInvestmentPurchases` does not list it, because it then counts
  twice for Ridgepost, Virtus, and DigitalBridge.
- **Cash flow lines below each other.** "Overlapping lines" does not cover cash flows here. A script searched the calculation tree of US GAAP
  through every level, for the 80 elements of the 18 cash flow lines. In 6 pairs of lines, the tree places an element of one line above an element
  of the other. No 10-K of the 36 counts an amount twice:

  | Line above, with its elements | Line below | 10-Ks with an element above | With both |
  | ----------------------------- | ---------- | --------------------------- | --------- |
  | `NoncontrollingFlowNet` | `NoncontrollingContributions` | 6 | 0 |
  | `NoncontrollingFlowNet` | `NoncontrollingDistributions`, by `PaymentsToMinorityShareholders` | 6 | 0 |
  | `AffiliateInvestmentPurchases` | `InvestmentPurchases`, by `PaymentsToAcquireEquityMethodInvestments` | 3 | 1, Virtus |
  | `DividendsPaid`, by `PaymentsOfDividends` or `PaymentsOfOrdinaryDividends` | `NoncontrollingDistributions`, by `PaymentsOfDividendsMinorityInterest` | 11 | 0 |
  | `DebtChange`, by `ProceedsFromRepaymentsOfDebt` or `ProceedsFromRepaymentsOfShortTermDebt` | `DebtIssued` | 1 | 0 |
  | `DebtChange`, by the same two | `DebtRepaid` | 1 | 0 |

  The purchases of interests in affiliates of Virtus, 24.9 million USD, stand only in a note, so the statement sum leaves them out.

  The 0 of `DividendsPaid` holds only while the gap in "Dividends without a value" is open. The crate defines `DividendsPaid` as every dividend payment,
  including those to noncontrolling interests. If the fix adds `PaymentsOfDividendsMinorityInterest` to it, `NoncontrollingDistributions` counts the same
  amount again in 5 10-Ks. These are the 6 below without StepStone, which reports the element only with a member. So the fix must not count this
  element in both lines. STA-1238 decides how. The same holds for real estate and the broker-dealer, which share `NoncontrollingDistributions`.
  The other rows compare filed elements, and no missing value of the crate causes a 0 there.
- **Known limit: both lines in one cash flow statement.** If a filing places both lines of such a pair below the total, the
  amount counts twice. No rule covers it.
- **Overlapping assets.** "Overlapping lines" leaves out a line of `Assets` in 5 of 36 10-Ks:
  - Test 3 leaves out `EquityMethodInvestments` of GCM Grosvenor, Blue Owl, Invesco, and Franklin Resources. It is a part of
    their `Investments`.
  - Test 4 leaves out the equity method investments and the lease assets of Diamond Hill.
  - Without the rule, the lines of GCM Grosvenor and Diamond Hill are more than `Assets`.
- **Known limit: receivables of Victory Capital.** Only a note has its `FeesReceivable` of 181.1 million USD, which holds
  `OtherReceivables` of 4.8. The balance sheet has the 4.8, so both lines stay, and 4.8 counts twice. The other line is 2.6% of `Assets`.
- **Overlapping liabilities.** The rule leaves out a line of `Liabilities` in 5 of 36 10-Ks:
  - Test 3 leaves out both lease parts of Dominari and Victory Capital, next to their sum `OperatingLeaseLiabilities`.
  - Test 3 leaves out `OperatingLeaseLiabilities` of Invesco, 406.7 million USD. A note puts it below the payables of 1,303.7.
  - Test 4 leaves out a lease line of a note of AlTi Global and Cohen & Steers. It repeats the lease line of the balance
    sheet. Without the rule, their lines are more than `Liabilities`.
- **Calculation linkbase.** All 36 10-Ks have one.
- **Interest inside the expenses.** In 7 10-Ks, a role of the linkbase puts `InterestExpense` below the element of
  `TotalExpenses`. These are Blackstone, Carlyle, TPG, DigitalBridge, Affiliated Managers, Brookfield Asset Management, and
  Brookfield Oaktree. None of them reports an operating income, so `pretax-income` subtracts both lines.
  Test 3 of "Overlapping lines" leaves out `InterestExpense`, and the value stays in silver. For Blackstone, the gap between
  `Revenue` less `TotalExpenses` and `PretaxIncome` is then 424.0 million USD. With the interest of 508.3, it is 932.3.
- **Interest inside the operating income.** AllianceBernstein reports an operating income that already subtracts `InterestExpense`, 63.0 million USD,
  and it equals the pretax income. So test 1 leaves out the interest in `pretax-income`, and the other line is 0.0. Without the rule, it is 63.0.
- **Two companies have no `InterestExpense`.** Lazard and Victory Capital each report several elements of interest, and the part rule gives
  no value then ([ADR 0153](../docs/adr/0153-interest-expense-of-banks-and-insurers.md)). The amounts are in million USD:
  - **Lazard.** `InterestExpenseOperating` is 87.6, on the income statement. `InterestExpenseNonoperating` is 87.3, in the segment note.
    The note leaves out the interest of Lazard Frères Banque, which explains the 0.3. The operating income already subtracts the interest and equals
    the pretax income. So the gap does no harm to `pretax-income`, and its other line is 0.0. The interest stands in the other line of
    `asset-manager-operating-income`, which is −87.6.
  - **Victory Capital.** `InterestExpenseDebt` is 63.9, and its total `InterestAndDebtExpense` is 54.8. Both stand only in the debt note. The
    income statement has the same 54.8 as `FinancingInterestExpense`, which no list of `InterestExpense` holds. The operating income of 478.4 does not subtract
    the interest. So the gap does harm to `pretax-income`: the group has no row for the interest. The interest is the largest part of its other line, −40.1.

  ([STA-846](https://linear.app/state-machine/issue/STA-846), accessed 2027-01-02) covers the interest expense that gold misses.
  Some counts of this section and of "Overlapping lines" hold only while this gap is open. With a value for both companies, the step to the pretax income has 25 10-Ks, not 23. Test 1 then leaves out the interest of
  Lazard, so 9 10-Ks lose the interest and 18 of 36 lose a line. The interest of Victory Capital stays.
- **The other step.** No test leaves out a line of `asset-manager-operating-income`, in the 21 10-Ks with all three values.
- **Known limit: no statement role.** The linkbase of Franklin Resources places nothing below `Assets`, `Liabilities`, the operating
  income, or the pretax income. That of Westwood places nothing below the operating income. A note alone can then remove a correct
  line. Franklin Resources loses one line, `EquityMethodInvestments`, and a note shows it as a part of `Investments`.
- **Cash.** The crate gives a cash line for 31 of 36 10-Ks. AllianceBernstein has its cash in an element of its own, and the rule in "A cash line next to
  the cash of the funds" gives it a value, 778.8 million USD. Its other share of `Assets` is 42%.
- **Known limit: hidden overlap.** 26 of 36 10-Ks keep a line that does not lie below `Assets` in its statement role. An
  overlap without an excess stays there.
- **Parts and aliases.** Two lists hold a part and its total, and both use the part rule: `TotalExpenses` and
  `EquityMethodInvestments`. 23 and 18 10-Ks report only the part, and the rule loses none of these values. `FeesReceivable`
  keeps an alias list, and Amendment 11 says why. 3 of 36 10-Ks report both elements. In Lazard, the second is 706 million USD
  of the first, 898 million, so it can be a part.
- **`ManagementFeeRevenue` is income.** The name keeps it apart from a management fee that a fund pays.

The tests need these filed values of fiscal year 2025, in million USD. They come next to those of "Overlapping lines", which has the case of Blackstone:

| Case | Input | Expected |
| ---- | ----- | -------- |
| A nested line of `Liabilities` | Invesco, 0000914208-26-000079 | `OperatingLeaseLiabilities` of 406.7 has no row |
| A line of a note that repeats a line of `Liabilities` | Cohen & Steers, 0001284812-26-000011 | One lease line of 138.3 stays, and the other line is 23.9. Without the rule, it is −114.4 |
| A cost inside the operating income | AllianceBernstein, 0001109448-26-000017 | `InterestExpense` of 63.0 has no row, and the other line of `pretax-income` is 0.0 |
| Two elements of interest | Lazard, 0001311370-26-000008 | `InterestExpense` has no value. The other line of `asset-manager-operating-income` is −87.6, and that of `pretax-income` is 0.0. STA-846 changes this row |
| Interest below the operating income, without a value | Victory Capital, 0001193125-26-077057 | `InterestExpense` has no value, and the other line of `pretax-income` is −40.1. STA-846 changes this row |
| Accrued compensation only in a note | Affiliated Managers, 0001628280-26-008665 | `AccruedCompensation` has no value. The 329.7 of the note are in `PayablesAndAccruedLiabilities` of 806.9 |
| A cost beside another cost of a step | StepStone, 0001628280-26-038446 | `InterestExpense` of 18.5 stays |
| A fee with a standard member | BlackRock, 0001193125-26-071966 | `ManagementFeeRevenue` is 19,179 |
| A fee with only an extension member | T. Rowe Price, 0001628280-26-008002, performance fee of 37 | `PerformanceFeeRevenue` has no value |
| A fee with a member of a second axis | A made-up filing | The fee line has no value |
| A fee with two members of one list | A made-up filing with `InvestmentAdviceMember` and `ManagementServiceMember` | `ManagementFeeRevenue` is the value of the first |

**Fee lines.** Filers report the fees as `Revenue` with a member of `ProductOrServiceAxis`, not with an element of
their own. Silver already holds these values as the segment axis `ProductOrService`. A fee line takes the value of
`Revenue` whose only dimension is one of the members below. If several have a value, the first one counts. The
rule is `us-gaap/member/<standard concept>@1`, and the confidence is that of the segment value. Extension
members do not count. The rule runs after the alias lists and before the period identities. The new value has no
dimensions, so it gets a fourth quarter as each other line does
([ADR 0029](../docs/adr/0029-segment-values-keep-their-dimensions.md), Amendment 5).

| Concept | Standard members, in order | 10-Ks with a value |
| ------- | -------------------------- | ------------------ |
| `ManagementFeeRevenue` | `InvestmentAdviceMember`, `AssetManagement1Member`, `ManagementServiceMember`, `InvestmentAdvisoryManagementAndAdministrativeServiceMember` | 17 of 36 |
| `PerformanceFeeRevenue` | `InvestmentPerformanceMember`, `ManagementServiceIncentiveMember` | 9 of 36 |
| `DistributionFeeRevenue` | `DistributionAndShareholderServiceMember` | 3 of 36 |

No 10-K reports two members of one list. `ManagementServiceBaseMember` is not in the list, because it is a part: only DigitalBridge
reports it, next to `ManagementServiceMember`. 31 of the 36 split their revenue by product, so 14 use only extension members for the management fee or report none.

**Measured on 36 10-Ks.** They are the latest 10-K of each active company that the planned rules give the template, read on
2027-01-02 from the Notes archives of November 2025 to October 2026. A script outside the repository measured all counts
of this section. For each concept that the crate has, the shares use the values of a local run of the transform on these 10-Ks. The script
computes the new concepts, so the build can differ by some points. On 33 concepts of the crate, the lists of the script alone agree with it in 649 of 686
values. Amendment 11 of
[ADR 0151](../docs/adr/0151-statement-lines-per-template.md) holds the median other shares. The table counts the 10-Ks with an
other share of at most 25%:

| Total | 10-Ks | At most 25% |
| ----- | ----- | ----------- |
| `Assets` | 36 | 22 |
| `Liabilities` | 36 | 20 |
| `InvestingCashFlow` | 35 | 22 |
| `FinancingCashFlow` | 36 | 16 |

The median of `Liabilities` is 24.5%, 0.5 points below the target of 25%. The error of the script is larger than this margin.
So STA-1128 must measure it again with the crate. The median of `FinancingCashFlow` is 27.5%, so it misses the target.

- **What the lines of `Liabilities` add.** Without `AccruedCompensation` the median is 61%, without `Borrowings` it is 64%, and without
  `OperatingLeaseLiabilities` it is 37%. `ContingentConsiderationLiability` has a value in 6 10-Ks, and without it the median
  is 24.9%. `PayablesToCustomers` has a value only for AllianceBernstein, and the median is the same without it.
- **The rest of `Liabilities`.** 16 10-Ks stay above 25%. In 7 of them, the largest part is under elements of the filer, of
  three kinds. Accrued performance compensation is 58% of the liabilities of TPG and 29% of StepStone. Debt of
  consolidated funds is 64% for Invesco and 47% for Carlyle. Tax receivable agreements are 38% for Artisan, 28% for Moelis, and 26%
  for Blue Owl. US GAAP has no element for such an agreement. DigitalBridge reports 69% under the general element
  `AccruedLiabilitiesAndOtherLiabilities`.
- **Dividends without a value.** 8 10-Ks report dividends of common stock or ordinary dividends, but the crate gives no `DividendsPaid`. For Blackstone, the amount is
  6,013 million USD. In each of them, an other part blocks the part rule `us-gaap/part/dividends-paid@2`:
  - In 6, it is `PaymentsOfDividendsMinorityInterest`: Ridgepost, Blue Owl, Blackstone, DigitalBridge, Affiliated Managers, and StepStone. StepStone reports it
    only with a member, and that blocks too. DigitalBridge also reports dividends of preferred stock. So the line total of
    [ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md) also applies to it, and the same element blocks that total.
  - In 2, it is `PaymentsOfCapitalDistribution`: GCM Grosvenor and Silvercrest.

  With these 8 values, the median of `FinancingCashFlow` is 21%. They hold the dividends of common and preferred stock or the ordinary dividends, without those of
  noncontrolling interests and without capital distributions. This template does not change the rule, because it serves every company.
  ([STA-1238](https://linear.app/state-machine/issue/STA-1238), accessed 2027-01-02) covers the gap.
- **The rest of `FinancingCashFlow`** is under elements of the filer for BlackRock, Carlyle, Moelis, and PJT. For BRC Group,
  Brookfield Asset Management, and Victory Capital it is mostly debt under standard elements that `DebtIssued`, `DebtRepaid`, and
  `DebtChange` do not list, such as `ProceedsFromBankDebt`. With these debt elements and without the 8 dividend values, the median is 23%. Those lists serve
  every company, so this template does not change them.
- **Known limit: no lines below `Liabilities`.** The linkbase of Franklin Resources adds nothing up to `Liabilities`, so the statement
  sums have no value. Its notes report 2,362 million USD of debt.
- **Filers without plain values.** In 5 more of the 16, the lines have a value only with a member for the company or
  its funds: Ares Management, Brookfield Oaktree Holdings, Acadian, Virtus, and Hamilton Lane. The rules read no such
  value. Ares and Brookfield Oaktree have an other share of 85% to 100% for `Assets`, `Liabilities`, and
  `FinancingCashFlow`.
- **`TotalExpenses`** has a median other share of 98% with `SellingGeneralAdmin` alone, and of 35% with the three lines.
- **No other line is negative** for `Assets` or `Liabilities`.

The checks of the template:

| Check | Terms | Relation | Whole | Holds in |
| ----- | ----- | -------- | ----- | -------- |
| `asset-manager-compensation` | `CompensationExpense` | `AtMost` | `TotalExpenses` | 25 of 26 10-Ks |
| `asset-manager-borrowings` | `Borrowings` | `AtMost` | `Liabilities` | 20 of 20 |
| `asset-manager-accrued-compensation` | `AccruedCompensation` | `AtMost` | `Liabilities` | 25 of 25 |

DigitalBridge fails the first one, because its compensation of 190 million USD is more than its expenses of 185 million.

**`asset-manager-operating-income` is open.** `Revenue` less `TotalExpenses` equals `OperatingIncome` in 19 of 21
10-Ks. Lazard and AllianceBernstein subtract an interest expense between the two totals. So the other line of the group is −87.6 million USD
for Lazard and −63.0 for AllianceBernstein.

The members in million USD, for the 10-K of 2025. "None" means that the filing has no such value:

| Filing | `Revenue` | `ManagementFeeRevenue` | `PerformanceFeeRevenue` | `TotalExpenses` | `CompensationExpense` | `OperatingIncome` | `PretaxIncome` | `NetIncome` less the income of the parent |
| ------ | --------- | ---------------- | ----------------- | --------------- | --------------------- | ----------------- | -------------- | -------------------------- |
| BlackRock | 24,216 | 19,179 | 1,424 | 17,171 | 8,446 | 7,045 | 7,619 | 389 |
| Blackstone | 14,450 | 8,076 | 978 | 7,703 | 5,621 | None | 7,172 | 3,027 |
| T. Rowe Price | 7,315 | 6,602 | None | 5,126 | 2,868 | 2,189 | 2,876 | 121 |

| Filing | `Assets` | `Investments` | `SeparateAccountAssets` | `Liabilities` | `Borrowings` | `AccruedCompensation` |
| ------ | -------- | ------------- | ----------------------- | ------------- | ------------ | --------------------- |
| BlackRock | 169,998 | 13,271 | 60,098 | 108,456 | 12,768 | 3,830 |
| Blackstone | 47,709 | 32,212 | None | 25,828 | 12,445 | 6,411 |
| T. Rowe Price | 14,342 | 3,325 | None | 2,289 | None | 1,412 |

- **No line for investment gains.** `GainLossOnInvestments` is revenue for Blackstone, and a nonoperating item for
  BlackRock. One line cannot hold both. The amount stays in an other line.
- **`EmployeeBenefitsAndShareBasedCompensation` is no alias of `CompensationExpense`.** 37 companies report it next to
  `LaborAndRelatedExpense`, and the two agree in 1. So Moelis and Brookfield Asset Management get no compensation.
- **Known limit: performance allocations.** Blackstone, Carlyle, and TPG report carried interest with extension elements or
  members. It lands in "Other revenue". T. Rowe Price tags its performance fee of 37 million USD with an extension member.
- **Known limit: two kinds of revenue.** `Revenue` of Blackstone holds 5,251 million USD of gains on investments, and that of BlackRock
  holds none. Lazard, Piper Sandler, and AllianceBernstein also report `RevenuesNetOfInterestExpense`, but `Revenue` takes
  the amount before interest expense. So a share of `Revenue` is not fully comparable between companies.
- **Known limit: a wrong `Revenues`.** 11 of 36 10-Ks report `Revenues` next to revenue from customers, and in 3 it is
  the lower one. Two of them are wrong, because `Revenues` is not the total of the income statement:
  - Blue Owl reports 568 million USD as `Revenues`. That is a figure in parentheses on the income statement, with the
    label "Part I fees". Its total, 2,870 million, is `RevenueFromContractWithCustomerExcludingAssessedTax`.
  - Ares reports 4,756 million as `Revenues`. That is "Total segment revenues" of a note. Its total is 5,601 million.

  The transform gives these two amounts as `Revenue`, by the rule `us-gaap/alias/revenue@1`. It ran on 2027-01-02, on the 10-Ks
  0001823945-26-000009 and 0001628280-26-011413 in the Notes file of February 2026. `add_proven_parts` does not replace them,
  because it needs a chain of sums from the contract revenue to a filed operating income. Both filers report no operating
  income, and their sums lead to the pretax income. So "Other revenue" and `compensation_ratio` of both are wrong until the
  rule changes. [STA-953](https://linear.app/state-machine/issue/STA-953), accessed 2027-01-02, covers that change.

  DigitalBridge is right. Its total of 94 million is below its fees of 374 million.

#### Lines of the Lender

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 9. Not
> built. STA-1123 adds the template `lender`. STA-1129 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built.
> STA-1134 builds the metrics.

A lender has no deposits. Its income statement starts with interest, as for a bank, and its debt funds
its loans. The counts of this section are from the latest 10-K of 113 active lenders, in the SEC
Financial Statement and Notes files of November 2025 to October 2026, read on 2027-01-02. They include the 28 finance
companies of the next section, because both templates share the balance sheet and the cash flow.

The template uses shared lines, statement sums, and the rule for overlapping lines ("Shared Lines and Statement
Sums"). Every cost is a positive value with the weight −1.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `OperatingInterestIncome` | Interest income | `net-interest-income` | +1 | flow | as for the bank |
| `OperatingInterestExpense` | Interest expense | `net-interest-income` | −1 | flow | as for the bank |
| `NetInterestIncome` | Net interest income | start of `lender-pretax-income` | | flow | as for the bank |
| `ProvisionForCreditLosses` | Provision for credit losses | `lender-pretax-income`, shared | −1 | flow | as for the bank |
| `ProvisionForLoanLosses` (new) | Provision for loan losses | `lender-provision` | +1 | flow | `ProvisionForLoanLossesExpensed`, `FinancingReceivableExcludingAccruedInterestCreditLossExpenseReversal` |
| `NoninterestIncome` | Noninterest income | `lender-pretax-income`, shared | +1 | flow | as for the bank |
| `GainOnLoanSales` (new) | Gains on sales of loans | `lender-noninterest-income` | +1 | flow | `GainLossOnSalesOfLoansNet`. Part: `GainLossOnSaleOfMortgageLoans` |
| `InvestmentGains` (new) | Gains on investments | `lender-noninterest-income`, shared | +1 | flow | as in "Lines of the Investment Fund" |
| `NoninterestExpense` | Noninterest expense | `lender-pretax-income`, shared | −1 | flow | as for the bank |
| `OperatingExpenses` | Operating expenses | `lender-noninterest-expense`, shared | +1 | flow | as for every company |
| `CompensationExpense` | Salaries and benefits | `lender-operating-expenses`, shared | +1 | flow | as for the bank |
| `LoansNet` | Loans, net of the allowance | `lender-assets`, shared | +1 | balance | the list of the bank, then `MortgageLoansOnRealEstateCommercialAndConsumerNet`, `LoansReceivableFairValueDisclosure` |
| `LoansHeldForSale` (new) | Loans held for sale | `lender-assets` | +1 | balance | `MortgagesHeldForSaleFairValueDisclosure`, `LoansReceivableHeldForSaleNetNotPartOfDisposalGroup`, `LoansReceivableHeldForSaleAmount`, `LoansHeldForSaleFairValueDisclosure` |
| `AvailableForSaleSecurities` | Securities available for sale | `lender-assets`, shared | +1 | balance | as for the bank |
| `HeldToMaturitySecurities` | Securities held to maturity | `lender-assets`, shared | +1 | balance | as for the bank |
| `MortgageSecurities` (new) | Mortgage securities at fair value | `lender-assets` | +1 | balance | `FinancialInstrumentsOwnedMortgagesMortgageBackedAndAssetBackedSecuritiesAtFairValue` |
| `AdvancesToMembers` (new) | Advances to member banks | `lender-assets` | +1 | balance | `FederalHomeLoanBankAdvances` |
| `ServicingRights` (new) | Mortgage servicing rights | `lender-assets` | +1 | balance | `ServicingAssetAtFairValueAmount`, `ServicingAsset`. The first one is a part, see below |
| `LeasedEquipment` (new) | Equipment leased to customers | `lender-assets` | +1 | balance | `PropertySubjectToOrAvailableForOperatingLeaseNet` |
| `RealEstateInvestments` | Real estate and property | `lender-assets`, shared | +1 | balance | as for real estate |
| `EquityMethodInvestments` | Investments in joint ventures | `lender-assets`, shared | +1 | balance | as for real estate |
| `RepurchaseAgreements` | Repurchase agreements | `lender-liabilities`, shared | +1 | balance | statement sum, see below |
| `Borrowings` | Debt | `lender-liabilities`, shared | +1 | balance | statement sum, as for real estate |
| `PreferredEquity` (new) | Preferred stock | none, input of a metric | | balance | `PreferredStockValue` |
| `LoanPurchases` (new) | Loans made and bought | `lender-investing-cash-flow` | −1 | flow | statement sum, see below |
| `LoanCollections` (new) | Loans collected and sold | `lender-investing-cash-flow` | +1 | flow | statement sum, see below |
| `LoansOriginatedNet` | Net change in loans | `lender-investing-cash-flow`, shared | −1 | flow | as for the bank |

The elements of the three new statement sums. `RepurchaseAgreements` has the root `Liabilities`. The two sums of loans
have the root `NetCashProvidedByUsedInInvestingActivities`:

| Concept | Elements |
| ------- | -------- |
| `RepurchaseAgreements` | `SecuritiesSoldUnderAgreementsToRepurchase`, `SecuritySoldUnderAgreementToRepurchaseAfterOffsetSubjectToMasterNettingArrangement`, `AssetsSoldUnderAgreementsToRepurchaseRepurchaseLiability`, `SecuritiesSoldUnderAgreementsToRepurchaseGross`, `SecuritiesLoanedOrSoldUnderAgreementsToRepurchaseFairValueDisclosure` |
| `LoanPurchases` | `PaymentsToAcquireLoansHeldForInvestment`, `PaymentsToAcquireFinanceReceivables`, `PaymentsToAcquireLoansReceivable`, `PaymentsToAcquireNotesReceivable`, `PaymentsToAcquireLoansAndLeasesHeldForInvestment`, `PaymentsToAcquireReceivables`, `PaymentsForFederalHomeLoanBankAdvances` |
| `LoanCollections` | `ProceedsFromPrincipalRepaymentsOnLoansAndLeasesHeldForInvestment`, `ProceedsFromCollectionOfFinanceReceivables`, `ProceedsFromCollectionOfLoansReceivable`, `ProceedsFromCollectionOfNotesReceivable`, `ProceedsFromSaleOfLoansHeldForInvestment`, `ProceedsFromSaleOfFinanceReceivables`, `ProceedsFromSaleAndCollectionOfReceivables`, `ProceedsFromLoanAndLeaseOriginationsAndPrincipalCollections1`, `ProceedsFromFederalHomeLoanBankAdvances` |

The groups of the lender template:

| Group | Kind | Parent | Start | Closed |
| ----- | ---- | ------ | ----- | ------ |
| `net-interest-income` | breakdown | `NetInterestIncome` | | yes |
| `lender-pretax-income` | step | `PretaxIncome` | `NetInterestIncome` | no |
| `lender-provision` | breakdown | `ProvisionForCreditLosses` | | no |
| `lender-noninterest-income` | breakdown | `NoninterestIncome` | | no |
| `lender-noninterest-expense` | breakdown | `NoninterestExpense` | | no |
| `lender-operating-expenses` | breakdown | `OperatingExpenses` | | no |
| `lender-assets` | breakdown | `Assets` | | no |
| `lender-liabilities` | breakdown | `Liabilities` | | no |
| `lender-investing-cash-flow` | breakdown | `InvestingCashFlow` | | no |

- **Required concepts:** none beyond those of every template. 35 of the 113 companies give no net interest income, neither
  filed nor derived. 28 of them report `Revenues` and get the template of "Lines of the Finance Company". The other 7 stay here
  without a start: Toyota Motor Credit, American Honda Finance, Blackstone Mortgage Trust, OppFi, BlackRock Monticello,
  Sunrise Realty, and Advanced Flower.
- **Placement of `InvestmentGains`.** It is a child of `fund-net-income`, and the lender shares it. If STA-1129 merges before STA-1130, it adds
  the concept with this placement.
- **A parent without a value is transparent.** So `ProvisionForLoanLosses` stands for
  `ProvisionForCreditLosses`, and `OperatingExpenses` for `NoninterestExpense`. The second source
  stays a concept of its own, because the alias lists hold for every template. An element for loans only is
  no alias of the provision of a bank.
- **The step starts from `NetInterestIncome`, not from `Revenue`.** 14 lenders file both `Revenues` and
  `InterestIncomeExpenseNet`, and the two amounts differ in all 14. So the layout of a lender
  has no row for `Revenue`, and rule 4 of "Layout of a Template" leaves out `GrossProfit` and
  `OperatingIncome` too. `Revenue` keeps its value as a fact
  ([ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 9).
- **`Borrowings` has one definition.** It is the statement sum of "Lines of Real Estate". Nine elements of its list come from lenders:
  the consolidated obligations of the Federal Home Loan Banks, warehouse lines, other secured debt, and debt at fair value. For
  real estate, they change only Welltower: its secured debt of 2,813.8 million USD counts too.
- **The broker-dealer gets the same sum.** Five of 10 broker-dealers report repurchase agreements, such as StoneX with 13,551.0 million USD. The sum
  equals their `SecuritiesSoldUnderAgreementsToRepurchase`. So no line and no other share of "Lines of the Broker-Dealer" changes.
- **Repurchase agreements count once.** `RepurchaseAgreements` is a statement sum too. In none of the 113 filings is an
  element of one sum below a counted element of the other. A lender that files `SecuredDebtRepurchaseAgreements`, such as Claros
  Mortgage Trust, has the amount only in `Borrowings`.
- **`DebtInstrumentCarryingAmount` is not in the list.** It adds a value to no lender and to one fund.
- **The sums of loans leave out the notes.** In 9 filings, such as Credit Acceptance and FS Credit Real Estate, a note
  repeats or splits the loans made or collected. A plain sum counts these amounts too, and the median other share of
  `InvestingCashFlow` is then 25%, not 18%.
- **`ServicingRights` keeps a part in its alias list.** The part rule loses 2 correct values of 22. It gives Redwood Trust no value, and loanDepot
  a rounded 1,700.0 million USD from a note. Their balance sheets show 302.2 and 1,658.2 million USD at fair value.
- **Concepts without a row:** `PropertyPlantEquipment`, `ShortTermDebt`, and `LongTermDebt`. `RealEstateInvestments` and `Borrowings` hold
  their amounts.
- **The two new elements of `LoansNet`** come last. They give a value to 5 banks that have none today:
  Kentucky First Federal, SB Financial, Atlantic Union, Magyar, and Eagle Financial Services. For the last four, the
  value is the fair value from a note. STA-1129 must check them before it adds the alias.

The template checks of the lender. The finance company has them too:

| Check | Terms | Relation | Whole | Holds in |
| ----- | ----- | -------- | ----- | -------- |
| `lender-debt` | `Borrowings` plus `RepurchaseAgreements` | `AtMost` | `Liabilities` | 96 of 96 10-Ks with one of the two |
| `lender-loans` | `LoansNet` | `AtMost` | `Assets` | 72 of 72 |

The closed group `net-interest-income` has the check of every closed group. It holds in 44 of 49 10-Ks. `lender-pretax-income` is open, so it
gets no check. In 18 of the 20 10-Ks with a value for each member, its lines add up to `PretaxIncome`. `OperatingExpenses` counts there for a missing
`NoninterestExpense`.

The median other share, first with the lines of every template and then with these lines:

| Total | Filings | Before | After | At most 25% after |
| ----- | ------- | ------ | ----- | ----------------- |
| `Assets` | 113 | 98% | 16% | 69 |
| `Liabilities` | 113 | 100% | 23% | 58 |
| `InvestingCashFlow` | 110 | 97% | 18% | 57 |
| `FinancingCashFlow` | 112 | 21% | 21%, no new line | 58 |

Each median meets the target of 25%. Without the finance companies, the median is 17% for `Assets` and 25% for `Liabilities`.

With the rule for overlapping lines, the lines are never more than `Assets` or `Liabilities`. In the two breakdowns, it changes the
amounts of four filings, all in `Assets` and all by test 4:

| Filing | Left out | Lines above `Assets` without the rule |
| ------ | -------- | ------------------------------------- |
| Consumer Portfolio Services | `MortgageSecurities` | 3,582.9 million USD |
| Cherry Hill | `ServicingRights` and the right-of-use asset | 157.9 |
| CIM Group | Intangible assets and the right-of-use asset | 44.8 |
| Dynex | Securities available for sale | 230.2 |

In the step `lender-pretax-income`, 78 filings have a start. Test 1 changes none of them, test 2 changes two, and test 3 changes two. The values are in million USD:

| Filing | Accession number | Left out | Why | Other line without the rule | Other line |
| ------ | ---------------- | -------- | --- | --------------------------- | ---------- |
| Consumer Portfolio Services | 0001683168-26-001856 | `OperatingExpenses`, 406.5 | It holds the interest expense of 232.0 | 246.7 | −159.7 |
| Principal Credit Real Estate | 0001628280-26-021465 | `OperatingExpenses`, 20.8 | It holds the interest expense of 14.7 | 17.2 | −3.5 |
| Beneficient | 0001775734-26-000018 | Provision, 1.0 | `OperatingExpenses` holds it | −27.1 | −28.1 |
| Chicago Atlantic Real Estate Finance | 0001193125-26-103027 | Provision, 0.7 | `NoninterestExpense` holds it | 0.9 | 0.2 |

- **Known limit: no arcs.** In 10 of the 78 filings, the linkbase places nothing below the start. Then test 1 finds no overlap. Test 2 then sees only the elements of the start.

The end of the two steps follows "The income statement wins over the tax note". 3 of the 113 filings report both the alias and the first part of `PretaxIncome`: General Motors
Financial, TPG Mortgage, and HA Sustainable Infrastructure. Each subtracts its tax from the alias, so the alias stays.

A script measured the values of the three sections for lenders, finance companies, and funds. It approximates the crate, so the build can differ by some
points. The repository does not hold the script.

The members in million USD, for the 10-K of 2025. A dash means that the filing has no standard element:

| Filing | Interest income | Interest expense | `NetInterestIncome` | Provision | Noninterest income | Expenses | `PretaxIncome` |
| ------ | --------------- | ---------------- | ------------------- | --------- | ------------------ | -------- | -------------- |
| Annaly | 5,959.2 | 4,823.7 | 1,135.5 | 0.0 | – | – | 2,044.8 |
| AGNC | 3,523 | 2,848 | 675 | – | – | 127 | – |
| OneMain | 5,455 | – | 4,183 | 1,997 | 720 | 1,905 | 1,001 |

| Filing | `LoansNet` | Securities | `Assets` | `RepurchaseAgreements` | `Borrowings` | `Liabilities` |
| ------ | ---------- | ---------- | -------- | ---------------------- | ------------ | ------------- |
| Annaly | 5,020.8 | 91,287.6 available for sale | 135,609.8 | 81,865.7 | 1,075.0 | 119,449.9 |
| AGNC | – | 81,003 mortgage securities | 115,077 | 85,286 | 56 | 102,684 |
| OneMain | 21,177 | 1,532 available for sale | 27,388 | – | 22,694 | 23,987 |

- **Known limit: no `Borrowings`.** 25 of the 113 filings give none. Some, such as Dynex, have only
  repurchase agreements. Others, such as MFA Financial, John Deere Capital, and Federal Agricultural Mortgage, use elements of their own. Fannie Mae and TPG RE Finance report the standard element only with a dimension.
- **Known limit: no linkbase.** Sachem Capital has no calculation linkbase, so it gets no statement sum.
- **Known limit: securitized debt.** Annaly (28,919 million USD) and Starwood Property Trust (32,804 million USD) use an extension
  element for the debt of their trusts. The amount stays in the other line.
- **Known limit: investment gains.** Annaly reports its net servicing income, and AGNC its gains on derivatives and its unrealized gains,
  under extension elements. They land in the other line of the step.
- **Known limit: gross and net loans.** Some filers report only the loans before the allowance. They get no
  `LoansNet`.

#### Lines of the Finance Company

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 9, and
> [ADR 0142](../docs/adr/0142-industry-template-per-filing.md), Amendment 5. Not built. STA-1129 builds the template and its two
> rules. It builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built. STA-1134 builds the metrics.

A finance company lends money too, but its income statement starts with gross revenue, and its interest is one of its costs.
Ford Credit, GM Financial, and Credit Acceptance are examples. The template `finance_company` holds the second start of a lender. All counts are from the
113 lenders of the section above.

**When it applies.** The rules `finance-assets` and `finance-industry` choose it ("Planned Template Rules"). They match 28 of
the 113 companies. The counts below cover 27 of them. The first period of Rithm Perpetual Life is shorter than a year.

**One start per company.** Silver gives each filing its template. Gold gives the company the template on which two annual filings in a row agree
(ADR 0142, Amendment 4). So all periods of a company have one layout, and a single filing does not change it. In the filings for the periods
from September 2025 to June 2026, 4 companies have filings of both templates: Rithm Capital, PRA Group, CNL Strategic Residential,
and CIM Group. Between the 10-K of 2019 and that of 2025, 7 companies change from one to the other, for example
Enova and Walker & Dunlop.

The lines of the income statement. The balance sheet and the cash flow have the groups, lines, and rules of the lender. Every cost is
a positive value with the weight −1:

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `Revenue` | Total revenue | start of `finance-pretax-income` | | flow | as for every company |
| `InterestExpense` | Interest expense | `finance-pretax-income`, shared | −1 | flow | as for every company |
| `ProvisionForCreditLosses` | Provision for credit losses | `finance-pretax-income`, shared | −1 | flow | as for the bank, with the child `ProvisionForLoanLosses` of the lender |
| `LeasedEquipmentDepreciation` (new) | Depreciation of leased equipment | `finance-pretax-income` | −1 | flow | `OperatingLeasesIncomeStatementDepreciationExpenseOnPropertySubjectToOrHeldForLease` |
| `SellingGeneralAdmin` | General and administrative | `finance-pretax-income`, shared | −1 | flow | as for every company |
| `EquityMethodIncome` | Income of joint ventures | `finance-pretax-income`, shared | +1 | flow | as for real estate |

The group `finance-pretax-income` is an open step from `Revenue` to `PretaxIncome`. Rule 4 of "Layout of a Template" leaves out
`GrossProfit` and `OperatingIncome`:

```text
Total revenue
  Interest expense
  Provision for credit losses
  Depreciation of leased equipment
  General and administrative
  Income of joint ventures
  Other items
Pretax income
```

- **`InterestExpense`, not `OperatingInterestExpense`.** 23 of the 27 report an element of the first concept, and 16 one of the second.
  GM Financial files `InterestExpenseNonoperating`, and Affirm files `InterestExpenseDebt`.
- **No row for `OperatingExpenses`.** Its content differs. For UWM it includes the interest, for John Deere Capital the provision and the
  depreciation, and for Credit Acceptance neither. `CostsAndExpenses` has the same problem: Ford Credit leaves out its interest.
- **No row for `CompensationExpense`.** Some filers, such as World Acceptance, report it as a part of their general and administrative
  expense. Next to each other, the two lines count it twice.
- **Required concepts:** `Revenue` and `InterestExpense`.

How the step fits, for the 27 companies:

| Measure | Result |
| ------- | ------ |
| Companies without net interest income that get a start | 27 of 35 |
| With the end of the step, `PretaxIncome` | 23 of 27 |
| `InterestExpense` is at most `Revenue` | 23 of 23 |
| The lines give `PretaxIncome` within 0.5% of `Revenue` | 1 of 23, World Acceptance |
| The other line is at most 25% of `Revenue` | 11 of 23 |
| The other line is a cost, or at most 0.5% of `Revenue` | 21 of 23 |
| Median other line | 39% of `Revenue` |

In the two others, Starwood Property Trust and Bimini Capital, the other line is an income.

Test 1 of "Overlapping lines" changes one filing, Redwood Mortgage Investors IX (0001193125-26-154932). Its `Revenues` of 5.1 million USD is already after
its interest expense of 0.05 million, so the step leaves out `InterestExpense`. It reports no pretax income. The other tests change none. In 2 of the
27 filings, the linkbase places nothing below `Revenues`, so test 1 finds no overlap there. Test 2 then sees only the elements of the start.

The step shows where the interest goes, but it is no identity. So its only template check is `finance-interest`: `InterestExpense` `AtMost` `Revenue`. The
largest costs without a line are servicing, marketing, and changes in fair value, and most filers use elements of their own for them.

The median other share of the 27, as `industrial` and as `finance_company`:

| Total | `industrial` | `finance_company` | At most 25% |
| ----- | ------------ | ----------------- | ----------- |
| `Assets` | 95% | 10% | 18 of 27 |
| `Liabilities` | 26% | 13% | 15 of 27 |

The members in million USD, for the 10-K of fiscal year 2025. A dash means that the filing has no standard element:

| Line | Ford Credit | Caterpillar Financial | John Deere Capital | Credit Acceptance |
| ---- | ----------- | --------------------- | ------------------ | ----------------- |
| `Revenue` | 14,106.0 | 3,634.0 | 4,935.1 | 2,317.2 |
| `InterestExpense` | 7,133.0 | 1,388.0 | 2,450.9 | 462.9 |
| Provision | 528.0 | 106.0 | – | 616.1 |
| `LeasedEquipmentDepreciation` | 2,522.0 | 699.0 | 729.5 | – |
| `SellingGeneralAdmin` | – | 666.0 | 458.0 | 161.4 |
| `EquityMethodIncome` | – | – | 4.6 | – |
| Other line | −1,366.0 | −41.0 | −400.8 | −511.4 |
| `PretaxIncome` | 2,557.0 | 734.0 | 900.5 | 565.4 |
| `Borrowings` | 141,417.0 | 32,617.0 | – | 6,353.9 |
| `Liabilities` | 147,649.0 | 35,086.0 | 54,059.5 | 7,108.1 |

- **Known limit: interest under an element of the filer.** PACCAR Financial, Rithm Capital, Regional Management, and Pagaya
  have no `InterestExpense`. The amount stays in the other line.
- **Known limit: Toyota Motor Credit and American Honda Finance.** They report no `Revenues`, only financing revenue by kind and a
  net total under an element of their own. They stay `lender`, and their income statement has no start.

#### Lines of the Investment Fund

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 9. Not
> built. STA-1123 adds the template `investment_fund`. STA-1130 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is
> built. STA-1134 builds the metrics.

**One template serves business development companies and commodity trusts.** Both hold investments at fair
value, pay a manager, and report net assets, a net asset value per share, and gains. They differ in what stays
empty: 2 of the 101 funds with the SIC code 6221 report a borrowing, and 3 report an incentive fee. Of
the 195 others, 153 borrow and 90 report an incentive fee. The reader hides an empty row, so a second template
adds no line. The counts are from the latest 10-K of 296 active funds, in the same files.

The template uses shared lines, the statement sum `Borrowings`, and the rule for overlapping lines. `FundExpenses`, `InvestmentIncomeTax`, and `InvestmentsBought` are positive values with the weight −1.
A gain is positive, and a loss is negative.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `InvestmentIncome` (new) | Investment income | `fund-net-investment-income` | +1 | flow | `GrossInvestmentIncomeOperating`, `InvestmentIncomeInterestAndDividend`, `InterestAndDividendIncomeOperating`. Part: `InvestmentIncomeInterest` |
| `FundExpenses` (new) | Expenses, net of waivers | `fund-net-investment-income` | −1 | flow | `InvestmentCompanyExpenseAfterReductionOfFeeWaiverAndReimbursement`, `InvestmentIncomeInvestmentExpense`, `OperatingExpenses` |
| `ManagementFees` (new) | Management fees | `fund-expenses` | +1 | flow | `ManagementFeeExpense`, `SponsorFees` |
| `IncentiveFees` (new) | Incentive fees | `fund-expenses` | +1 | flow | `IncentiveFeeExpense` |
| `OperatingInterestExpense` | Interest expense | `fund-expenses`, shared | +1 | flow | the list of the bank, then `InterestAndDebtExpense` |
| `NetInvestmentIncome` | Net investment income | start of `fund-net-income` | | flow | as for the insurer |
| `InvestmentIncomeTax` (new) | Taxes on investment income | `fund-net-income` | −1 | flow | `InvestmentIncomeOperatingTaxExpenseBenefit` |
| `InvestmentGains` (new) | Gains on investments | `fund-net-income` | +1 | flow | the list below |
| `RealizedInvestmentGains` (new) | Realized gains | `investment-gains` | +1 | flow | the list below |
| `UnrealizedInvestmentGains` (new) | Unrealized gains | `investment-gains` | +1 | flow | the list below |
| `InvestmentsAtFairValue` (new) | Investments at fair value | `fund-assets` | +1 | balance | `InvestmentOwnedAtFairValue`, `CryptoAssetFairValue`, `InvestmentInPhysicalCommodities` |
| `Borrowings` | Debt | `fund-liabilities`, shared | +1 | balance | statement sum, as for real estate |
| `PayableForInvestments` (new) | Payable for investments bought | `fund-liabilities` | +1 | balance | `PayableInvestmentPurchase` |
| `DistributionsPayable` (new) | Distributions payable | `fund-liabilities` | +1 | balance | `DistributionPayable`, `DividendsPayableCurrentAndNoncurrent` |
| `ManagementFeesPayable` (new) | Management fees payable | `fund-liabilities` | +1 | balance | `ManagementFeePayable` |
| `NetAssetValuePerShare` (new) | Net asset value per share | none, a line of its own | | balance | `NetAssetValuePerShare` |
| `InvestmentsBought` (new) | Investments bought | `fund-operating-cash-flow` | −1 | flow | `PaymentsForPurchaseOfInvestmentOperatingActivity`, `PaymentsForPurchaseOfSecuritiesOperatingActivities` |
| `InvestmentsSold` (new) | Investments sold and repaid | `fund-operating-cash-flow` | +1 | flow | `ProceedsFromDispositionOfInvestmentOperatingActivity`, `ProceedsFromSaleOfSecuritiesOperatingActivities` |

The alias lists of the gains. Each list starts with the widest element:

| Concept | Alias list |
| ------- | ---------- |
| `InvestmentGains` | `InvestmentCompanyRealizedAndUnrealizedGainLossOnInvestmentAndForeignCurrency`, `RealizedAndUnrealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionOperatingAfterTax`, `RealizedAndUnrealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionPriceChangeOperatingAfterTax`, `RealizedAndUnrealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionPriceChangeOperatingBeforeTax`, `RealizedAndUnrealizedGainLossInvestmentAndDerivativeOperatingAfterTax`, `RealizedAndUnrealizedGainLossInvestmentAndDerivativeOperatingBeforeTax`, `GainLossOnInvestments` |
| `RealizedInvestmentGains` | `RealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionOperatingAfterTax`, `RealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionPriceChangeOperatingAfterTax`, `RealizedGainLossInvestmentAndDerivativeOperatingAfterTax`, `RealizedInvestmentGainsLosses`. Part: `DebtAndEquitySecuritiesRealizedGainLoss` |
| `UnrealizedInvestmentGains` | `UnrealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionOperatingAfterTax`, `UnrealizedGainLossInvestmentDerivativeAndForeignCurrencyTransactionPriceChangeOperatingAfterTax`, `UnrealizedGainLossInvestmentAndDerivativeOperatingAfterTax`, `UnrealizedGainLossOnInvestments`, `DebtAndEquitySecuritiesUnrealizedGainLoss` |

The groups of the investment fund. All are open:

| Group | Kind | Parent | Start |
| ----- | ---- | ------ | ----- |
| `fund-net-investment-income` | breakdown | `NetInvestmentIncome` | |
| `fund-expenses` | breakdown | `FundExpenses` | |
| `fund-net-income` | step | `NetIncome` | `NetInvestmentIncome` |
| `investment-gains` | breakdown | `InvestmentGains` | |
| `fund-assets` | breakdown | `Assets` | |
| `fund-liabilities` | breakdown | `Liabilities` | |
| `fund-operating-cash-flow` | step | `OperatingCashFlow` | `NetIncome` |

- **Required concepts:** `InvestmentsAtFairValue`. 262 of 296 funds report it. The other 34 get a
  `MissingRequired` finding.
- **`NetAssetValuePerShare` only shows for a fund.** Its placement is `Top`, so `Template::own_tops()` lists it for
  `investment_fund`, and `statement_layout` leaves it out of every other template. Until the groups of the fund exist, it
  leaves it out for every template.
- **Net assets are `Equity`.** The row has the label "Net assets". A fund that reports only `AssetsNet` gets its `Equity` from
  `Assets` less `Liabilities`. `AssetsNet` equals this difference in 169 of 180 filings. In the other 11, it differs, for
  example by its scale (Runway Growth Finance) or its sign (Sixth Street Specialty Lending). So it is no alias of `Equity`.
- **Two parts.** The part rule loses no correct value. `InvestmentIncomeInterest` gives no value for Apollo Asset Backed Credit,
  Manulife Private Credit, and Muzinich BDC, because they also report dividends. The interest alone is too low there.
  `DebtAndEquitySecuritiesRealizedGainLoss` loses none.
- **Expenses after the waiver come first.** The step from income to net investment income then holds in 127 of
  153 filings. With `InvestmentIncomeInvestmentExpense` first, it holds in 96.
- **`InterestAndDebtExpense`** joins the shared list of `OperatingInterestExpense`, after the elements of the bank. 37 funds
  report it and none of the others. STA-1130 must check its effect on the other templates.
- **No row for `Revenue`, `PretaxIncome`, or `OperatingIncome`.** 12 of 296 funds file `Revenues`. `fund-net-income` leads from
  `NetInvestmentIncome` to `NetIncome`, so rule 4 of "Layout of a Template" leaves out the steps between
  ([ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 9).
- **The purchases of a fund are operating cash flows.** Only 4 of 296 funds report an investing cash flow with an
  amount. `fund-operating-cash-flow` joins the step `operating-cash-flow`, which has the same parent and start (rule 1 of "Layout of a
  Template"). So the rows for depreciation and share-based compensation stay.

The template checks of the investment fund:

| Check | Terms | Relation | Whole | Holds in |
| ----- | ----- | -------- | ----- | -------- |
| `fund-investments` | `InvestmentsAtFairValue` | `AtMost` | `Assets` | 262 of 262 10-Ks |
| `fund-borrowings` | `Borrowings` | `AtMost` | `Liabilities` | 155 of 155 |

These relations get no check, because they fail in correct filings:

| Relation | Holds in |
| -------- | -------- |
| `InvestmentIncome` less `FundExpenses` equals `NetInvestmentIncome` | 127 of 153 |
| The start of `fund-net-income`, less the tax, plus the gains equals `NetIncome`, before the rule for overlapping lines | 160 of 195 |
| `ManagementFees` is at most `FundExpenses`. A fund can report the fee before a waiver and its expenses after it | 206 of 218 |

The median other share, with the method of the lender:

| Total | Filings | Before | After | At most 25% after |
| ----- | ------- | ------ | ----- | ----------------- |
| `Assets` | 296 | 99% | 2% | 262 |
| `Liabilities` | 273 | 100% | 7% | 160 |
| `InvestingCashFlow` | 4 | 34% | not measurable | |
| `FinancingCashFlow` | 224 | 1% | 1%, no new line | 167 |

With the rule for overlapping lines, the lines are never more than `Assets` or `Liabilities`. Test 3 changes no filing there. Without test 4, the lines are more than `Assets` in 2
filings, Figure Certificate and United States Brent Oil, and more than `Liabilities` in 6. In those 6, such as Ares Capital, the
line left out is `DistributionsPayable`.

In the step `fund-net-income`, 220 filings have a start. The rule changes nine of them. The values are in million USD:

| Filing | Left out | Test | Why |
| ------ | -------- | ---- | --- |
| Hercules Capital, Oaktree Strategic Credit, PennantPark Floating Rate, Antares Strategic Credit, Antares Private Credit | `InvestmentIncomeTax`, 0.2 to 5.8 | 1 | `NetInvestmentIncome` is already after this tax |
| BC Partners Lending | `InvestmentIncomeTax`, 0.1 | 3 | `InvestmentGains` is already after this tax |
| Barings BDC, Barings Capital Investment, Barings Private Credit | `InvestmentGains`, 75.2 to 222.1 | 2 | The filing tags its net increase in net assets with the element of the gains. So `InvestmentGains` holds `NetInvestmentIncome` too |

"Overlapping lines" holds the test cases of Hercules Capital and Barings BDC.

- **Known limit: no arcs.** In 14 of the 220 filings, the linkbase places nothing below the start. Then test 1 finds no overlap. Test 2 then sees only the elements of the start.

The members in million USD. The year of SPDR Gold Trust ends on 2025-09-30, the others on 2025-12-31:

| Filing | `InvestmentIncome` | `FundExpenses` | `NetInvestmentIncome` | Tax | `InvestmentGains` | `NetIncome` |
| ------ | ------------------ | -------------- | --------------------- | --- | ----------------- | ----------- |
| Ares Capital | 3,052 | 1,594 | 1,458 | 43 | −116 | 1,299 |
| Main Street Capital | 566.4 | 199.7 | 366.7 | – | 54.6 realized, 98.9 unrealized | 493.4 |
| SPDR Gold Trust | – | 363.1 | −363.1 | – | 35,916.6 | 35,553.5 |

| Filing | `InvestmentsAtFairValue` | `Assets` | `Borrowings` | `Liabilities` | Net assets | Per share (USD) |
| ------ | ------------------------ | -------- | ------------ | ------------- | ---------- | --------------- |
| Ares Capital | 29,484.8 | 31,235 | 15,991 | 16,917 | 14,318 | 19.94 |
| Main Street Capital | 5,518.1 | 5,681.7 | 2,457.6 | 2,687.8 | 2,993.9 | 33.33 |
| SPDR Gold Trust | 124,430.3 | 124,571.1 | – | 38.3 | 124,532.9 | 352.09 |

The step holds for Ares Capital and SPDR Gold Trust. For Main Street Capital, the other line is −26.8 million USD: its
taxes on income and on gains use an extension element and an element that no line holds.

- **Known limit: `InvestmentIncomeNet`.** It is the second alias of `NetInvestmentIncome`. Of the 27 funds that report both
  elements, 21 have two amounts. The second can be the income before the expenses. The alias counts only if the filing
  does not report the first. That holds for 46 funds.
- **Known limit: two bases of expenses.** The first element of `FundExpenses` is after waivers, in 108 funds. In 137 other funds, the
  value comes from the second or third element, and it can be before a waiver. So a comparison of two funds can mix the two bases.
- **Known limit: short periods.** A new fund reports a year of less than 12 months. The counts leave it out.
- **Known limit: redemptions.** Commodity pools use extension elements for their redemptions payable, so this amount
  stays in the other line of `Liabilities`.
- **Known limit: gains before or after tax.** The lists hold elements of both kinds. The tax on gains lands in the
  other line if the filer reports the gains before tax.

#### Shared Lines of the Utility, Oil and Gas, and Health Plan Templates

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 10. Not built.
> STA-1131 (`utility`), STA-1132 (`oil_gas`), and STA-1133 (`health_plan`) build the concepts only after STA-957 is built ("Order"), and add the groups only after
> STA-1234 is built ("Overlapping lines"). STA-1126 builds the rules of "Shared Lines and Statement Sums" first. The first of the
> three tickets to merge also builds the shared concepts of this section.

The three templates take every row of `industrial`, except the steps that `operating-income-from-costs` replaces.
Their companies report one total of costs, and seldom a gross profit. So the income statement leads from
`Revenue` less `TotalCosts` to `OperatingIncome`.

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `TotalCosts` | Total costs and expenses | `operating-income-from-costs` | −1 | flow | Statement sum, see below |
| `CostOfSales` | Cost of sales | `total-costs` | +1 | flow | Statement sum, see below |
| `SellingGeneralAdmin` | Administrative expense | `total-costs`, shared | +1 | flow | As for every company |
| `TaxesOtherThanIncome` | Taxes other than income taxes | `total-costs` | +1 | flow | Statement sum, see below |
| `DepreciationExpense` | Depreciation, depletion, and amortization | `total-costs`, shared | +1 | flow | As for real estate |
| `TotalProperty` | Property, with utility plant and oil and gas property | `property` | +1 | balance | Statement sum, see below |
| `CurrentPayablesAndAccruedLiabilities` | Accounts payable and accrued liabilities | `combined-current-liabilities` | +1 | balance | `AccountsPayableAndAccruedLiabilitiesCurrent`, only if the filing reports no `AccountsPayableCurrent` and no `AccruedLiabilitiesCurrent` |
| `CurrentBorrowings` | Debt, current | `combined-current-liabilities` | +1 | balance | The elements that the sum of `Borrowings` adds and that lie below `LiabilitiesCurrent` in the same role |
| `NoncurrentBorrowings` | Debt, noncurrent | `noncurrent-debt` | +1 | balance | The other elements that the sum of `Borrowings` adds |
| `AssetRetirementObligations` | Asset retirement obligations | `asset-retirement` | +1 | balance | `AssetRetirementObligationsNoncurrent` |

The elements of each statement sum:

| Concept | Elements |
| ------- | -------- |
| `TotalCosts` | `CostsAndExpenses`, `BenefitsLossesAndExpenses`, `UtilitiesOperatingExpense`, `OperatingExpenses`, `OperatingCostsAndExpenses`, `CostOfRevenue`, `CostOfGoodsAndServicesSold` |
| `CostOfSales` | `CostOfRevenue`, `CostOfGoodsAndServicesSold`, `CostOfGoodsAndServiceExcludingDepreciationDepletionAndAmortization`, `UtilitiesOperatingExpenseProductsAndServices` |
| `TaxesOtherThanIncome` | `ProductionTaxExpense`, `TaxesExcludingIncomeAndExciseTaxes`, `UtilitiesOperatingExpenseTaxes`, `TaxesOther`, `RealEstateTaxExpense` |
| `TotalProperty` | `PropertyPlantAndEquipmentNet`, `PublicUtilitiesPropertyPlantAndEquipmentNet`, `OilAndGasPropertySuccessfulEffortMethodNet`, `OilAndGasPropertyFullCostMethodNet` |

`DepreciationExpense` and `ImpairmentExpense` have one list for all templates, in "Lines of Real Estate". The elements of utilities and of oil
and gas companies in it change no value of the 210 real estate 10-Ks. `DepreciationExpense` is a cost line of the income statement.
`DepreciationAmortization` is the amount that the cash flow statement adds back, and it can hold more.

If only `CostOfRevenue` and `CostOfGoodsAndServicesSold` are left in step 4 of the statement sum, `TotalCosts` has no value. They are
then one cost next to others, not the total. OGE Energy and Genie Energy report no total of costs, and so have none.

An element stands **beside the total** if it meets all of these conditions in the role that gives the sum:

- It has a value other than 0, and the calculation subtracts it from `OperatingIncomeLoss`.
- At least one element of the sum also lies below `OperatingIncomeLoss`.
- It is no element of the sum. It lies below no element of the sum, and no element of the sum lies below it.

If an element beside the total is in the fixed list, `TotalCosts` has no value, because it leaves out a cost. If `TotalCosts` has a value, any other
element beside the total counts in no line of it, such as an impairment or an extension element of the fuel rule.

**What stays and what goes.** Neither case changes another value in silver.

- **`TotalCosts` has no value.** The cost lines keep their values and their rows, also the line beside the total. The groups below `TotalCosts` get no other line, and the
  `AtMost` checks against it do not run. In the layout, the cost lines of all its breakdowns stand for `TotalCosts` in the step from `Revenue`, as `statement_layout` joins them. So the other
  line of the step on the page holds only the costs without a name. The company file has no `TotalCosts` for this period, so gold needs no other signal. No metric reads the concept.
  - **The tree counts only the first breakdown** ("Other" Lines), and this stays so. The step is open, so no derivation reads it, and `NegativeOther` does not cover it. Only
    `MixedStarts` reads it: without `TotalCosts`, this check does not see another exact start in a line of the second breakdown.
  - **The finding.** `check_required` reports `MissingRequired` with the reason `Untagged`, because the sum gives no candidate. The filing still tags a total.
- **An element counts in no line.** Its concept keeps its value, so metrics such as `ffo` and `fuel_share` still read it. Only its row in the groups of `TotalCosts`
  goes, and the other line does not subtract it. STA-1234 designs how gold learns of it, also for a statement sum with only some elements beside the total. None of the 161 10-Ks has such a sum. The `AtMost` checks still read the value. So `utility-fuel` fails for Gas Natural for fiscal 2016,
  45.8 against 39.9. This is intended, because it shows that the total is too low.

**The fixed list** holds the elements of these ten lines, without those of `TotalCosts`: `CostOfSales`, `SellingGeneralAdmin`, `TaxesOtherThanIncome`, `DepreciationExpense`,
`FuelAndPurchasedPower`, `OperationsAndMaintenance`, `ProductionCosts`, `TransportationCosts`, `ExplorationExpense`, and `MedicalCosts`. All of them are standard elements of US GAAP.
The list is the same for every filing. `ImpairmentExpense` is not in it, because a total without an impairment is correct.

**Order.** `StandardizeFiling` computes all sums of this section before it calls `assign_template`, and for every filing. So no sum reads the template. Every filing
gets the values, and some are wrong for a company of another template. Today gold writes each concept with a value. So STA-1126 to STA-1133 wait for
[STA-957](https://linear.app/state-machine/issue/STA-957), accessed 2027-01-02, which leaves these concepts out of the company file of such a company. [`gold/DESIGN.md`, "Lines of a template"](../gold/DESIGN.md#statement-layouts),
holds the results that STA-957 must reach. In the latest 10-Ks of the 5,347 other companies:

- `OperationsAndMaintenance`: 330 have `OtherCostAndExpenseOperating` in their calculation, such as Starbucks with 584.6 million USD. It is no maintenance cost there.
- `ProductionCosts`: 48 have `DirectOperatingCosts` there, such as Piedmont Realty with 227.9. It is the cost of its buildings.
- `TotalCosts`: eXp World has 355.0, next to commissions of 4,438.7 under its own element.

The first of the three tickets adds the condition with the whole fixed list. If `TotalCosts` has a value, the cost lines drop each element beside the total before "Overlapping lines" runs.

ONE Gas for fiscal 2020 has a cost beside the total. Its statement shows 537.4 million USD of purchased gas beside a total of 689.3. An empty value is better than a
total that is too low. The counts are in the list below.

The shared groups. All are open:

| Group | Kind | Parent | Start | Templates |
| ----- | ---- | ------ | ----- | --------- |
| `operating-income-from-costs` | step | `OperatingIncome` | `Revenue` | all three |
| `total-costs` | breakdown | `TotalCosts` | | all three |
| `combined-current-liabilities` | breakdown | `CurrentLiabilities` | | all three |
| `noncurrent-debt` | breakdown | `NonCurrentLiabilities` | | all three |
| `property` | breakdown | `NonCurrentAssets` | | `utility`, `oil_gas` |
| `asset-retirement` | breakdown | `NonCurrentLiabilities` | | `utility`, `oil_gas` |

- **Statement sums.** The cost lines, the property, and the debt follow "Shared Lines and Statement Sums". The income
  sums have the income roots of that section, and `TotalProperty` has the root `Assets`. So a value of a note or of the cash flow
  statement does not take the place of a line. Devon tags 14,507 million USD as `CostsAndExpenses` in a note, and its
  income statement has 13,722 in an extension element. All 161 10-Ks below have a calculation linkbase.
- **"Overlapping lines"** runs on all lines of `Assets` together, on all lines of `Liabilities`, on the cost lines of `TotalCosts`, and on the two steps
  `operating-income-from-costs` and `pretax-income`. 15 of the 161 10-Ks lose a line. The value stays in silver, and the metrics and the `AtMost` checks of these templates still read it. The amounts are in million USD:

| Group | Test | 10-Ks that lose a line |
| ----- | ---- | ---------------------- |
| `Assets` | 3 | Pinnacle West: `IntangibleAssets` of 576.0 inside its utility plant |
| `Assets` | 4 | Oncor: `IntangibleAssets` of 1,858.0, a line of a note. Without the test, the lines are 1.6% more than `Assets` |
| `Liabilities` | 3 | Ten 10-Ks, with one or two lines inside `AccruedLiabilities`. Lease liabilities: Amplify, Evolution Petroleum, Coterra, W&T Offshore, and Occidental. Customer liabilities: Kosmos, Vitesse, and Global Water Resources. Both: California Resources. Regulatory liabilities: Genie Energy |
| `TotalCosts` | | None |
| `operating-income-from-costs` | | None |
| `pretax-income` | 3 | Range Resources, Gran Tierra, and CNX: `InterestExpense` of 104.9, 101.3, and 170.6 inside `TotalCosts`. They report no `OperatingIncome`, so the step starts from `Revenue`, and `TotalCosts` joins it |

- **The steps.** 143 10-Ks have the three values: 74 utilities, 59 oil and gas companies, and 10 health plans. In 58 of them,
  the linkbase places nothing below the filed revenue, so test 1 sees no overlap there. In the other 85, no element of `TotalCosts` lies below the revenue.
- **Cost lines.** No cost line of the 161 10-Ks lies completely inside another one, in any role. This includes the filed sum of the fuel. No value of the crate is
  missing for this result: with the aliases of the script for `SellingGeneralAdmin`, two more 10-Ks have the line, and none loses one.
- **Fuel inside the cost of sales.** In the 10-Ks of Tucson Electric for fiscal 2018 to 2021, test 3 leaves out the fuel, because it lies below `CostOfGoodsAndServicesSold`. For
  fiscal 2020, the fuel is 449.6 and `CostOfSales` is 515.0. The lines are then 1,113.9 of total costs of 1,142.6, and without the rule 1,563.5. So
  `total-costs` and `utility-costs` need the rule together. We checked 214 older 10-Ks with a
  filed sum of the fuel and a `TotalCosts`, for fiscal 2016 to 2021 and 2023. Only these 4 need the rule.
- **A total that leaves out a cost.** The condition removes no `TotalCosts` from the 161 10-Ks. It cannot run on 9 of the 153 with a value, because no role
  places the total below an operating income. Below their net income, none of the 9 has a cost of the fixed list beside the total. In the older
  10-Ks of utilities for fiscal 2016 to 2021 and 2023, it removes 11 of 571 values. Each removed total was too low:

| Filer | Fiscal years | Cost beside the total |
| ----- | ------------ | --------------------- |
| ONE Gas | 2016 to 2021 | Purchased gas, 537.4 million USD for 2020 |
| DPL | 2016 to 2018 | Fuel, 268.8 for 2016 |
| El Paso Electric | 2016 and 2017 | Fuel and purchased power, 173.7 and 59.7 for 2016 |

  In the latest 10-K of ONE Gas, the sum has both elements, so the total stays. [STA-1231](https://linear.app/state-machine/issue/STA-1231), accessed
  2027-01-02, covers the missing total of ONE Gas, the low total of Gas Natural, and the layout of Tucson Electric.
- **Every other company.** 5,347 other companies have a 10-K in the 12 months of the data. In their latest 10-Ks, the condition removes 50 of 3,468 values, such as that of Carnival. 49 of them are
  too low. Antero Midstream loses a correct total of 543.8: its statement takes an amortization of 70.7 off the revenue. After STA-957, no page and no company file of these companies has the line.
- **Lines beside the total.** None of the 161 10-Ks has one, so none has an impairment there. For the 9 without an operating income, the search read below the
  pretax or net income. In the older 10-Ks, the fuel of Gas Natural for fiscal 2016 and of Summer Energy for fiscal 2017 stands beside the total.
- **Why the list has no impairment.** With it, the condition also removes `TotalCosts` from three older 10-Ks of Calpine. Their impairments are 0.1% to 0.5% of the
  total. It also removes those of Federal Realty, Transocean, and Seadrill.
- **Year and quarters.** 444 10-Qs of the 161 companies in the 12 months of the data have a `TotalCosts`. The condition removes none. Of the older filers, ONE Gas, El Paso
  Electric, and DPL have a 10-Q for the second quarter of 2017 in the data. It loses its total as the 10-K does. Of the 50 other companies, 41 also lose
  the total in the 10-Q for the third quarter. 7 have no such 10-Q in the data. DynaResource reports no total there, and Deep Isolation keeps it. Blaize and Saga
  Communications lose only that of the 10-Q. If only one of the two has a total, the fourth quarter stays empty.
- **Known limit: a cost beside the total outside the list.** The condition sees no extension element, and no standard element outside the list. The total can then be too
  low, and the other line of the step to the operating income holds the cost. These counts are of elements over 1% of the total:
  - **The 161 10-Ks:** none.
  - **Older 10-Ks of utilities:** 11 of the 560 totals that stay. Four are too low: Gas Natural for fiscal 2016, Summer Energy for 2017, and Oklahoma Gas and Electric for
    2016 and 2017. Their energy cost stands beside the total. The other 7 are customer credits of Cleco and interest of Chugach Electric.
  - **Other companies:** 51 of 3,418. 38 have an extension element there, and 23 a standard one. Some of these are no costs, such as sales returns.
  - **`OperatingLeaseExpense`**, the production cost of 26 oil and gas companies, stands beside the total in none of these 10-Ks.
- **Known limit: no `Liabilities`.** 74 of 161 companies report no `Liabilities`, so test 4 does not run on their lines. Only HighPeak Energy has lines above the
  total then, by 3.7%. It tags its total current liabilities of 230.3 as `AccountsPayableAndAccruedLiabilitiesCurrent`, and its current debt of 60.0 counts again.
- **Open layouts.** Two of the eight layouts of that section occur: H2O America in `Assets`, and Blue Dolphin Energy in `TotalCosts`. The cost lines of Blue
  Dolphin are 0.4% more than its `TotalCosts`.
- **Known limit: hidden overlap.** 78 of 161 10-Ks keep a line that does not lie below `Assets` in its statement role, and 40 of 87 one for `Liabilities`. An
  overlap without an excess stays there. National Fuel Gas has its `SellingGeneralAdmin` of 75.1 only in a note, and the cost lines of its statement can hold
  the same amount.
- **Health plan.** The rule leaves out no line in the 10 10-Ks. No one measured its 10-Qs or its older 10-Ks, so its groups wait too.
- **Lines below each other in the calculation tree.** A script searched the tree of US GAAP at all levels for two lines of one group, one below the other:
  - **Taxes and administrative expense.** The tree places the elements of `TaxesOtherThanIncome` below those of `SellingGeneralAdmin`. 34 10-Ks count both: 28 of oil and gas
    companies and 6 of utilities. No linkbase of these filings places one below the other. In 32, the statement role places both below the
    total of costs or the operating income. The other two are Occidental, without a `TotalCosts`, and National Fuel Gas.
  - **Cost of sales and depreciation.** Only Blue Dolphin Energy counts both lines of such a pair.
  - **Every other pair of cost lines.** No 10-K counts both lines. Wisconsin Public Service reports `FuelCosts` of 217.3 next to a cost of sales of 609.3, but it gets no fuel value.
  - **Assets, liabilities, and cash flows.** No 10-K counts both lines of a pair. In a note, Talos Energy places 4.6 million USD of equity investments below its capital
    expenditures of 481.9. Its cash flow statement subtracts both side by side, so nothing counts twice.
- **Why not an alias list.** An alias list that reads only the same calculation gives `OperatingIncome` from `Revenue` less the costs in
  64 of 70 utilities, 48 of 55 oil and gas companies, and 8 of 9 health plans. The statement sum gives it in 67 of 73, 51 of 59, and 9 of
  10. These counts read the revenue of the script. With the revenue of the crate, the statement sum gives it in 71 of 74, 52 of 59, and 9 of 10. It also names more of the costs, as the table of shares shows.
- **Debt.** `Borrowings` is all debt, as for real estate. The two lines split it at `LiabilitiesCurrent`, so they always add up to
  it. These templates keep their current subtotals, and one line cannot stand in both. `Borrowings` itself has no row here.
- **Concepts without a row:** `ShortTermDebt` and `LongTermDebt`, and for `utility` and `oil_gas` also
  `PropertyPlantEquipment`. The sums hold their amounts. The concepts keep their values in silver and in the company file.
- **`CostOfSales` is not `CostOfRevenue`.** With `CostOfRevenue` as a shared line, 31 of 76 utilities have at most 25% of their costs
  without a name. With the sum, 41 have. With the filed sum of the fuel, 54 have.
- **Layout.** `operating-income-from-costs` replaces the items and other lines of `gross-profit`,
  `operating-income`, and `operating-expenses`, as rule 4 of "Layout of a Template" does for a bank.
  The shared line `SellingGeneralAdmin` stands below `TotalCosts`. `OperatingIncome` and the lines below it stay. Breakdowns of one template that share a parent join and give one
  other line, also if `statement::groups()` has no group for the parent. Rule 6 of that section does not hold here.
- **Rows that go.** The layout has no row for `CostOfRevenue`, `GrossProfit`, `OperatingExpenses`, and `ResearchDevelopment`.
  "Metrics of Each Template" of [`gold/DESIGN.md`](../gold/DESIGN.md) says which of them the company file holds.
- **The step is open.** A gain on a sale can stand between the costs and the operating income. For Duke Energy it is
  45 million USD, and for NextEra Energy 260.
- **Required concept:** `TotalCosts`, for each of the three templates. 76 of 80 utilities, 67 of 71 oil and gas
  companies, and 10 of 10 health plans have it.

The median other share, before and after the lines of the template:

| Template | 10-Ks | `Assets` | `Liabilities` | `InvestingCashFlow` | `FinancingCashFlow` | `TotalCosts` |
| -------- | ----- | -------- | ------------- | ------------------- | ------------------- | ------------ |
| `utility` | 80 | 23%, then 9% | 35%, then 15% | 2%, then 2% | 5%, then 5% | 3% after |
| `oil_gas` | 71 | 53%, then 7% | 57%, then 11% | 3%, then 1% | 17%, then 17% | 30% after |
| `health_plan` | 10 | 40%, then 22% | 66%, then 24% | 11%, then 11% | 10%, then 10% | 3% after |

- **What a median includes.** Each one is the median of the absolute shares, after "Overlapping lines". For `Assets` and `Liabilities`, the rule changes one median: that of the
  `Liabilities` of utilities is 14% without it. A filing without the total does not count. So `Liabilities` has 76
  utilities, `InvestingCashFlow` 67 oil and gas companies, `FinancingCashFlow` 70, and `TotalCosts` 76, 67, and 10 companies. If a filing reports no `Liabilities`, the total
  is `LiabilitiesAndStockholdersEquity` less the equity.

- **Target.** The four totals meet the target of 25% in each template. `TotalCosts` is no total of the target. For oil and gas it
  stays at 30%, because 26 companies tag their production cost with an element for rent ("Lines of the Oil and Gas Company").
- **Small sample.** With 10 health plans, one filing can move the median by several points.
- **Dividends without a value.** 12 10-Ks report dividends, but the crate gives no `DividendsPaid`. In 7 of them, such as American Electric Power with 2,008 million USD, a
  dividend to noncontrolling interests blocks the value. [STA-1238](https://linear.app/state-machine/issue/STA-1238), accessed 2027-01-02, covers this gap. It also covers the other 5, whose
  cause is open: PPL, PG&E, Berkshire Hathaway Energy, Gulfport, and Matador. So the financing shares are slightly too high. None of the three templates has the line
  `NoncontrollingDistributions`, so no element counts in two of their lines.
- **Negative other line.** For `Assets`, `Liabilities`, and `TotalCosts`, it is below −0.5% of the total in two 10-Ks. One is `TotalCosts` of SM Energy, at −7.2%. A derivative gain
  of 178 million USD lowers its total costs, and no line names it. The other is `Liabilities` of HighPeak Energy, at −3.7%.
- **One role counts.** 31 of the 161 10-Ks have more than one role that has an element with a value below `Assets`. Ovintiv and IDACORP give their costs under two
  elements in two roles. The statement role holds one of them, so `TotalCosts` is 7,777 million USD for Ovintiv and 1,454.2 for IDACORP.
- **Known limit: no property.** American Electric Power and Otter Tail report property, but their linkbase does not place the
  listed elements below `Assets`. They get no `TotalProperty`.

The first of STA-1131, STA-1132, and STA-1133 to merge adds these unit tests of the shared rules on the PR lane. They need only the shared concepts and the
fixed list. Each filing is a 10-K, and the amounts
are in million USD:

| Filing | Expected result |
| ------ | --------------- |
| OGE Energy, fiscal 2025 (0001193125-26-055414), only a cost of sales | No `TotalCosts`. `CostOfSales` is 1,259.9 |
| ONE Gas, fiscal 2020 (0001587732-21-000030), purchased gas beside the total | No `TotalCosts`, not 689.3 |
| Eversource, fiscal 2025 (0001628280-26-008461), a note that subtracts depreciation of 2,404.5 from the operating income | `TotalCosts` of 10,558.7 stays, because the role of the sum does not place this element there |
| Calpine, fiscal 2016 (0000916457-17-000007), an impairment of 13.0 beside the total | `TotalCosts` of 6,045.0 stays |
| Mastech Digital, fiscal 2025 (0001193125-26-112845), an administrative expense of 53.1 that holds an element of the sum | `TotalCosts` of 191.4 stays |
| Oklahoma Gas and Electric, fiscal 2016 (0000074145-17-000002), a cost of electricity of 880.1 beside the total, outside the list | `TotalCosts` of 870.2 stays, a known limit |
| Federal Realty, fiscal 2025 (0000034903-26-000017), a real estate company with an impairment of 7.4 beside the total of 833.6 | `ImpairmentExpense` of 7.4 keeps its value |
| Made-up linkbase: the calculation adds an element of the fixed list to the operating income | `TotalCosts` stays |
| ONE Gas, fiscal 2025 (0001587732-26-000009), two elements that add up | `TotalCosts` of 1,970.0 |
| Duke Energy, fiscal 2025 (0001326160-26-000014), no sum below `Liabilities` | The second root gives `Borrowings` of 89,836: `CurrentBorrowings` of 9,728 and `NoncurrentBorrowings` of 80,108 |
| Ovintiv, fiscal 2025 (0001193125-26-064309), costs under two elements in two roles | `TotalCosts` of 7,777, and no role counts twice |

The counts read the latest 10-K of each company in the Notes data sets of November 2025 to October 2026. The rules
of "Planned Template Rules" select the companies. The shares read values without dimensions. A script outside the repository measured
all values of this section and the next three. For each concept that the crate has, it uses the values of a local run of the transform on these 161 10-Ks. The
script computes the new concepts, so the build can differ by some points. On 14 concepts of the balance sheet and the costs, the lists of the script alone agree with the crate in
1,158 of 1,181 values.

#### Lines of the Utility

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 10. Not built.
> STA-1131 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built. It adds `FuelAndPurchasedPower` only together with the
> fuel rule ("Filed sum of the fuel"). Without the rule, 7 utilities get a value that is too low.

The template has the shared lines above and these:

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `FuelAndPurchasedPower` | Fuel, purchased power and gas | `utility-costs` | +1 | flow | The filed sum below, then the statement sum: `UtilitiesOperatingExpenseFuelUsed`, `FuelCosts`, `UtilitiesOperatingExpensePurchasedPower`, `UtilitiesOperatingExpensePurchasedPowerUnderLongTermContracts`, `UtilitiesOperatingExpenseGasAndPetroleumPurchased`, `CostOfPurchasedWater` |
| `OperationsAndMaintenance` | Operations and maintenance | `utility-costs` | +1 | flow | Statement sum: `UtilitiesOperatingExpenseMaintenanceAndOperations`, `UtilitiesOperatingExpenseMaintenanceOperationsAndOtherCostsAndExpenses`, `UtilitiesOperatingExpenseOperations`, `UtilitiesOperatingExpenseMaintenance`, `UtilitiesOperatingExpenseOther`, `CostMaintenance`, `OtherCostAndExpenseOperating` |
| `RegulatoryAssetsCurrent` | Regulatory assets, current | `utility-current-assets` | +1 | balance | `RegulatoryAssetsCurrent` |
| `RegulatoryAssetsNoncurrent` | Regulatory assets, noncurrent | `utility-noncurrent-assets` | +1 | balance | `RegulatoryAssetsNoncurrent` |
| `RegulatoryLiabilitiesCurrent` | Regulatory liabilities, current | `utility-current-liabilities` | +1 | balance | `RegulatoryLiabilityCurrent` |
| `RegulatoryLiabilitiesNoncurrent` | Regulatory liabilities, noncurrent | `utility-noncurrent-liabilities` | +1 | balance | `RegulatoryLiabilityNoncurrent` |

The groups of the utility template. All are open:

| Group | Kind | Parent | Start |
| ----- | ---- | ------ | ----- |
| `utility-costs` | breakdown | `TotalCosts` | |
| `utility-current-assets` | breakdown | `CurrentAssets` | |
| `utility-noncurrent-assets` | breakdown | `NonCurrentAssets` | |
| `utility-current-liabilities` | breakdown | `CurrentLiabilities` | |
| `utility-noncurrent-liabilities` | breakdown | `NonCurrentLiabilities` | |

- **Required concept:** `TotalCosts`.
- **Known limit.** NextEra Energy has no `DepreciationExpense`. It files 6,580 million USD under an element of its own, so 34% of its
  costs have no name.
- **`OtherCostAndExpenseOperating`** is the operations and maintenance cost for most utilities that use it, such as Sempra, WEC Energy, and
  Alliant Energy. Their own labels say so. Without it, the median share of the costs without a name is 4% in place of 3%. For
  Pinnacle West, the element holds only a small other cost.
- **Fuel.** 45 of 80 utilities have a value: 42 from the filed sum below, and 3 from the standard elements. Duke Energy has none, because it
  files its fuel only by member. The amount stays in the other line.
- **Known limit.** `UtilitiesOperatingExpenseTaxes` does not name its taxes, so it can hold income taxes.
- **Known limit.** Some utilities tag their energy cost as a cost of sales, such as Pinnacle West and NiSource. It stands in
  `CostOfSales`, not in `FuelAndPurchasedPower`.
- **Not in the set.** Pension liabilities and decommissioning funds are not needed for the target.

**Filed sum of the fuel.** `us-gaap/filed-sum/fuel-and-purchased-power@1`, with the confidence `Computed`, adds the fuel lines that the
calculation linkbase subtracts from revenue. It also counts elements of the filer. The owner approved it for this one line, for all
utilities. It allows no other line, no other template, and no entry for one company.

**Runs for every filing, shown for a utility.** The agent of STA-1121 chose this, because resolution does not depend on the template. In the latest 10-Ks, 3 of the 71 oil and gas
companies and 30 of 5,347 companies outside the three templates also get a value, such as Delta Air Lines. Silver stores it. The check `utility-fuel` runs only for a utility. Only the template
`utility` has the line, so gold must write it and `fuel_share` only for a utility. No other template can add the line without a new approval. Today gold writes each
concept with a value. [STA-957](https://linear.app/state-machine/issue/STA-957), accessed 2027-01-02, builds the rule that leaves out the lines of other templates ("Lines of a template" in
[`gold/DESIGN.md`](../gold/DESIGN.md)). So STA-1131 can add the concept and its rule only after STA-957 is built.

**The rule is interim.** [STA-1231](https://linear.app/state-machine/issue/STA-1231) (accessed 2027-01-02) looks for a proper replacement that does not read words of
names. The rule ID makes the values easy to find and to replace. ADR 0151, Amendment 10, holds the options, the tests, and what can replace the rule.

1. **Role.** Take the role with the most valued elements below the root. Try the roots in this order, and stop at the
   first role with at least four such elements: `OperatingIncomeLoss`, the two pretax incomes, `ProfitLoss`, `NetIncomeLoss`, `CostsAndExpenses`, `OperatingExpenses`, and
   `UtilitiesOperatingExpense`. If no role has four, take the one with the most. If two roles have the
   same number, take the first role URI in alphabetical order.
2. **Lines.** Read only the elements with a value without dimensions that are a cost in the calculation. Below an income root, the
   calculation subtracts them from revenue, so the product of the weights on the way is negative. Below one of the three cost roots,
   the calculation adds them to the costs, so the product is positive.
3. **Words.** Sort the name of each line with the table below. Never read a label.
4. **Parts.** If a counted or unclear line has a part with a word of another cost, the line gives way to its parts. Then leave out each
   line below another line that is counted or unclear.
5. **Proof.** Each sum with a value, from each line to the root, must add up within the rounding. In the 42 10-Ks with a value, each sum is exact.
6. **Value.** If each line is counted and proven, add the lines. If one is unclear or not proven, or if none is left, this rule gives no value.

The words, in lower case. The name ends before `excluding`, `exclusiveof`, `otherthan`, `netof`, `before`, `nonfuel`, or `non-fuel`:

| Result | The name has |
| ------ | ------------ |
| Counted | `fuel`, but not inside `refuel` |
| Counted | `purchas` and one of `power`, `gas`, `energy`, `electric`, `water`, `steam`, `petroleum`, `oil` |
| Counted | `cost`, one of `sold`, `sales`, `resale`, and one of `gas`, `water`, `steam`, `petroleum`, `oil` |
| Unclear | A counted name with a word of another cost |
| Unclear | `cost` or `expense`, and one of the eight energy words, with no word of another cost and no stop word |
| Ignored | Every other name |

- **Words of another cost:** `maint`, `deprec`, `amortiz`, `tax`, `impair`, `operationand`, `operationsand`, `andoperation`, `administ`, `wage`,
  `payroll`, `labor`, `interest`, `construct`, `retire`, `dispos`, `royalt`, `gather`, `explor`, `marktomarket`, `gainloss`, `lossgain`,
  `unrealized`, `derivativ`, `hedg`.
- **Stop words:** `revenue`, `efficien`, `conserv`, `program`, `acquisition`, `merger`, `plant`, `nuclear`, `utilit`.
- **Inside another word:** `gas` does not count in `gasoline`, and `oil` does not count in `oily`.
- **The cost of electricity sold is unclear**, because it holds the plant costs of a generator.

How the value meets the other values:

- **Same value as the standard elements.** The statement sum stays, and its rule becomes
  `us-gaap/confirmed-statement-sum/fuel-and-purchased-power@1`. This holds for 23 utilities.
- **Another value.** The filed sum replaces it. This holds for 7 utilities. Ameren goes from 348 to 2,654 million USD, and PPL from 855 to 2,747.
- **No value of this rule.** The standard elements give the value. This holds for Old Dominion and H2O America, which have an unclear line, and for
  CMS Energy, where the sum does not add up.
- **No double count.** An element in this line counts in no other line of `TotalCosts`. The rule gives a value in 298 10-Ks and 146
  10-Qs of the test. Only in four of them does a fuel line lie below the cost of sales or the operations line. These are the 10-Ks of Tucson Electric for
  fiscal 2018 to 2021. Test 3 of "Overlapping lines" leaves out the fuel there.
- **Fourth quarter.** The year and the nine months must both be confirmed, or both of one kind. A filed sum is confirmed. If one period has
  a filed sum and the other an unconfirmed statement sum, the fourth quarter stays empty. A confirmed and an unconfirmed statement sum are of
  one kind, so they fit. 38 of 41 utilities get a value of the rule in the 10-K and in each 10-Q.
- **Across filings.** A confirmed value wins over an unconfirmed one, unless a newer value is higher ("Filed sum" of the capital expenditures).
- **What the line holds.** Its description says that it includes delivery or transmission if the filer reports one line. NorthWestern
  Energy and Eversource do.

Known limits:

- ADR 0151, Amendment 10, "Limits", holds the cases of single filers and the effect of a new name, a removed element, and a missing calculation.
- The Notes reader keeps only some groups of `cal.tsv`. A group counts for the filed sum also if its only root is `CostsAndExpenses`,
  `OperatingExpenses`, or `UtilitiesOperatingExpense`. STA-1131 makes the reader keep these groups. Two values of the test need such a root: 557.2 million USD
  for MDU Resources for fiscal 2021, and 3,769.6 for Entergy for fiscal 2023. Each of the 42 values above comes
  from the root `OperatingIncomeLoss`, whose group the reader keeps.

STA-1131 adds these unit tests on the PR lane. Each filing is a 10-K, and the amounts are in million USD. The values come with the concept and its fuel rule,
after STA-957 is built. The parts on page rows and other lines come with the groups, after STA-1234 is built. This holds for Tucson Electric for fiscal 2020, ONE Gas, and Gas Natural:

| Filing or case | Expected result |
| -------------- | --------------- |
| NextEra Energy, fiscal 2025 (0000753308-26-000015), one own element | 4,944 |
| Xcel Energy, fiscal 2025 (0000072903-26-000009), two own elements | 3,961 + 1,041 = 5,002 |
| Ameren, fiscal 2025 (0001002910-26-000009), a standard and an own element | 2,654, not 348 |
| Tucson Electric, fiscal 2025 (0000100122-26-000006), a parent and its parts | 515.8, and no part counts twice |
| Tucson Electric, fiscal 2020 (0000100122-21-000005), fuel inside the cost of sales | 449.6, and test 3 of "Overlapping lines" gives it no row. `CostOfSales` of 515.0 stays |
| Entergy, fiscal 2023 (0000065984-24-000012), a role with the root `CostsAndExpenses` | 3,769.6 |
| Genie Energy, fiscal 2017 (0001213900-18-003067), a line of revenue with `purchased` | No value |
| Calpine, fiscal 2016 (0000916457-17-000007), a mark-to-market line | Unclear, no value |
| Ormat, fiscal 2016 (0001437749-17-003516), cost of electricity sold | Unclear, no value |
| Delta Air Lines, fiscal 2025 (0000027904-26-000013), no utility | 9,819 in silver. A second test, in `gold`, shows that a company file without the template `utility` has no `FuelAndPurchasedPower` |
| ONE Gas, fiscal 2020 (0001587732-21-000030), no `TotalCosts` | `FuelAndPurchasedPower` of 537.4 keeps its value and its row. In the other line of `OperatingIncome`, the layout term `TotalCosts` has the cost lines of `total-costs` and `utility-costs` as its children. For example, the line is 0 here: 1,530.268 less the costs of 431.115, 194.881, 63.311, and 537.445 is the operating income of 303.516 |
| Gas Natural, fiscal 2016 (0001144204-17-014878), purchased gas of 45.8 beside the total | 45.8, and it counts in no line of `TotalCosts` |
| Montauk, fiscal 2021 (0001193125-22-077310), royalties in one line with fuel | Unclear, no value |
| Depreciation "excluding nuclear fuel" | Ignored |
| A refueling outage | Ignored |
| A sum that does not add up | No value from this rule, and the standard elements decide |
| A filing with only revenue | No value |
| A name with `purchas` and `gasoline`, and one with `purchas` and `oily` | Ignored |
| The rule and the standard elements give the same value | The value stays, with the kind `confirmed-statement-sum` |
| A year with a filed sum, and nine months with an unconfirmed statement sum | No fourth quarter |
| A year with a confirmed statement sum, and nine months with an unconfirmed one | The fourth quarter is the difference |

An end-to-end test runs the rule over a fixed set of 10-Ks: the latest 10-K of each of the 80 utilities. A committed file lists each
known name with its result. The test fails if a name is not in the file, or if its result differs. It cannot find a name that only a later
filing has, so that limit of the rule stays.

| Identity or check | Relation | Holds in |
| ----------------- | -------- | -------- |
| `Revenue` less `TotalCosts` and `OperatingIncome` | equal, open step | 71 of 74 10-Ks |
| `utility-fuel`: `FuelAndPurchasedPower` and `TotalCosts` | `AtMost` | 45 of 45 |
| `utility-operations`: `OperationsAndMaintenance` and `TotalCosts` | `AtMost` | 62 of 62 |

The three exceptions of the step are Duke Energy, NextEra Energy, and IDACORP. The two `AtMost` rows become a `TemplateCheck`.

The members in million USD, for the 10-K of 2025. A dash means no value:

| Filing | `Revenue` | Fuel | Operations | Other taxes | `DepreciationExpense` | `TotalCosts` | `OperatingIncome` |
| ------ | --------- | ---- | ---------- | ----------- | --------------------- | ------------ | ----------------- |
| Duke Energy | 32,237 | – | 6,698 | 1,597 | 6,324 | 23,656 | 8,626 |
| NextEra Energy | 27,412 | 4,944 | 5,399 | 2,469 | – | 19,392 | 8,280 |
| Xcel Energy | 14,669 | 5,002 | 2,732 | 686 | 2,953 | 12,086 | 2,583 |
| Entergy | 12,947 | 3,600 | 3,055 | 819 | 2,078 | 9,744 | 3,202 |
| Portland General Electric | 3,576 | 1,411 | 450 | 190 | 578 | 3,021 | 555 |

| Filing | `Assets` | `TotalProperty` | Regulatory assets, current and noncurrent | Regulatory liabilities, current and noncurrent | `CurrentBorrowings` | `NoncurrentBorrowings` |
| ------ | -------- | --------------- | ----------------------------------------- | ---------------------------------------------- | ------------------- | ---------------------- |
| Duke Energy | 195,736 | 129,959 | 1,934 and 14,379 | 1,271 and 15,682 | 9,728 | 80,108 |
| NextEra Energy | 212,721 | 156,197 | 433 and 5,639 | 356 and 11,474 | 6,063 | 89,556 |
| Xcel Energy | 81,371 | 65,639 | 529 and 2,998 | 714 and 6,277 | 1,550 | 31,832 |
| Entergy | 71,891 | 53,336 | – and 5,006 | – and 3,912 | 3,033 | 27,902 |
| Portland General Electric | 13,230 | 10,993 | 168 and 619 | 73 and 1,490 | 0 | 4,662 |

#### Lines of the Oil and Gas Company

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 10. Not built.
> STA-1132 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built.

The template has the shared lines above and these:

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `ProductionCosts` | Production costs | `oil-gas-costs` | +1 | flow | Statement sum: `ResultsOfOperationsProductionOrLiftingCosts`, `ProductionCosts`, `DirectOperatingCosts` |
| `TransportationCosts` | Gathering and transportation | `oil-gas-costs` | +1 | flow | `ResultsOfOperationsTransportationCosts`, as a statement sum of one element |
| `ExplorationExpense` | Exploration expense | `oil-gas-costs` | +1 | flow | Statement sum: `ExplorationExpense`, `ExplorationAbandonmentAndImpairmentExpense`, `ExplorationCosts`, `ResultsOfOperationsExplorationExpense`, `ResultsOfOperationsDryHoleCosts` |
| `ImpairmentExpense` | Impairment | `oil-gas-costs`, shared | +1 | flow | As for real estate |
| `PropertySaleProceeds` | Proceeds from sales of property | `oil-gas-investing-cash-flow` | +1 | flow | Statement sum with the root `NetCashProvidedByUsedInInvestingActivities`: `ProceedsFromSaleOfProductiveAssets`, `ProceedsFromSaleOfPropertyPlantAndEquipment`, `ProceedsFromSaleOfOilAndGasPropertyAndEquipment` |

The groups of the oil and gas template. All are open:

| Group | Kind | Parent | Start |
| ----- | ---- | ------ | ----- |
| `oil-gas-costs` | breakdown | `TotalCosts` | |
| `oil-gas-investing-cash-flow` | breakdown | `InvestingCashFlow` | |

- **Required concept:** `TotalCosts`.
- **`TotalProperty` holds the oil and gas property.** Permian Resources reports it next to 57 million USD of other property, and the sum adds
  both. Devon reports it inside its property of 25,419, so the sum takes only the total.
- **`PropertySaleProceeds` is a statement sum**, because its elements are parts of each other. 38 of 71 companies have a value. The part rule
  gives 39: it adds Barnwell Industries, which has 2.7 million USD outside its linkbase. For Comstock Resources, it takes 432.4, and
  the cash flow statement has 428.9.
- **Transportation costs** do not change the median other share. They carry the story of the template.
- **Known limit.** 27 of 71 companies, such as EOG and Diamondback, use `OperatingLeaseExpense` in their costs. It is a
  standard element for the rent of a lessee. 26 of the 27 label it as a cost of production, such as "Lease and Well". Ring Energy labels it as
  rent. `ProductionCosts` does not read it, because it gives a standard element another meaning. With it, the costs without a name fall
  from 30% to 15%, and 40 of 67 companies in place of 24 are at most at 25%.
  The amount stays in the other line.
- **Known limit.** Gathering and processing has no standard element of its own. Filers use extension elements or a cost of
  sales.
- **Known limit.** Devon tags its total costs with an extension element and reports no operating income. It has no
  `TotalCosts`, so its cost lines have rows, but no parent value. The other lines of the costs, the operating income, and the pretax income are `null` on the
  page. The first two have no parent value, and the start of the third, `OperatingIncome`, has no value.
- **Known limit.** Derivative gains can stand in revenue, in costs, or below operating income. No line names them.

| Identity or check | Relation | Holds in |
| ----------------- | -------- | -------- |
| `Revenue` less `TotalCosts` and `OperatingIncome` | equal, open step | 52 of 59 10-Ks, with Sable Offshore and its revenue of zero |
| `oil-gas-depletion`: `DepreciationExpense` and `TotalCosts` | `AtMost` | 65 of 65 |
| `oil-gas-production`: `ProductionCosts` and `TotalCosts` | `AtMost` | 12 of 12 |

The seven exceptions of the step are Chord Energy, VAALCO Energy, PEDEVCO, Barnwell Industries, BKV, Reserve Petroleum, and HighPeak
Energy. The two `AtMost` rows become a `TemplateCheck`.

STA-1132 adds these tests of "Overlapping lines", in million USD:

| Filing | Expected result |
| ------ | --------------- |
| Range Resources, 0001193125-26-067292 | Without an operating income, `InterestExpense` of 104.9 has no row in `pretax-income`, because `TotalCosts` of 2,283.8 holds it |
| Coterra Energy, 0000858470-26-000073 | `OperatingLeaseLiabilitiesCurrent` of 68.0 has no row |
| Blue Dolphin Energy, 0001437749-26-010712 | `DepreciationExpense` of 2.9 stays, although 2.6 of it lie inside `CostOfSales` |

The members in million USD, for the 10-K of 2025. A dash means no value:

| Filing | `Revenue` | Production | Transport | Other taxes | `DepreciationExpense` | Impairment | Administrative | `TotalCosts` | `OperatingIncome` |
| ------ | --------- | ---------- | --------- | ----------- | --------------------- | ---------- | -------------- | ------------ | ----------------- |
| Devon Energy | 17,188 | 3,567 | – | – | 3,595 | 254 | 492 | – | – |
| EOG Resources | 22,632 | – | – | – | 4,461 | 843 | 820 | 16,247 | 6,385 |
| Diamondback Energy | 15,026 | – | – | 851 | 5,038 | 3,652 | 288 | 13,760 | 1,266 |
| Coterra Energy | 7,645 | 1,023 | 1,089 | 366 | 2,370 | – | 323 | 5,198 | 2,452 |

| Filing | `Assets` | `TotalProperty` | `CurrentBorrowings` | `NoncurrentBorrowings` | `AssetRetirementObligations` |
| ------ | -------- | --------------- | ------------------- | ---------------------- | ---------------------------- |
| Devon Energy | 31,599 | 25,419 | 998 | 7,391 | 863 |
| EOG Resources | 51,799 | 42,341 | 27 | 7,909 | 1,521 |
| Diamondback Energy | 71,059 | 68,621 | 763 | 13,726 | 511 |
| Permian Resources | 17,912 | 16,306 | – | 3,546 | 167 |

#### Lines of the Health Plan

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md), Amendment 10. Not built.
> STA-1133 builds the concepts only after STA-957 is built, and adds the groups only after STA-1234 is built.

The template has the shared lines above, except `AssetRetirementObligations` and `TotalProperty`, and these:

| Concept | Statement line | Group | Weight | Type | Alias list and parts |
| ------- | -------------- | ----- | ------ | ---- | -------------------- |
| `MedicalCosts` | Medical costs | `health-plan-costs` | +1 | flow | `PolicyholderBenefitsAndClaimsIncurredNet`, as a statement sum of one element |
| `CombinedReceivables` | Receivables | `health-plan-current-assets` | +1 | balance | Statement sum with the root `Assets`: `ReceivablesNetCurrent`, `AccountsAndOtherReceivablesNetCurrent`, only if the filing reports no `AccountsReceivableNetCurrent` |
| `LongTermInvestments` | Long-term investments | `health-plan-noncurrent-assets` | +1 | balance | Statement sum with the root `Assets`: `LongTermInvestments`, `DebtSecuritiesNoncurrent`, `AvailableForSaleSecuritiesDebtSecuritiesNoncurrent`, `HeldToMaturitySecuritiesNoncurrent`, `EquitySecuritiesFVNINoncurrent`, `MarketableSecuritiesNoncurrent`, `OtherLongTermInvestments` |
| `UnpaidClaims` | Medical claims payable | `health-plan-current-liabilities`, shared | +1 | balance | As for the insurer |

The groups of the health plan template. All are open:

| Group | Kind | Parent | Start |
| ----- | ---- | ------ | ----- |
| `health-plan-revenue` | breakdown | `Revenue` | |
| `health-plan-costs` | breakdown | `TotalCosts` | |
| `health-plan-current-assets` | breakdown | `CurrentAssets` | |
| `health-plan-noncurrent-assets` | breakdown | `NonCurrentAssets` | |
| `health-plan-current-liabilities` | breakdown | `CurrentLiabilities` | |

- **Shared with the insurer.** `PremiumsEarned`, `NetInvestmentIncome`, `CustomerRevenue`, and `LeaseIncome` are shared lines of a group of
  the health plan, `health-plan-revenue`, with their weights and aliases. `UnpaidClaims` is one too. A health plan pays its claims
  within a year, so the line stands in current liabilities here.
- **Required concept:** `TotalCosts`.
- **Two balances are statement sums.** Cigna reports receivables of 28,768 million USD on its balance sheet, and 239 under the other element
  in a note. Elevance Health splits its long-term investments into 1,121 and 10,839. An alias list or the part rule
  gives a wrong value or none for one of the two.
- **`MedicalCosts` is not `PolicyholderBenefitsAndClaims`.** The second alias of that concept is a value of a note. As a shared line, it
  repeats the cost of sales of Molina, and the lines are then 84% more than its total costs.
- **Known limit.** Molina tags its medical costs as `CostOfGoodsAndServicesSold`. They stand in "Cost of sales".
- **Known limit.** Centene reports no `PremiumsEarnedNet`. Its `CustomerRevenue` of 174,581 million USD holds the premiums.
- **Known limit.** UnitedHealth tags its investment income as `InvestmentIncomeInterestAndDividend`, which is no alias of
  `NetInvestmentIncome`. The 3,920 million USD stand in "Other revenue".
- **Known limit.** Premium taxes have only extension elements, as for Centene and Molina. They stay in the other line.

| Identity or check | Relation | Holds in |
| ----------------- | -------- | -------- |
| `Revenue` less `TotalCosts` and `OperatingIncome` | equal, open step | 9 of 10 10-Ks |
| `health-plan-medical-costs`: `MedicalCosts` and `TotalCosts` | `AtMost` | 7 of 7 |
| `health-plan-claims-payable`: `UnpaidClaims` and `CurrentLiabilities` | `AtMost` | 8 of 8 |

Elevance Health is the exception of the step. Its total of costs includes the interest and leads to the pretax income of 6,710. The
7,199 million USD of `OperatingIncomeLoss` are not on its income statement. The two `AtMost` rows become a `TemplateCheck`.

STA-1133 adds these unit tests on the PR lane. Each filing is the 10-K of fiscal 2025, and the amounts are in million USD:

| Filing | Expected result |
| ------ | --------------- |
| UnitedHealth, 0000731766-26-000062 | `MedicalCosts` of 313,995, and `UnpaidClaims` of 39,337 in current liabilities |
| Cigna, 0001739940-26-000006, receivables on the balance sheet and in a note | `CombinedReceivables` of 28,768, not 239 |
| Elevance Health, 0001156039-26-000013, two long-term investments | `LongTermInvestments` of 1,121 + 10,839 = 11,960 |
| Molina, 0001179929-26-000005, medical costs under a cost of sales | No `MedicalCosts`. `CostOfSales` is 39,488 |

The members in million USD, for the 10-K of 2025. A dash means no value:

| Filing | `Revenue` | `PremiumsEarned` | `MedicalCosts` | `CostOfSales` | Administrative | `TotalCosts` | `OperatingIncome` |
| ------ | --------- | ---------------- | -------------- | --------------------- | -------------- | ------------ | ----------------- |
| UnitedHealth | 447,567 | 352,229 | 313,995 | 50,655 | 59,592 | 428,603 | 18,964 |
| Elevance Health | 199,125 | 164,639 | 148,223 | 21,178 | 20,984 | 192,415 | 7,199 |
| Cigna | 274,900 | 40,261 | 34,349 | 214,991 | 14,617 | 265,700 | 9,200 |
| Humana | 129,664 | 122,825 | 110,812 | – | 15,450 | 126,960 | 2,704 |

| Filing | `Assets` | `LongTermInvestments` | `UnpaidClaims` | `CurrentPayablesAndAccruedLiabilities` | `CurrentBorrowings` | `NoncurrentBorrowings` |
| ------ | -------- | --------------------- | -------------- | -------------------------------------- | ------------------- | ---------------------- |
| UnitedHealth | 309,581 | 54,251 | 39,337 | 38,032 | 6,069 | 72,320 |
| Elevance Health | 121,494 | 11,960 | 17,084 | 7,322 | 1,249 | 30,797 |
| Cigna | 157,919 | 18,471 | – | – | 592 | 30,871 |
| Humana | 48,909 | 493 | 9,967 | 5,717 | 0 | 12,369 |

#### Layout of a Template

> **Status:** decided in [ADR 0151](../docs/adr/0151-statement-lines-per-template.md) and
> [ADR 0154](../docs/adr/0154-gold-publishes-the-lines-of-a-template.md). `statement_layout` in
> `core/statement/layout.rs` holds the join. The negative other check does not read it yet.

`statement_layout(kind, template)` returns the rows of one statement in their order. A `LayoutRow`
holds a concept or an other line, its depth, and its weight. An other line holds its parent and its
terms: the members that it subtracts from the parent. A term holds the children that stand for it if
it has no value. The start of a step is a term too, but it has no children: if a start has no value,
the other line has none either. `Term::is_start` marks it.

The layout of a statement comes from the groups of its template. Seven rules join the groups of
`statement::groups()` and those of the template:

1. **One other line per parent.** If an open breakdown of a template shares its parent with a group of
   `statement::groups()`, the children of both groups join, and the parent gets one other line. Planned: two
   steps with the same parent and the same start join too, such as `operating-cash-flow` and `fund-operating-cash-flow`. The children of
   `statement::groups()` come first there. STA-1130 builds this join and its test.
2. **Order of a joined breakdown.** Cash comes first: `CashAndEquivalents`, then its children. The
   children of the template follow, in the order of the tables above. The children of
   `statement::groups()` follow in their own order. The other line comes last.
3. **Place of the parent.** The children of `NetInterestIncome` and `Revenue` stand above their
   parent. The children of every other breakdown stand below it. Both stand one level deeper than the
   parent.
4. **A template step replaces the steps it spans.** `bank-pretax-income` and `insurer-pretax-income`
   lead from `Revenue` to `PretaxIncome`. So the layout leaves out the subtotals `GrossProfit` and
   `OperatingIncome`, and the items of `gross-profit`, `operating-income`, `operating-expenses`, and
   `pretax-income`, and their other lines. The groups still check and derive, because no
   template removes a group.
5. **Closed groups.** `assets` and `liabilities` get an other line, because each group opens for a
   balance sheet without current subtotals ("Other" Lines). If all members have a value, the
   other line is 0, and a reader hides it. No other closed group gets an other line.
6. **No current subtotals for a bank or an insurer.** `CurrentAssets`, `NonCurrentAssets`,
   `CurrentLiabilities`, and `NonCurrentLiabilities` and their other lines get no row there. Their
   children take their place, one level below `Assets` or `Liabilities`, as rows and as terms of the
   other line. A value of a subtotal does not count, even if a period has one.
7. **Short-term investments of an insurer.** `ShortTermInvestments` is no row and no term, because
   `Investments` holds them. The negative other check leaves it out too. If an insurer reports no
   `Investments`, the other line holds the amount.

**Real estate, the broker-dealer, and the asset manager** follow these rules too, and their lists are planned:

- Rule 3 also covers `NetRevenue`: its children stand above it.
- Rule 4 covers `real-estate-net-income`, from `Revenue` to `NetIncome`, and `broker-pretax-income`, from
  `NetRevenue` to `PretaxIncome`. The layout of real estate also leaves out `PretaxIncome`, and that of a
  broker-dealer leaves out `Revenue`, `CostOfRevenue`, `GrossProfit`, and `OperatingIncome`. Rule 4 also covers
  `asset-manager-operating-income`, from `Revenue` to `OperatingIncome`.
- Rule 6 covers the three templates.
- A shared line is a row of the group that shares it, and has no second row.

**The lender, the finance company, and the investment fund** follow these rules too, and their lists are planned:

- Rule 3: a child of `NetInterestIncome` stands above its parent. So do those of `NetInvestmentIncome` for a fund.
- Rule 4 covers `lender-pretax-income`, `finance-pretax-income`, and `fund-net-income`. The layouts of a lender and of a fund also leave out
  `Revenue`, because their steps start below it.
- Rule 6 covers the three templates.

**The utility, oil and gas, and health plan templates** follow rules 1 to 5, and their lists are planned. Rule 4 covers
`operating-income-from-costs`, from `Revenue` to `OperatingIncome`. So `GrossProfit` and the items of `gross-profit`,
`operating-income`, and `operating-expenses` leave the layout, and `OperatingIncome` and `PretaxIncome` stay. Rule 6 does not
cover them, because they keep their current subtotals. A shared line is a row of the group that shares it, and has no second row.

If a concept belongs only to a group of another template, no line shows it. For example,
an industrial company with `Deposits` has the amount in an other line.

The income statement of a bank:

```text
    Interest income
    Interest expense
  Net interest income
  Noninterest income
Revenue
  Provision for credit losses
  Noninterest expense
    Salaries and benefits
    Occupancy
    Other noninterest expense
Pretax income
  Income tax expense
  Other items after tax
Net income
  Attributable to the parent
  Attributable to noncontrolling interests
  Other comprehensive income
Comprehensive income
```

The income statement of an insurer:

```text
  Premiums earned
  Net investment income
  Other revenue
Revenue
  Benefits, losses, and expenses
    Benefits and claims
    Amortization of policy acquisition costs
    Interest credited to policyholders
    Other expenses
  Other income
Pretax income
  Income tax expense
  Other items after tax
Net income
  Attributable to the parent
  Attributable to noncontrolling interests
  Other comprehensive income
Comprehensive income
```

The planned income statement of a real estate company, down to the net income:

```text
  Rental revenue
  Other revenue
Revenue
  Property operating costs
  Depreciation and amortization
  General and administrative
  Impairment
  Interest expense
  Gains on sales of real estate
  Income of joint ventures
  Income tax expense
  Other items
Net income
```

The planned income statement of a broker-dealer, down to the pretax income:

```text
  Commissions
    Interest income
    Interest expense
  Net interest income
  Other revenue
Net revenue
  Compensation and benefits
  Brokerage, clearing, and exchange fees
  Communications and technology
  Occupancy
  Other items
Pretax income
```

The assets and liabilities of a bank:

```text
Assets
  Cash and equivalents
    Cash and due from banks
    Interest-bearing deposits in banks
    Other cash
  Interest-bearing deposits in banks
  Securities available for sale
  Securities held to maturity
  Loans, net of the allowance
  Short-term investments
  Accounts receivable
  Inventory
  Property, plant, and equipment
  Goodwill
  Intangible assets
  Operating lease assets
  Other assets
Liabilities
  Deposits
  Accounts payable
  Short-term debt
  Accrued liabilities
  Deferred revenue
  Operating lease liabilities, current
  Long-term debt
  Operating lease liabilities, noncurrent
  Deferred tax liabilities
  Other liabilities
```

A reader hides a row without a value, so most banks show no inventory.

A company with no template, and a template without lines of its own, has the layout of
`statement::groups()`.

**Lines of another template.** Every filing resolves every concept, so silver holds
`NetInterestIncome` for a commercial company too. There, it is interest outside operations. Gold
publishes a concept of a template only for a company of that template
([ADR 0154](../docs/adr/0154-gold-publishes-the-lines-of-a-template.md)).

The counts of this section come from the Notes data sets of February, March, and June 2026. The
industrial and real estate counts come from February 2026 only. They read the consolidated values of
the fiscal year. The template of each company comes from the gold release of 2026-12-23.

### The `TemplateRules` Trait

A plug-in that can tell the industry of a filing implements this trait next to `Taxonomy`. The rules
are data. `core` runs them.

```rust
/// The rules that assign an industry template to a filing.
pub trait TemplateRules: Taxonomy {
    /// The rules in the order in which they run. The first match wins.
    fn template_rules(&self) -> &[TemplateRule];
    /// The concept of total assets. Its value sets the balance sheet date and the currency.
    fn total_assets(&self) -> &ConceptName;
    /// The concepts that only a classified balance sheet reports.
    fn classified_concepts(&self) -> &[ConceptName];
}

pub struct TemplateRule {
    rule: RuleId,                     // "us-gaap/template/deposits@1"
    template: Template,
    any_of: Vec<TemplateCondition>,   // the rule matches if one condition holds
}

/// Holds if the test holds and the industry code of the filing is in `industry`, if set.
pub struct TemplateCondition {
    test: TemplateTest,
    industry: Option<IndustryCodes>,
}

pub enum TemplateTest {
    Always,
    Reported(ConceptName),
    Share { part: Measure, whole: ConceptName, min_percent: u16, max_percent: Option<u16> },
}

/// Ranges of codes of one scheme, such as `sic` 6200 to 6299 without 6221.
pub struct IndustryCodes {
    scheme: &'static str,
    ranges: &'static [RangeInclusive<u16>],
    except: &'static [u16],
}

/// A named amount. The first sum that gives a value wins.
pub struct Measure {
    name: &'static str,               // "PolicyLiabilities"
    sums: Vec<Sum>,
}

/// Gives a value if each required concept has a value, and at least one concept of the sum has one.
pub struct Sum {
    required: Vec<ConceptName>,
    optional: Vec<Vec<ConceptName>>,  // each inner list adds its first concept with a value
}
```

- `TemplateRules` is a subtrait of `Taxonomy`. A template carries the release of its plug-in, and
  the registry routes by the families of the plug-in. So rules without a taxonomy have no release
  and no facts to read. `Taxonomy` does not change (`AGENTS.md`, "Open-Closed Principle").
- `Registry::with_template_rules` attaches the rules to the plug-in that is the same object, as
  `with_share_class_axes` does. `Registry::template_rules` returns the rules of the plug-in that
  resolves a family, or `None`.
- `core::template::assign_template(copies, filing, registry) -> Option<TemplateAssignment>` runs the
  rules on one filing. Its input `copies` is that of `resolve_aliases`, after
  `core/dedup/more-precise@1`. If several plug-ins have rules, the one that resolves the
  total assets of the filing runs. If two do, the first in the order of the registry runs.
- A `TemplateAssignment` holds the filing, the entity, the dimensions, the template, `classified`,
  the rule, the release, the reason, and the inputs.
- Three tests of each plug-in check its rules. The last rule has a condition with the test
  `Always` and no industry codes. No two rules share a `RuleId`. Each concept is an element of the
  release or a removed element.

### Template Rules of `us_gaap`

`UsGaap` implements `TemplateRules` with seven rules. Each `RuleId` is `us-gaap/template/<name>@1`.

| Order | Name | Template | The rule matches if |
| ----- | ---- | -------- | ------------------- |
| 1 | `classified` | `industrial` | The filing reports `AssetsCurrent` |
| 2 | `deposits` | `bank` | `Deposits` is 25% to 100% of `Liabilities` |
| 3 | `policy-liabilities` | `insurer` | `PolicyLiabilities` is 25% to 120% of `Liabilities`, or `PremiumsEarnedNet` is at least 50% of `Revenues` |
| 4 | `broker-assets` | `broker_dealer` | `BrokerAssets` is at least 25% of `Assets`, and the SIC code is 6200 to 6299 but not 6221 |
| 5 | `real-estate` | `real_estate` | `RealEstate` is at least 40% of `Assets`. Or `RealEstateAndProperty` is at least 40% of `Assets`, and the SIC code is 6500 to 6599 or 6798 |
| 6 | `insurance-carrier` | `insurer` | The SIC code is 6300 to 6399 |
| 7 | `default` | `industrial` | Always |

- A bank that also sells insurance is a bank, so `deposits` runs before `policy-liabilities`.
- `insurance-carrier` catches a carrier whose policy liabilities lie below the limit or only in a
  segment, such as Berkshire Hathaway.
- The upper limits exclude a filer that uses the element for something else. For example, some
  commodity funds tag an asset as `Deposits`.

#### Planned Template Rules

> **Status:** decided in [ADR 0142](../docs/adr/0142-industry-template-per-filing.md), Amendments 4
> and 5. STA-1123 and STA-1124 build the rules, and STA-1129 builds `finance-assets` and `finance-industry`. Until then, the seven rules above decide.

18 rules replace the seven. The first match wins. Rules 4 to 6, 8, 9, and 18 stay as they are and keep
their IDs. `broker-assets` gets a second condition, so its ID is `us-gaap/template/broker-assets@2`.
Each new rule starts at `@1`.

| Order | Name | Template | The rule matches if |
| ----- | ---- | -------- | ------------------- |
| 1 | `regulated-utility` | `utility` | `RegulatoryBalances` is at least 2% of `Assets`, and the SIC code is 4900 to 4949 but not 4922. Or it is at least 10% of `Assets`, and the SIC code is 100 to 5999 but not 4922 |
| 2 | `oil-gas-property` | `oil_gas` | `OilGasProperty` is at least 40% of `Assets`. Or `OilGasAndOtherProperty` is at least 40% of `Assets`, and the SIC code is 1311 |
| 3 | `health-plan` | `health_plan` | The filing reports `AssetsCurrent`, and the SIC code is 6324 |
| 4 | `classified` | `industrial` | As above |
| 5 | `deposits` | `bank` | As above |
| 6 | `policy-liabilities` | `insurer` | As above |
| 7 | `broker-assets` | `broker_dealer` | As above. Or `PayablesToCustomers` is at least 10% of `Liabilities`, and the SIC code is 6200 to 6299 but not 6221 or 6282 |
| 8 | `real-estate` | `real_estate` | As above |
| 9 | `insurance-carrier` | `insurer` | As above |
| 10 | `finance-assets` | `finance_company` | The condition of `lender-assets` holds, the filing reports `Revenues`, and it has no net interest income |
| 11 | `lender-assets` | `lender` | `LoansAndDebtSecurities` is at least 40% of `Assets`, and the SIC code is 6100 to 6799 |
| 12 | `investment-fund` | `investment_fund` | `InvestmentOwnedAtFairValue` is at least 50% of `Assets`. Or `AssetsNet` is 50% to 101% of `Assets`. Or the filing reports `NetAssetValuePerShare`. Or the SIC code is 6221 |
| 13 | `bank-industry` | `bank` | The SIC code is 6000 to 6099 |
| 14 | `finance-industry` | `finance_company` | The condition of `lender-industry` holds, the filing reports `Revenues`, and it has no net interest income |
| 15 | `lender-industry` | `lender` | The SIC code is 6111, 6141, 6153, 6159, or 6162. Or the filing reports a `LenderSignal`, and the SIC code is 6199, 6500, or 6798 |
| 16 | `asset-manager` | `asset_manager` | The SIC code is 6211 or 6282 |
| 17 | `real-estate-industry` | `real_estate` | The SIC code is 6798 |
| 18 | `default` | `industrial` | Always |

- **Before `classified`.** Utilities, oil and gas companies, and health plans report current assets,
  so rules 1 to 3 run first.
- **SIC code 4922.** It names gas pipelines. Williams has regulatory balances of 3% of its assets, and
  its statements are those of a pipeline company. The range also leaves out waste companies, whose code is 4953.
- **10% without a utility code.** MDU Resources has the SIC code 1400 and 14%. Enbridge has 7% and
  stays `industrial`. The range leaves out banks that use a regulatory element for their capital.
- **No net interest income.** Two conditions hold. The filing reports no `InterestIncomeExpenseNet`. And it reports none of
  `InterestAndDividendIncomeOperating` and `InterestIncomeOperating`, or none of `InterestExpenseOperating` and `InterestExpense`.
- **101%.** `AssetsNet` of a small acquisition in a note lies below 50%. The upper limit leaves out a
  value that belongs to another entity.

| Measure | Sum |
| ------- | --- |
| `RegulatoryBalances` | The four sums of the table "Sum of `RegulatoryBalances`". The first one with a value counts |
| `PayablesToCustomers` | `srt:PayablesToCustomers`, else `us-gaap:PayablesToCustomers` |
| `OilGasProperty` | `OilAndGasPropertySuccessfulEffortMethodNet`, else `OilAndGasPropertyFullCostMethodNet`, else `OilAndGasPropertySuccessfulEffortMethodGross`, else `OilAndGasPropertyFullCostMethodGross`, else `ProvedOilAndGasPropertySuccessfulEffortMethod` |
| `OilGasAndOtherProperty` | The optional parts `OilGasProperty` and property, with property as in `RealEstateAndProperty` |
| `LoansAndDebtSecurities` | The sum of the optional parts of the next table |

| Part of `LoansAndDebtSecurities` | Elements, the first one with a value counts |
| -------------------------------- | ------------------------------------------- |
| Loans | `FinancingReceivableExcludingAccruedInterestAfterAllowanceForCreditLoss`, `LoansAndLeasesReceivableNetReportedAmount`, `NotesReceivableNet`, `MortgageLoansOnRealEstateCommercialAndConsumerNet`, `MortgageLoansOnRealEstate`, `LoansReceivableFairValueDisclosure`, `NotesReceivableGross` |
| Loans held for sale | `LoansReceivableHeldForSaleNetNotPartOfDisposalGroup`, `LoansReceivableHeldForSaleAmount`, `MortgagesHeldForSaleFairValueDisclosure`, `LoansHeldForSaleFairValueDisclosure` |
| Advances | `FederalHomeLoanBankAdvances` |
| Securities available for sale | `DebtSecuritiesAvailableForSaleExcludingAccruedInterest`, `AvailableForSaleSecuritiesDebtSecurities`, `MortgageBackedSecuritiesAvailableForSaleFairValueDisclosure` |
| Mortgage securities | `FinancialInstrumentsOwnedMortgagesMortgageBackedAndAssetBackedSecuritiesAtFairValue` |
| Securities held to maturity | `DebtSecuritiesHeldToMaturityExcludingAccruedInterestAfterAllowanceForCreditLoss`, `HeldToMaturitySecurities` |

| Sum of `RegulatoryBalances` | Required | Optional, the first one with a value of each list counts |
| --------------------------- | -------- | -------------------------------------------------------- |
| 1 | `RegulatoryAssetsNoncurrent`, `RegulatoryLiabilityNoncurrent` | [`RegulatoryAssetsCurrent`], [`RegulatoryLiabilityCurrent`] |
| 2 | `RegulatoryAssetsNoncurrent` | [`RegulatoryAssetsCurrent`], [`RegulatoryLiabilities`, `RegulatoryLiabilityCurrent`] |
| 3 | `RegulatoryLiabilityNoncurrent` | [`RegulatoryLiabilityCurrent`], [`RegulatoryAssets`, `RegulatoryAssetsCurrent`] |
| 4 | None | [`RegulatoryAssets`, `RegulatoryAssetsCurrent`], [`RegulatoryLiabilities`, `RegulatoryLiabilityCurrent`] |

A `LenderSignal` is a value of one of these elements: `InterestIncomeExpenseNet`,
`InterestIncomeOperating`, `InterestAndDividendIncomeOperating`,
`InterestAndFeeIncomeLoansAndLeases`, `InterestAndFeeIncomeLoansCommercial`,
`InterestAndFeeIncomeLoansCommercialAndResidentialRealEstate`, or
`ServicingAssetAtFairValueAmount`.

**New test.** `TemplateTest::Reported` reads one instant in the currency of `Assets`.
`NetAssetValuePerShare` has a unit per share, and interest income has a duration. So `TemplateTest`
gets the variant `ReportedAny(Vec<ConceptName>)`. It holds if one of the concepts has a value that ends at
the balance sheet date, in any unit. A `Conflict` counts as reported.

The rules `finance-assets` and `finance-industry` also need the absence of a value, and several tests at once. So `TemplateTest` gets two more
variants:

- `NoneReported(Vec<ConceptName>)` holds if `ReportedAny` of the same list does not hold. Its reason is `no <element>`, with the
  first concept of the list, and it adds nothing to `inputs`.
- `All(Vec<TemplateTest>)` holds if each of its tests holds. Its reason joins the reasons of its tests with `, `, in their order. The SIC code follows once, at the
  end. `inputs` holds the keys of each test in the same order, each key once. A test `Always` adds neither.

"No net interest income" has an "or", so each finance rule has two conditions for each condition of its lender rule. Each of the two keeps the SIC
range of the lender rule, and its test is an `All` of three tests:

1. The test of the lender rule. It is `Always` if the lender rule reads only the SIC code.
2. `ReportedAny` of `Revenues`.
3. `NoneReported`. In the first condition, its list is `InterestIncomeExpenseNet`, `InterestAndDividendIncomeOperating`, and `InterestIncomeOperating`.
   In the second, it is `InterestIncomeExpenseNet`, `InterestExpenseOperating`, and `InterestExpense`.

STA-1129 builds both variants and a test for each.

- `InvestmentOwnedAtFairValue` and `AssetsNet` are measures of their one element.
- `RegulatoryAssets` and `RegulatoryLiabilities` are totals, so a current part never adds to them. On
  2027-01-02, 41 of the 89 filers with a regulatory balance report the total of the assets and its current part. The parts come first,
  because a filer can tag a total for some of the items only.
- `PayablesToCustomers` is in the family `srt`. Filings up to the release 2018 use the `us-gaap`
  element. Every other element of the rules is in `us-gaap`.
- The reason of `ReportedAny` is `<element> reported`, and `, <scheme>:<code>` if the condition has a
  SIC range. It names the first concept of the list that counts as reported. `inputs` holds the key of
  its longest period, then of its first unit in text order.
- A condition that reads only the SIC code has the reason and the inputs of `insurance-carrier`.

#### Measures

A filing can report one amount under several elements. `A` else `B` takes `B` only if `A` has no
value.

| Measure | Sum |
| ------- | --- |
| `Deposits` | `Deposits`, else `DepositsDomestic` + `DepositsForeign`, else `InterestBearingDepositLiabilities` + `NoninterestBearingDepositLiabilities`, else `InterestBearingDepositLiabilitiesDomestic` + `NoninterestBearingDepositLiabilitiesDomestic` + the optional `InterestBearingDepositLiabilitiesForeign` and `NoninterestBearingDepositLiabilitiesForeign` |
| `PolicyLiabilities` | The sum of three optional parts. Part 1 is `LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense`, else the optional `LiabilityForFuturePolicyBenefits` and `LiabilityForClaimsAndClaimsAdjustmentExpense`. Part 2 is `UnearnedPremiums`. Part 3 is `PolicyholderContractDeposits`, else `PolicyholderFunds` |
| `BrokerAssets` | The optional parts `ReceivablesFromBrokersDealersAndClearingOrganizations`, `ReceivablesFromCustomers`, `SecuritiesBorrowed`, `SecuritiesPurchasedUnderAgreementsToResell`, and `FinancialInstrumentsOwnedAtFairValue` |
| `RealEstate` | `RealEstateInvestmentPropertyNet`, else `RealEstateInvestments`, else `RealEstateInvestmentPropertyAtCost`, else `InvestmentBuildingAndBuildingImprovements` |
| `RealEstateAndProperty` | The optional parts `RealEstate` and property. Property is `PropertyPlantAndEquipmentNet`, else `PropertyPlantAndEquipmentAndFinanceLeaseRightOfUseAssetAfterAccumulatedDepreciationAndAmortization` |

`PremiumsEarnedNet` is a measure of its one element. The last two elements of `RealEstate` are
gross amounts. Ventas reports only the last one in a 10-Q.

#### Values the Rules Read

- **No dimensions.** The rules read only values without dimensions.
- **One entity.** The rules read only values of the entity of the filing.
- **Balance sheet date.** It is the end of the `Assets` value nearest to the period of report,
  within 7 days. Notes rounds the period of report to a month end, so the two dates can differ. If
  two ends are equally near, the later one counts.
- **Currency.** It is the unit of that `Assets` value. If `Assets` has several units, the first in
  text order counts. The rules read only values in this unit.
- **Instants.** Each balance sheet value is the instant at the balance sheet date.
- **Durations.** `PremiumsEarnedNet` and `Revenues` cover the same duration. It is the longest one
  that ends at the balance sheet date and has both values.
- **Exact limits.** Each limit is inclusive. The rules compare the exact decimals, not the rounded
  percentage of the reason.

#### Missing Inputs

| Case | Effect |
| ---- | ------ |
| No `Assets` within 7 days of the period of report, or no period of report | The filing gets no template |
| A required element of a sum has no value | The next sum of the measure runs |
| An optional element has no value | It adds nothing. If no element of the sum has a value, the sum gives no value |
| A measure or its whole has no value, such as `Liabilities` | The condition is false, and the next one runs. The rules derive no value |
| The whole is zero or negative | The condition is false |
| Dedup reports a `Conflict` for the element | It has no value for a share. It still counts as reported for `AssetsCurrent` and `LiabilitiesCurrent` |
| `Assets` itself has a `Conflict` | It still sets the date and the currency. Each share of `Assets` is false |
| The fact is nil | It has no value, and it does not count as reported |
| The filing has no industry code, or one of another scheme | Each condition with a SIC range is false |

A filing without `Assets` is, for example, a 10-K/A that adds only Part III. With
`default`, it replaces the template of the 10-K of the same period.

#### Classified Flag

`classified` is true if the filing reports `AssetsCurrent` or `LiabilitiesCurrent` at the balance
sheet date. The rule `classified` reads only `AssetsCurrent`. So a filing with only
`LiabilitiesCurrent` has the flag, and the later rules choose its template.

#### Reason and Inputs

The reason is one line of text. It names what the first condition that holds has read:

| Rule | Format | Example |
| ---- | ------ | ------- |
| `classified` | `<element> reported` | `AssetsCurrent reported` |
| `deposits` | `<measure> <percent>% of <whole>` | `Deposits 58.9% of Liabilities` (JPMorgan) |
| `policy-liabilities` | `<measure> <percent>% of <whole>` | `PolicyLiabilities 80.1% of Liabilities` (Progressive) |
| `broker-assets` | `<measure> <percent>% of <whole>, <scheme>:<code>` | `BrokerAssets 66.2% of Assets, sic:6211` (Jefferies) |
| `real-estate`, without the SIC code | `<measure> <percent>% of <whole>` | `RealEstate 86.1% of Assets` (Sunstone) |
| `real-estate`, with the SIC code | `<measure> <percent>% of <whole>, <scheme>:<code>` | `RealEstateAndProperty 78.2% of Assets, sic:6798` (Macerich) |
| `insurance-carrier` | `<scheme>:<code>` | `sic:6331` (Berkshire Hathaway) |
| `default` | `No rule matched` | `No rule matched` |

- The percentage has one digit after the point, rounded half to even. It uses a point and no
  thousands separator.
- The examples hold the values of the latest quarter end up to 2026-09-30, read on 2026-12-22 from
  the SEC frames API.
- `inputs` holds the value key of each value that the reason names, the parts of the measure first
  and the whole last. For `insurance-carrier` and `default`, it holds the key of `Assets`. So
  `inputs` is never empty.
- If one of these values has a `Conflict`, `inputs` holds the key of each of its ranks, sorted.

#### Known Limits

- [ADR 0142](../docs/adr/0142-industry-template-per-filing.md) lists the companies near a limit and
  the industries that no template fits.
- The SIC code describes the company, not a segment. The rules above run only on the consolidated
  company. "Template of a Segment Member" holds the rules of a member.

#### Template of a Segment Member

> **Status:** designed, not built.
> [ADR 0142, Amendment 2](../docs/adr/0142-industry-template-per-filing.md#amendment-2-a-segment-member-has-rules-of-its-own-without-the-sic-code)
> records the options and the measurements.

A segment member can follow another industry than its company. Berkshire Hathaway is an insurer, and
its member `RailroadUtilitiesAndEnergy` is industrial. So a member has rules of its own.

A member is one pair on an axis of kind `BusinessSegment`, `Geography`, or `Product`. It gets a
template only if its `Assets` at the balance sheet date of the filing are above zero.

`UsGaap` has five rules for a member. Each `RuleId` is `us-gaap/member-template/<name>@1`:

| Order | Name | Template | The rule matches if |
| ----- | ---- | -------- | ------------------- |
| 1 | `classified` | `industrial` | The member reports `AssetsCurrent` |
| 2 | `deposits` | `bank` | `Deposits` is at least 25% of `Assets` |
| 3 | `policy-liabilities` | `insurer` | `PolicyLiabilities` is at least 10% of `Assets` |
| 4 | `real-estate` | `real_estate` | `RealEstate` is at least 40% of `Assets` |
| 5 | `property` | `industrial` | `Property` is at least 40% of `Assets` |

- **No match gives no row.** No rule is a default, and a member never takes the template of its
  company. If the filing has no balance sheet date, no member gets a template.
- **No rule reads the SIC code.** No `TemplateCondition` of a member rule sets `industry`.
- **Values.** The measures are those of "Measures". `Property` is a new measure: the property of
  `RealEstateAndProperty`, with its fallback. Each value has exactly the dimensions of the
  member, the date and the currency of its `Assets`, and the entity of the filing. "Missing Inputs"
  holds as for a filing, except its first row and the row on `Assets` with a `Conflict`. A member
  whose `Assets` have a `Conflict` gets no template.
- **`classified` flag.** It is true if the member reports `AssetsCurrent` or `LiabilitiesCurrent`.
- **Reason and inputs.** They follow "Reason and Inputs", for example `PolicyLiabilities 18.5% of
  Assets` and `Property 75.0% of Assets` for the two members of Berkshire Hathaway
  at 2025-12-31.
- **Trait.** A plug-in with member rules implements a new trait, so `TemplateRules` does not change:

  ```rust
  /// The rules that assign an industry template to a segment member.
  pub trait MemberTemplateRules: TemplateRules {
      /// The rules in the order in which they run. The first match wins, and no match is no template.
      fn member_template_rules(&self) -> &[TemplateRule];
  }
  ```

  It is a subtrait, because the member rules read `total_assets()` and `classified_concepts()`.
  `Registry::with_member_template_rules` attaches it, as `with_template_rules` does.
- `core::template::assign_member_templates(copies, filing, registry) -> Vec<TemplateAssignment>` runs
  the rules. The vector is sorted by dimensions. The standardize filing step writes one row of
  `filing_templates` per assignment.
- **Series step.** It reads only the template of the consolidated company. A segment value gets no
  check, so the template of a member changes no value of the standardized layer. Gold shows it on
  the segment.

### Namespace

`Namespace` is an open value type: a prefix and a URI, as an instance declares it. Every filer adds
its own extension namespace, so no closed set exists. The URI is the identity, as XBRL defines it.
`Namespace` is a parser input only. Each fact holds a family and a version instead.

Each US GAAP release has its own URI, for example `http://fasb.org/us-gaap/2017-01-31` and
`http://fasb.org/us-gaap/2026`. So a plug-in cannot own one URI. It owns a namespace family:

- A `NamespaceFamily` is the part of the URI without the release, for example `us-gaap` for every
  `http://fasb.org/us-gaap/<date>` URI. The release part goes to `taxonomy_version`.
- A `ConceptName` is a family and a local name. The registry routes on the family. The alias lists
  and `element()` match on the family and the local name, so one plug-in resolves the concepts of
  every release.
- The Notes data set has no URI. Its `tag` table gives the prefix and a `version`, for example
  `us-gaap/2017`.

The split of a URI into a family and a version:

- Each plug-in declares, per family, one or more URI patterns and where the release sits in each,
  for example `http://fasb.org/us-gaap/{release}` and
  `https://xbrl.ifrs.org/taxonomy/{release}/ifrs-full`. It also declares the `version` prefix that
  the Notes data set uses for the family.
- A plug-in can also declare a family that it does not resolve. The split then works, and the
  registry routes no fact of that family to a plug-in. `us_gaap` declares the other SEC taxonomies
  this way, for example `ecd`, `country`, and `currency`.
- The parser asks the registry to split each URI, or each Notes `version`. The plug-ins own the
  patterns, and the core owns the lookup.
- `taxonomy_version` holds the family and the year of the release, for example `us-gaap/2017`,
  whether the URI says `2017-01-31` or `2017`. This is the form of the Notes `tag` table, so both
  sources give the same value key.
- A URI that the schema of the filing defines is an extension. Its family is the filing ID, and so
  is its `taxonomy_version`. In the Notes data set, a `version` equal to the accession number marks
  an extension tag. The parser adds the `sec:` prefix, so both sources write the same filing ID.
- A URI or a Notes `version` that is neither declared nor an extension keeps its fact. The full URI
  or `version` becomes the family and the version, and the parser returns a finding that names the
  family. So a new SEC taxonomy shows up as a finding in both sources, and the as-is layer keeps
  every fact.
- The instance writes the full URI, for example `http://xbrl.sec.gov/xyz/2027`, and Notes writes
  `xyz/2027`. So until a plug-in declares the family, its facts do not join between sources or
  across releases. The fix is to declare the family.
- The `tag` table of the Notes data set has the key `tag` and `version`, and an extension tag has
  the accession number as its `version`. So the filing ID is enough as the family of all extension
  concepts of a filing.

An enum per plug-in was the alternative. It makes the fact type generic, and an extension concept
has no plug-in at all.

### Taxonomy Data in Code

A generator reads the vendored FASB and SEC files and writes Rust tables into `us_gaap/taxonomy.rs`. The
generated file is checked in. A developer runs the generator once per new release, with
`cargo run -p xbrl --features generator --bin generate_us_gaap`.

- The generator is the module `us_gaap::generator`, behind the cargo feature `generator`. A
  normal build of `xbrl`, or of a crate that depends on it, leaves the module out. No container
  runs it. It reads XML with `roxmltree`, the XML library of the instance parser. rustdoc
  compiles the module without the feature, so the doc check of CI covers it.
- `xbrl` lists itself as a dev-dependency with the `generator` feature, so every test build,
  CI included, runs the tests of the generator.
- A concept is a top-level `xs:element` with a `substitutionGroup`. The `us-gaap` 2026 schema has
  17,182 declarations and 17,179 concepts. The other 3 are domain helpers of typed dimensions.
  The `srt` 2026 schema has 620 concepts, and the `dei` 2026 schema has 207.
- The SEC puts the `dei` label linkbase into the `xs:appinfo` of a schema file. So the generator
  reads every `link:linkbase` of a file, at the root or nested.
- The data type of a concept is the text of the schema, for example `xbrli:monetaryItemType`.
- The generator resolves each arc of a linkbase through the labels of the locators and resources
  of its link. It never guesses a concept from the text of a label.
- Some calculation arcs point to `srt` concepts, so each arc names the family of both ends.
- Each calculation arc keeps the role of its calculation link, its network. A concept can sum
  different children in different networks. `Revenues` has 20 children in the income statement,
  2 in the statement of other comprehensive income, and 2 in the first alternative income
  statement. A sum over all its arcs counts revenue more than once, so a sum takes the arcs of
  one role.
- `ELEMENTS` holds one row per concept of the `us-gaap`, `srt`, and `dei` schemas: family, name,
  standard label, data type, balance, and period type. The rows are sorted by family and name.
- `CALCULATION_ARCS` holds the summation arcs of the statement groups in `stm/`, sorted by role,
  parent, and child. Each row names its role. Within one role, an arc appears once. The
  calculation linkbases of the disclosure groups are not vendored.
- The generator fails if two arcs of one role join the same concepts with different weights.
- `us_gaap/table.rs` defines the row types. The rows hold `&'static str`, so the tables need no
  initialization at program start.
- `mod.rs` marks the generated module `#[rustfmt::skip]`, so `cargo fmt` keeps the bytes that
  the generator writes.
- A test in the generator crate runs the generator and compares its output with the checked-in
  file. If the vendored files or the generator change the output and nobody runs the generator,
  the test fails.

- A new release is a reviewable diff of arcs and labels.
- The build does not parse XML.
- The checksum is the SHA-256 of the `MANIFEST` files of `taxonomy/us-gaap/<year>/`,
  `taxonomy/srt/<year>/`, and `taxonomy/dei/<year>/`, joined in that order. A `MANIFEST` has one
  line per vendored file, sorted by path, with the SHA-256 of the file. A test recomputes the
  checksum and compares it with the value in the generated code.

Alternatives: a `build.rs` that parses the XML at build time (slower builds, build logic is hard
to test), or `include_bytes!` and a parse on first use (14 MB of labels parsed at each start, a bad
file fails at run time).

### Release in Use Today

- `us_gaap/mappings.rs` names no release. Its tags are picked by hand from filings. An alias list
  bridges renames across releases, so it does not come from one release. The unit test
  `should_find_reference_data_for_every_alias_part_and_line_except_the_removed_ones_when_created`
  names each tag that the 2026 schema does not define, such as `SalesRevenueNet`. The unit test
  `should_find_removed_element_for_every_alias_part_and_line_that_the_release_lacks` checks that the
  table of removed elements holds each of them (see "Releases Over Time").
- `us_gaap/taxonomy.rs` holds the generated tables of the 2026 release (see "Taxonomy Data in
  Code").
- The US GAAP 2026 release lives in `xbrl/taxonomy/us-gaap/2026/`. The files come from the FASB
  release zip `https://xbrl.fasb.org/us-gaap/2026/us-gaap-2026.zip`, published 2026-01-31, and
  keep its bytes and its folder names:
  - `elts/us-gaap-2026.xsd`: the element schema, with data type, balance, and period type.
  - `elts/us-gaap-lab-2026.xml`: the label linkbase.
  - `elts/us-gaap-depcon-def-2026.xml` and `elts/us-gaap-depcon-pre-2026.xml`: the deprecated
    concepts of the release (see "Releases Over Time").
  - `stm/`: all 26 statement groups, each with its entry schema and its linkbases. The release
    has no unclassified balance sheet for all industries. Its unclassified balance sheets are per
    industry (`sfp-dbo`, `sfp-ibo`, `sfp-sbo`, `sfp-ucreo`).
  - `MANIFEST`: one line per vendored file, sorted by path, in the format of `sha256sum`. A test
    in `tests/it/us_gaap_manifest.rs` recomputes the `MANIFEST` of every release folder.
- The files keep the CRLF line ends of the FASB. `.gitattributes` marks the folder `-text`, so Git
  never changes a byte.
- The US GAAP 2026 release imports the `srt` 2026 and the `dei` 2026 releases. Each lives in
  its own folder, with a `MANIFEST`, and keeps the bytes of its publisher:
  - `xbrl/taxonomy/srt/2026/elts/`: `srt-2026.xsd` and `srt-lab-2026.xml`, from the FASB zip
    `https://xbrl.fasb.org/srt/2026/srt-2026.zip`, with its folder names.
  - `xbrl/taxonomy/dei/2026/`: `dei-2026.xsd` and its label linkbase `dei-2026_lab.xsd`, from
    `https://xbrl.sec.gov/dei/2026/`. The SEC publishes no zip for `dei`.
- The release ID `us-gaap/2026` names the US GAAP release. It also stands for the `srt` and `dei`
  releases that the US GAAP release imports, so they get no release ID of their own. The
  checksum covers the files of all three folders. So a changed `srt` or `dei` file changes the
  checksum, and the release ID stays the same.

### Releases Over Time

A taxonomy changes in two ways, and the design handles each one separately:

- **Renamed or retired concepts.** The as-is fact keeps the concept and the `taxonomy_version` of
  its filing. The alias lists of a plug-in map the old and the new names to one standard concept,
  so an alias list spans releases. Our own concept set does not change with a release.
- **A new release each year.** It gets its own folder, `xbrl/taxonomy/us-gaap/<year>/`, and the
  `srt` and `dei` releases that it imports get theirs. The
  generator rebuilds the tables, the PR shows the changed arcs and labels, and the release ID and
  checksum change. A new release changes the release ID on each fact, not the rule version. A rule
  version goes up only when we change the rule itself. The standardized layer is built again from
  the as-is layer, with no new download and no new parse.

Which release resolves an old filing (decided by the owner on 2026-11-07):

| Option | Pro | Con |
| ------ | --- | --- |
| A. The newest release only | One set of tables | Retired concepts have no reference data. Old filings use today's tree |
| B. Every release, picked by the `taxonomy_version` of the filing | Exact for every filing | 18 yearly releases (2009 to 2026) to vendor and generate |
| C. The newest release, plus the retired elements with the schema of the last release that defined each (chosen for the MVP) | Retired concepts get their reference data | Old filings use today's tree |

- B and C differ only in tier 4, the sums along the calculation tree. Tiers 1 to 3 do not use the
  tree.
- Where a tree changed, mostly with a new standard such as revenue in 2018 or leases in 2019, the
  newest tree names concepts that an old filing does not use. So C gives no tier 4 value for most
  such filings. The share of wrong values is not measured.
- The difference is not measured. Measure it once the transform produces standardized facts. If it
  matters, move to B. B adds release folders and needs no change to the design, because each fact
  names its release.

How option C gets the reference data of a retired element. The FASB publishes no separate list
of retired elements. A check of the releases 2011 to 2026 on 2026-11-08 found two kinds:

- **Deprecated, still defined.** A release keeps a deprecated element in its schema for some
  years. The 2026 schema holds the elements deprecated in 2024, 2025, and 2026. Their standard
  label ends with the year, for example `(Deprecated 2026)`. The `depcon` definition linkbase links
  each one to the concept that replaces it, and the `depcon` presentation linkbase lists them.
  These elements come from `us-gaap-2026.xsd`, so `elements()` covers them with the 2026 release.
- **Removed.** The FASB drops a deprecated element from the schema in a later release.
  `SalesRevenueNet` is deprecated in 2018 (label `Revenue, Net (Deprecated 2018-01-31)`) and last
  defined in the 2020 schema. 6,628 concepts of the schemas 2011 to 2025 are missing from 2026.
  Their last definitions spread over 14 releases, 2012 to 2025. The count takes each concept, a
  top-level `xs:element` with a `substitutionGroup`, as "Taxonomy Data in Code" defines it. A
  count of each top-level `xs:element` gives 6,637. The 9 more are domain helpers of typed
  dimensions, such as `InvestmentIdentifierAxis.domain`, and no fact can use them.

The fields that the FASB files hold for a retired element:

| Field | Source |
| ----- | ------ |
| Name, data type, balance, period type | The schema of the last release that defines it |
| Label, deprecation date | The label linkbase of that release, as text at the end of the label |
| Replacement concept | The `depcon` definition linkbase of that release, for some elements |

The release that retires an element is not a field. It is the date in the label, or the first
release whose schema no longer defines the element.

`elements()` covers the elements of the 2026 schema, including the deprecated ones. The removed
elements come from a generated table, `us_gaap/removed.rs`, and the FASB files it comes from are not
vendored ([ADR 0058](../docs/adr/0058-generated-table-of-removed-us-gaap-elements.md)):

- `xbrl/taxonomy/us-gaap-removed/MANIFEST` names the 28 source files: the element schema and the
  label linkbase of each of the 14 releases. Each line holds the SHA-256 and the URL of one file,
  in the format of `sha256sum`.
- A developer downloads the files and runs
  `cargo run -p xbrl --features generator --bin generate_us_gaap_removed -- <folder>`. The doc of
  the binary gives the commands. The generator refuses a file whose SHA-256 differs from the
  `MANIFEST`. No test runs it, because it needs the files.
- The generator reads the releases from the newest to the oldest. A concept that the 2026 schema
  does not define gets the data of the newest release that defines it. So each row names its last
  release.
- The deprecation date is the text at the end of the standard label: a release date, such as
  `(Deprecated 2018-01-31)`, up to 2021, and a year, such as `(Deprecated 2020)`, from 2022. Each
  release up to 2021 is dated January 31, so the row keeps the release of the date, for example
  `us-gaap/2018`. The generator refuses another date. 480 labels name no date.
- The plug-in returns the rows through the trait `RemovedElements`, next to `Taxonomy`.
  `Taxonomy::element()` returns `None` for a removed element, and
  `RemovedElements::removed_element()` returns its data. Each `RemovedElement` holds an
  `ElementReference` that names its last release, and the release of its deprecation date.

### `us_gaap`

- Owns the namespace families `us-gaap` and `srt`. For the MVP it also owns `dei`. It declares,
  without resolving, the other SEC taxonomies: `country`, `currency`, `cyd`, `ecd`, `exch`, `ffd`,
  `invest`, `naics`, `rxp`, `sic`, `snj`, `spac`, and `stpr`. A family missing from this list
  shows up as a finding of the parser, and the fix is to declare it.
- Its URI patterns name the FASB (`http://fasb.org/<family>/{release}`), the SEC
  (`http://xbrl.sec.gov/<family>/{release}`), and XBRL US (`http://xbrl.us/<family>/{release}`),
  which published the `us-gaap` and `dei` releases of 2009 and 2010.
- `UsGaap::new` builds the release, the calculation tree, and the element reference data from the
  generated tables. `element()` finds a concept of `us-gaap`, `srt`, or `dei` by a binary search
  on the elements, which are sorted by family and name. It returns `None` for an element that a
  release before 2026 removed.
- The calculation tree holds the arcs of every role. Each arc names its role.
- `aliases()` returns one alias list per definition of `mappings.rs`. `UsGaap::new` builds the
  lists from the definitions, so the `xbrl` crate holds each list once. Each definition names its rule ID as a
  const next to the list. The rule name is the kebab case of the standard concept, at version 1,
  for example `us-gaap/alias/operating-cash-flow@1`.
- An alias list holds only concepts that equal the whole standard concept, such as the names of one
  total across releases. It holds no part of the total, except for `DebtChange` and `StockIssued`
  (see "Lines of Every Template") and `ReinsuranceRecoverables` (see "Lines of the Insurer"). A
  later concept that is no part can still be narrower than the first, as for
  `PolicyholderBenefitsAndClaims` (see "Lines of the Insurer"). A concept that is wider than its
  standard concept joins only if its values name a scope, as the debt with finance leases does. The
  second concepts of `HeldToMaturitySecurities`, `PremiumsReceivable`, and `PolicyholderFunds`, and the
  first concept of `PolicyAcquisitionCostAmortization`, are the exceptions. Without a scope, such a concept gives the standard concept a different meaning per
  filer, and the `Synonym` confidence does not show it. For example, `ReceivablesNetCurrent` also
  holds receivables that are not from customers, so it is not an alias of `AccountsReceivable`. `InterestExpense` in the
  list of `OperatingInterestExpense` is an exception too. It can hold interest outside operations, and
  it names no scope (see "Lines of the Bank"). The second concepts of `PolicyholderDeposits` and
  `PolicyholderWithdrawals` are separate lines.
- Apart from `DebtChange`, `StockIssued`, and `ReinsuranceRecoverables`, a part stands for the whole
  only through the part rule, `us-gaap/part/<standard concept>@<version>`, or
  `us-gaap/narrow-part/<standard concept>@<version>` for a narrow part. A line that the calculation linkbase of
  the filer proves is the exception: `us-gaap/proven-part/<standard concept>@<version>`. It exists for `Revenue`,
  `PretaxIncome`, `NetIncome`, `NetIncomeAttributableToParent`, `ExchangeRateEffect`, and `EquityAttributableToParent` (see "Revenue of Banks, Utilities, and
  Producers" and "Lines of the Bank"). `PART_CONCEPTS` in
  `mappings.rs` names the parts of a standard concept and its other parts. The other parts are the
  concepts that sum to the total with the part: the siblings of the part, and the siblings of each
  concept between the part and the total, in the 2026 calculation tree.
  - An other part in `other_part_trees` also counts with each concept below it, because filers
    often report those concepts instead. Of the concepts below `NoninterestIncome`,
    `NetInvestmentIncome`, and `InterestIncomeExpenseAfterProvisionForLoanLoss`, only
    `RevenueNotFromContractWithCustomerExcludingInterestIncome` counts. It is the sibling of both
    parts below `NoninterestIncome`. The rest holds interest expense and gains that most filers
    report outside revenue.
  - For `InterestExpense`, the 2026 calculation tree has no arc to its parts. Its label, "Interest
    Expense, Operating and Nonoperating", names two parts, `InterestExpenseNonoperating` and
    `InterestExpenseOperating`. Each blocks the other. The third part is `InterestExpenseDebt`.
    Some insurers and many commercial filers report only this element. It blocks neither of the two, because filers report it as a detail of them.
    The bank lines below `InterestExpenseOperating` block `InterestExpenseNonoperating` and
    `InterestExpenseDebt`, but not `InterestExpenseOperating`, which holds them. Other interest,
    such as `InterestExpenseSubordinatedNotesAndDebentures`, blocks only `InterestExpenseDebt`
    ([ADR 0153](../docs/adr/0153-interest-expense-of-banks-and-insurers.md)).
    `InterestExpenseBorrowings` does not count. Commercial filers report its children in the debt
    note, as parts of `InterestExpenseNonoperating`.
  - For `PretaxIncome`, the 2026 calculation tree has no arc to the split by country. The foreign amount
    and the existing part block the domestic amount (see "Lines of the Bank").
  - For `ShareRepurchases`, the last part is `TreasuryStockValueAcquiredCostMethod`, the cost of the
    shares that the company took into its treasury. Some companies, such as Fiserv, report the cash
    paid only with an element of their own ([ADR 0163](../docs/adr/0163-treasury-cost-as-share-repurchases.md)).
    The value carries the scope `CostOfTreasuryShares` and gives no segment value. It counts only if
    all of these hold:
    - The value is above zero.
    - The filing reports the same value for one member of the axis `EquityComponents` in the same span,
      so it is a line of the statement of equity. A note can hold the cost since the start of a
      program. `PartAliases::parts_proven_on_axis` names the part and the axis.
    - The filing reports no other buyback element in any period, with any value, zero included. A nil
      value does not count. The elements are the concepts of the cash paid, such as
      `PaymentsForRepurchaseOfEquity`, and two concepts of repurchased shares:
      `StockRepurchasedDuringPeriodValue` and `StockRepurchasedAndRetiredDuringPeriodValue`.
      `PartAliases::parts_only_without` names them. A value on an axis of a related party does not
      count, because it is a detail of one purchase. `PartAliases::detail_axes` names the two axes,
      `RelatedPartyTransaction` and `RelatedPartyTransactionsByRelatedParty`. The value still counts if
      it has the member `NonrelatedParty` on any axis, or if it is above the cost. It also counts if the
      cost has a value on one of the two axes. The cost without dimensions can then omit that purchase.
      A 10-Q can report the cash only for the year to date, and the cost also for each quarter. Next to
      repurchased shares under another element, the cost can hold only the shares withheld for the taxes
      of employees.
  - For `DepreciationAmortization`, the concepts below `AdjustmentForAmortization` that amortize
    an operating asset also count, and `Depletion` counts with each concept below it. The accretion of investment discounts, the amortization of
    financing costs, deferred hedge gains, and loan origination fees do not count. Filers report
    them outside D&A as their own add-back.
  - For `CostOfRevenue` and `DepreciationAmortization`, the 2026 calculation tree has no arc to
    `DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1`. It is an other part of both,
    because it holds the amounts of two other parts: `DeferredPolicyAcquisitionCostAmortizationExpense` and
    `AmortizationOfValueOfBusinessAcquiredVOBA`.
  - A concept can sit in two alias lists, as `EarningsPerShareBasicAndDiluted` does. A conflict
    finding then names the first of the two standard concepts, in the order of `aliases()`.
  - The part rule runs only if no concept of the alias list resolves. Of the parts that the filing
    reports, the first that no other part blocks wins, with confidence `Synonym`.
  - An other part in the same period and unit blocks the part. For a value without dimensions, it
    blocks in any dimension. For a segment value, "Resolution of a Segment Value" gives the
    rule. Then the
    standard concept gets no value from tiers 1 and 2. A value of zero does not block, because
    then the part equals the whole.
  - A total of other parts blocks the part only if the filing reports none of the other parts in
    the period, with any value, zero included. A filer can report the total in place of its
    other parts. The three cash flow totals name `NetCashProvidedByUsedInDiscontinuedOperations`,
    the discontinued operations of all activities. A filer that reports the flow of an activity,
    even as zero, reports the line as the sum of the flows, so the line does not block that part.
  - Two parts that are siblings, such as `ShortTermBorrowings` and
    `LongTermDebtAndCapitalLeaseObligationsCurrent` below `DebtCurrent`, are each an other part of
    the other. A part never blocks itself. So a part of zero loses to a sibling with a value. The
    concepts below the two parts do not count, because filers report them in the notes next to
    the part.
  - A part can have its own other parts, which block that part only. A definition names them
    with `with_own_other_parts`. The siblings of `SalesRevenueGoodsNet` and
    `SalesRevenueServicesNet` are their own other parts, so neither blocks the contract revenue
    parts of `Revenue` ([ADR 0049](../docs/adr/0049-concepts-before-2018-and-the-cash-scope.md),
    Amendments 2 and 4).
  - For example, `StockholdersEquity` stands for `Equity` only if the filing reports no
    `MinorityInterest`. `Cash` and `CashAndDueFromBanks` stand for `CashAndEquivalents` only if the
    filing reports no cash equivalents, no `InterestBearingDepositsInBanks`, and no
    `FederalFundsSold`. Each also has its own other parts
    ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md)).
  - The earnings per share of the continuing operations stand for `EarningsPerShareBasic` and
    `EarningsPerShareDiluted` only if the filing reports no income of discontinued operations, no
    extraordinary item, and no effect of a change in an accounting principle. A figure per share
    other than zero stops them in its period. A total, such as `IncomeLossFromDiscontinuedOperationsNetOfTax`, or a
    line below it stops them in the whole filing, zero included. The gain on a disposal before tax does not
    ([ADR 0191](../docs/adr/0191-earnings-per-share-of-continuing-operations.md)).
  - For `Equity`, `NetIncome`, `OtherComprehensiveIncome`, and `ComprehensiveIncome`, the total is
    also an other part. A filer can tag the total only with a member, such as the noncontrolling
    interest. Then the parent part is not the whole.
  - The other parts leave out a sibling that filers also report outside the total, such as
    `GainsLossesOnSalesOfAssets` below `Revenues`. Its fact does not show a second part of the
    total, so it blocks the part with no cause. `IncomeLossFromEquityMethodInvestments` is the
    exception for `PretaxIncome`. Some filers report it after income tax. Then the part gives a value
    only if the calculation of the filer proves it (see "Lines of the Bank"). Without this block, a filer that reports this income before income tax gets a pretax value
    that leaves the income out.
  - A wider concept gets no such rule. A filer picks a wider concept because its line mixes the
    parts. So the filing reports no other part, and the check passes with the wrong value. The part
    of `FuturePolicyBenefits` is the exception, because some filers report the claims next to it
    (see "Lines of the Insurer").
- A line total, `us-gaap/total/<standard concept>@1`, adds lines that a filing reports in place of
  a total. "Three Layers" lists its forms. By default, it runs only if no alias and no part gives a
  value in the period and set of dimensions.
- A parts total, `us-gaap/parts-total/<standard concept>@1`, has the form of a line total. It runs if
  no alias, part, or line total of the concept gives a value. The filed sum runs after it, and confirms or replaces its value. Only `CapitalExpenditures` has one, in
  `PARTS_TOTAL_CONCEPTS`.
- Ten standard concepts have a line total: `Revenue` (see "Revenue of Banks, Utilities, and
  Producers"), `CashAndEquivalents`, `IntangibleAssets`, `DividendsPaid`, `ProvisionForCreditLosses`
  (see "Lines of the Bank"), and `CapitalExpenditures` and the four sums of "Lines of Every Template".
  - A blocking line stops the line total, because the sum is then not the whole. It blocks as an other
    part blocks a part. `LINE_TOTAL_CONCEPTS` names the blocking lines
    ([ADR 0156](../docs/adr/0156-blocking-lines-of-a-line-total.md)). They are the siblings of the
    lines, and the siblings of each concept between the lines and the total, in the 2026 calculation
    tree. `CashEquivalentsAtCarryingValue` also counts with each element below it. Nine totals
    differ:
    - `CapitalExpenditures` adds most siblings as lines, and only `PaymentsForDelayedTaxExemptExchange`
      blocks it. `PaymentsToAcquireIntangibleAssets` and `PaymentForAcquisitionCryptoAsset` do not count
      and do not block.
    - `ProvisionForCreditLosses` has no blocking lines, because it is the difference of two subtotals.
    - The four sums of "Lines of Every Template" have no blocking lines. A line outside the list
      lands in the other line.
    - `CashAndEquivalents` also has `FederalFundsSold`, and `Revenue` has no blocking lines.
    - `IntangibleAssets` leaves out `CapitalizedComputerSoftwareNet`, because filers also report it
      for internal-use software in property, plant, and equipment.
- `NetIncome` is `ProfitLoss`, the net income with the noncontrolling interest, so it matches the
  `Equity` of `Assets = Liabilities + Equity`. `NetIncomeLoss`, the part of the parent, stands for
  it only if the filing reports no `NetIncomeLossAttributableToNoncontrollingInterest`.
- `OtherComprehensiveIncome` and `ComprehensiveIncome` hold the noncontrolling interest, as
  `NetIncome` and `Equity` do. The part of the parent stands for each only through the part rule.
- No standard concept holds the expenses, gains, or losses of Concepts Statement 8, so they have
  no alias list. No US GAAP concept holds them. `CostsAndExpenses` holds only the cost of revenue
  and the operating expenses.
- The alias lists of `Revenue` and `Equity` hold only totals. The customer-contract revenue
  concepts and `StockholdersEquity` are parts.

### What `ifrs` Needs on Top

- **Its own release line.** `ifrs-full` has one release per year. ESEF adds `esef_cor`.
- **Anchors.** ESEF requires each extension concept to name the IFRS concept it is wider or
  narrower than, in the definition linkbase of the filing. The resolver reads these anchors per
  filing, next to the plug-in. An anchor resolves with confidence `Synonym`.
- **`dei` in its own plug-in.** A 20-F filer at the SEC uses `ifrs-full` and `dei`. So `dei` moves
  out of `us_gaap`.
- **Labels in more languages.** `ElementReference` holds the English standard label. Other
  languages stay out of the MVP.
- **Segment axes.** `ifrs` implements `SegmentAxes` with the segment axis of IFRS 8 and its members
  for eliminations and unallocated amounts. Its design names them from the `ifrs-full` release.
- **No debt maturity aliases.** The maturity analysis of IFRS 7 (paragraphs 39 and B11) covers all
  financial liabilities, holds undiscounted cash flows with interest, and uses time bands that the
  company chooses. It is no faithful match for the buckets of `DebtMaturities`, so `ifrs` maps no
  alias to them (see "Debt Maturities").

The open `NamespaceFamily` and `Unit` cover new namespaces and currencies. No new core type is needed.

---

## 2) Contract Types and Parsing

### Input / Output

**Input**: a source document. `adapter::edgar` takes the rows of one Notes filing, one instance
document, or the raw JSON body of an SEC API answer. The transform reads and splits the documents,
and `adapter::edgar` parses them. The pipeline reads the Notes data set and the daily filings
first. Company Facts is a secondary source.

**Output**: `AsIsFact` values, one per reported value, and one `Filing` per filing. Nothing is
resolved to standard concepts yet.

### `AsIsFact`

```text
AsIsFact {
    source: FilingSource {               // where the fact comes from
        filing:        FilingId          // "sec:0000320193-26-000001"
        filed:         jiff::civil::Date
        accepted:      Option<jiff::Timestamp>
    }
    context: Context {                   // what the fact is about, the XBRL context
        entity:        EntityId          // XBRL entity identifier: scheme and id (CIK, LEI)
        period:        Period            // Instant { end } | Duration { start, end, quarters }
        dimensions:    Dimensions        // sorted axis and member pairs, legal entity axis included
        member_families: MemberFamilies  // axis → family of its member, not in the value key
    }
    concept:           ConceptName       // namespace family and local name
    taxonomy_version:  Option<TaxonomyVersion> // "us-gaap/2026", the filing for an extension, None from adapter::edgar
    unit:              Option<Unit>      // None for text
    value:             FactValue         // Numeric(Decimal) | Text(String) | Nil
    decimals:          Option<Decimals>  // Finite(i32) | Infinite, None for text
    copy_rank:         u16               // 0 for the first copy of a fact in one filing
    footnotes:         Vec<String>
}
```

- `Period` says whether a fact is an instant or a duration, so no separate period type field
  exists.
- `Decimal` is `bigdecimal::BigDecimal`. It holds every digit the source writes. Silver stores
  `decimal128(38, 10)`, and measured values have up to 24 digits before the point and up to 8
  after it. `rust_decimal` holds 28 significant digits, too few for 24 and 8 digits.
- A duration holds its length in quarters, because the value key and the series key use it. The
  instance parser computes it as `round(days(end - start) / 91.3125)`, the
  rule that matched `qtrs` on the 622 filings of the Notes against instance comparison. The Notes
  parser computes the exact start from `durp` and uses the same rule (see "Value Key"). Every
  duration has an exact start, and `Duration::from_dates` computes `quarters` from it, so the two
  cannot disagree.
- The element reference data holds the period type that the taxonomy declares. If the plug-in has
  reference data for the concept, validation compares the two. A mismatch gives a finding and
  keeps the fact. A concept with no reference data, such as an extension concept, skips the check.
- `filed` and `accepted` are on every fact, because a point-in-time read filters on them. The Notes
  data set gives `accepted` to the minute. The new-filing path gives `filed` only.
- `FilingId` uses the same text as `source_ref` in the storage design, for example
  `sec:<accession>`.
- `adapter::edgar` gives no taxonomy version and no `iprx`, because the SEC JSON APIs carry neither. It
  writes `taxonomy_version` as `None`, and `copy_rank` in the order of the JSON. So its keys never
  join keys from Notes or the instance. The as-is store loads only the Notes data set and the
  instance XML. The SEC JSON APIs feed today's `sec` pipeline only.
- The ingestion provenance (ingestion mode, source document and its SHA-256, execution ID, load
  time, parser version) is not on `AsIsFact`. Silver stores it next to the fact, in the columns of
  `as_is_facts` ([`silver_layer.md`](../sec/design/pipeline/silver_layer.md)).
  `IngestionMode` lives in `storage`, and `xbrl` does not depend on `storage`.

### Value Key

The value key of an as-is fact:

`filing`, `concept`, `taxonomy_version`, exact period end, length in quarters (0 for an instant or a duration under about 45 days),
`unit`, `dimensions`, `copy_rank`.

The key has two requirements. It gives the same value for a Notes row and an instance fact of the
same filing. It is unique within one filing. The measurement of 2026-10-31 on 622 filings in both
sources decides the fields. The summary is in `sec/design/pipeline/ingestion_paths.md`, "Measured
Result". The figures below and the `iprx` order come from its
[findings](https://linear.app/state-machine/document/notes-rows-vs-instance-xml-findings-5d8b4e5d0abf),
section 4.

| Key option | Same in both sources? | Unique in one filing? |
| ---------- | --------------------- | --------------------- |
| Month-end date and quarters | Yes | No: 395 keys hold two values |
| Exact start and end | No: Notes misses the exact start in 29,761 of 100,303 durations. The start from `durp` closes the gap (ADR 0025) | No: 266 keys differ only in `decimals` |
| Exact end, quarters, copy rank (chosen) | Yes: Notes `ddate` with `datp` gives the exact end, and the parser numbers the copies in `iprx` order | Yes, by construction: the parser numbers the copies (see "Decisions for the Transform Design") |

- The instance parser computes `copy_rank` in the order of the SEC for `iprx`: higher precision
  first, then the distance of the end to a month end, then the distance of the length to a full
  quarter. A test on filings in both sources checks that the two ranks agree.
- The exact start stays on the fact. It is not part of the key
  ([ADR 0025](../docs/adr/0025-exact-start-splits-copies.md)). The instance gives `startDate`. The
  Notes parser computes the start as the exact end less `round((qtrs − durp) × 91.25)` days. On
  2026-11-15, the two starts agreed for 7,173 of 7,173 Notes durations in 14 filings.
- The rank makes the key unique, but it does not make two ranks one fact. Of the 395 measured
  collisions, 266 are one period with two precisions, which are copies. 129 are two exact periods
  with the same end and length, which are two facts. The exact start tells the two cases apart in
  `core/dedup/more-precise@1`, see "Dedup Rules".
- `taxonomy_version` adds no uniqueness, because the filing fixes the version of each family. It
  stays in the key because the Notes data set gives it on every row, and `as_is_facts` keys on it.
- The key names the fields only. [`silver_layer.md`](../sec/design/pipeline/silver_layer.md), "Current Facts", decides the rule for a fact from two
  sources. The write rule of gold is open for a later gold design.

### `Filing`

`Filing` is a struct, and `FilingId` is a value type that holds a source and an ID, for example
`sec:0000320193-26-000001`. Neither is a trait. One `Filing` per filing: `FilingId`, `EntityId`, form as open text (`10-K/A`), `is_amendment`,
`filed`, `accepted`, the period of report, the fiscal year and period as filed, and the company
attributes as filed in `CompanyAttributes`: name, industry code, ticker, exchange, fiscal year end.
The attributes belong to the company. A filing records them as of its filing, so a later filing
with another value is a change over time, not a conflict. The industry code holds a scheme and a
code, for example `sic:3571` or `nace:26.20`. SIC is the scheme of the SEC. A filing with another
regulator, such as an ESEF filing, uses another scheme, so the code names its scheme.

### Key Design Decisions

**Period type** — The SEC JSON doesn't explicitly label instant vs duration, but you can distinguish them: if a data point has only `end` (no `start`), it's an instant (balance sheet). If it has both `start` and `end`, it's duration (income statement, cash flow). The `frame` field also encodes this — frames ending in `I` are instants. This distinction is critical because it maps directly to which financial statement a fact belongs to.

**Namespaces** — A parser keeps every namespace it finds: `us-gaap`, `dei`, `srt`, `ifrs-full`, and the extension namespace of the filer. Resolution routes each fact to the plug-in that owns its namespace family (see "Namespace"). A fact in a family that no plug-in owns stays an as-is fact.

**Amendments and restatements** — The parser emits every value of every filing, including an amendment and the comparatives of a later filing. Dedup is a concern of the standardized layer, not of parsing.

**Concept name instability** — Concept names shift over time due to FASB taxonomy updates. Example: Apple's Revenue was `SalesRevenueNet` (2009-2017), `Revenues` (2018), then `RevenueFromContractWithCustomerExcludingAssessedTax` (2019-2025). The alias system handles this — each canonical element has a prioritized alias list. First alias that matches wins. When two aliases both exist for the same period (overlapping transition years), the first alias in the priority list wins.

### Handling Different SEC API Schemas

The SEC has three relevant JSON APIs:
1. **Company Facts** (`/companyfacts/CIK{n}.json`) — all facts for one company
2. **Company Concept** (`/companyconcept/CIK{n}/{taxonomy}/{concept}.json`) — one concept for one company
3. **Frames** (`/frames/{taxonomy}/{concept}/{unit}/{period}.json`) — one concept across all companies

All three serve data points with the same 9 keys: `accn`, `end`, `filed`, `form`, `fp`, `frame`, `fy`, `start`, `val`. The JSON envelope differs but the data points are identical.

Of the three, `xbrl` parses only Company Facts. `xbrl::adapter::edgar::company_facts` parses it into
`Vec<AsIsFact>` and `Vec<Filing>`. `xbrl` has no parser for Company Concept or Frames
([ADR 0036](../docs/adr/0036-no-company-concept-or-frames-parser.md)).

The resolution engine does not know which source an as-is fact came from.

---

## 3) Resolution

### `StandardizedFact`

`StandardizedFact` is one value of one standard concept. It replaced `ResolvedFact`.

```text
StandardizedFact {
    entity:      EntityId
    concept:     CanonicalElementKind
    period:      Period
    unit:        Unit
    dimensions:  Dimensions        // empty, or the pairs of a segment fact (see "Segment Values")
    value:       Decimal
    confidence:  Confidence        // Exact | Synonym | Derived | Computed
    rule:        RuleId            // "us-gaap/alias/revenue@1"
    release:     TaxonomyRelease   // ID and checksum
    inputs:      Vec<FactKey>      // the value keys of the as-is facts it came from
    restated:    bool              // an earlier filing reported another value for this value or an input
    scope:       Option<Scope>     // None: the full scope of the concept
}
```

- `Scope` is a `#[non_exhaustive]` enum with six variants. An alias, a part, a balance line rule, or a share class rule
  sets the scope, and a derived value takes it from the inputs that carry one ("Cash Flow Statement"):
  - `ExcludesRestrictedCash` marks a cash value that leaves out restricted cash, from a concept before
    ASU 2016-18.
  - `IncludesFinanceLeases` marks a debt value that also holds finance leases.
  - `CostOfTreasuryShares` marks buybacks that hold the cost of the shares, not the cash paid.
  - `IncludesUnpaidClaims` marks future policy benefits that also hold the unpaid claims.
  - `CanIncludeRestrictedCash` marks the cash line of a balance sheet that can also hold restricted cash.
  - `PerShareClass` marks earnings per share that the filer reports only per class of shares.
- `rule` and `inputs` replace `resolution_path: Vec<String>`. The trace is typed and joins back to
  the as-is facts.
- `inputs` replaces `sources: Vec<FilingSource>`. The input facts name their filings.
- The release and its checksum are on every fact, so a fact proves its release without a join. In a
  Parquet column, dictionary encoding stores one entry per release.
- The label, data type, and balance of an element are not on the fact. They live once per release
  in a reference table, from `Taxonomy::elements()`.

**`FactSet`** holds one entity, named by `EntityId`, one period, and one `StandardizedFact` per
standard concept. Resolution fills it, and validation checks it. It is a working set, not a storage
type. The fact store stores rows of facts.

`FactSet::insert` returns a `FactSetError` and leaves the set unchanged if a fact does not belong to
the set. It checks in this order: the entity of the fact, its period, and its dimensions. Two
periods are the same if they are of one kind and have the same end and length, and the same exact
start if both give one. So an instant fact never belongs to a set of a duration, and a fiscal year
needs one set for its duration and one for the instant at its end. A fact with dimensions never
belongs to the set (see "Segment Values"). A fact of a standard
concept that the set holds replaces the held fact.

### Rule IDs

A `RuleId` has the form `<owner>/<kind>/<name>@<version>`:

- `us-gaap/alias/revenue@1`: the alias list of a plug-in.
- `us-gaap/part/equity@1`: the parts of a standard concept that stand for the whole if the filing
  reports no other part.
- `us-gaap/narrow-part/interest-expense@2`: the part rule for a narrow part (see "Weaker Value of a
  Newer Filing"). It has the name and the version of the part rule of its concept.
- `us-gaap/proven-part/revenue@2` and `us-gaap/proven-part/pretax-income@2`: the part that the calculation
  linkbase of the filer proves to be the whole. For the pretax income, it can be a line that the filer names itself, or a
  standard element with another meaning. It has the name and the version of the part rule of its concept. Its value counts as a filed total.
- `us-gaap/proven-part/net-income-attributable-to-parent@1`: the net income available to common shareholders, or another
  line that stands for it, which the calculation linkbase of the filer proves to be the net income of the parent. It counts as a filed total.
- `us-gaap/replaced-total/net-income-attributable-to-parent@1`: the same proven amount, in place of a filed `NetIncomeLoss` that
  holds the net income of all owners. It counts as a filed total.
- `us-gaap/proven-part/net-income@1`: a filed `NetIncomeLoss` that holds the net income of all owners, by the same proof. It
  counts as a filed total.
- `us-gaap/proven-part/exchange-rate-effect@1`: the effect of exchange rates in the cash flow statement, which the
  calculation linkbase of the filer proves to be the whole effect. It counts as a filed total.
- `us-gaap/proven-part/equity-attributable-to-parent@1`: a line that the filer named itself, which its calculation linkbase
  proves to be the equity of the parent. It counts as a filed total.
- `us-gaap/balance-line/cash-and-equivalents@3`: a line of the balance sheet that the filer reports with another
  element. Its value has a scope, so it gives way to a filed total. The scope is missing if the filing shows that the line holds no
  restricted cash. For a line that the cash of the consolidated funds completes, "A cash line next to the cash of the funds"
  lists the cases with a scope.
- `us-gaap/net-balance-line/cash-and-equivalents@1`: such a line less the filed restricted cash, if each label of the line
  names restricted cash. It counts as a filed total.
- `us-gaap/entity-split/cash-and-equivalents@2`: the cash of one group of entities of the filer, if the filing proves that it is
  the cash line. Without a scope, it counts as a filed total.
- `us-gaap/entity-sum/cash-and-equivalents@1`: the sum of the cash of all groups of entities of the filer. Without a scope, it counts
  as a filed total.
- `us-gaap/reversed-sign/pretax-income@1`: a filed amount with the sign that two other lines of the filing prove. It counts as a
  filed total.
- `us-gaap/reversed-sign/exchange-rate-effect@1`: a filed amount with the sign that the cash flows and two balances of the
  filing prove. It counts as a filed total.
- `us-gaap/shared-amount/earnings-per-share-diluted@1`: the basic earnings per share, if a label of the filer says that the amount
  is also the diluted one. The rule for the basic amount has the same form. It counts as a filed total.
- `us-gaap/cents/earnings-per-share-basic@1`: one hundredth of a filed amount per share, if the income and the shares of the filing prove
  that the amount is in cents. The rule for the diluted amount has the same form. It counts as a filed total.
- `us-gaap/closing-balance/cash-and-equivalents@1`: the closing cash of a bank, if its cash lines add up to it. It counts as
  a filed total.
- `us-gaap/outside-line/deposits-outside-cash@1`: the deposits in banks of a bank whose cash leaves them out. It counts as a
  filed total. Across filings, the concept of the fact says where the deposits are, not its rule.
- `us-gaap/share-class/earnings-per-share-diluted@2`: the earnings per share of the main class of shares, if the filing reports
  no value for the whole company. Its value has a scope, so it gives way to a filed total.
- `us-gaap/total/revenue@1`: the line total of a plug-in, the sum of the lines that a filing
  reports in place of a total.
- `us-gaap/parts-total/capital-expenditures@1`: the parts total of a plug-in, the sum of the parts of a
  line that the filing does not report.
- `us-gaap/filed-sum/capital-expenditures@1`: the sum of the lines that the calculation linkbase of the filer names.
- `us-gaap/confirmed-total/capital-expenditures@1`: a value of the rule `us-gaap/total/capital-expenditures@1` that the
  filed sum confirms. The start `confirmed-` can stand before `alias`, `total`, and `parts-total`.
- `us-gaap/filed-sum/fuel-and-purchased-power@1`: the fuel lines of a utility that the calculation linkbase names. The rule is interim and not
  built ("Lines of the Utility"). If it confirms the standard elements, the kind is `confirmed-statement-sum`.
- `us-gaap/proven-sum/operating-cash-flow@1`: the sum of the continuing and the discontinued flow, which the filing proves
  to be separate. It counts as a filed total.
- `us-gaap/proven-sum/earnings-per-share-diluted@1`: the sum of the diluted earnings per share of the continuing and the
  discontinued operations, which the income of the filing proves. The rule for the basic amount has the same form. It counts as a
  filed total.
- `us-gaap/proven-part/operating-cash-flow@1`: the continuing flow, which the filing proves to hold the discontinued
  flow. It counts as a filed total.
- `us-gaap/none-reported/capital-expenditures@1`: the value 0 of a line that a complete statement does not show.
- `us-gaap/template/deposits@1`: a rule that assigns an industry template to a filing (see "Industry
  Templates").
- `us-gaap/member-template/deposits@1`: a rule that assigns an industry template to a segment member
  (see "Template of a Segment Member"). No code uses this kind yet.
- `core/identity/balance-sheet@1`: an accounting identity.
- `core/roll-up/liabilities@1`: a closed group of the roll-up tree.
- `core/period/q4-from-fy@2`: a period identity.
- `core/dedup/newest-filing@1`: a dedup rule.
- `core/contradicted-total/operating-expenses@1`: a total that the filing reports as its operating expenses (see
  "Contradicted Total").
- `core/sum/debt-maturities@1`: the check of a sum of a disclosure, `core/sum/<SUM_NAME>@1`. It
  gives findings and no value. Its own kind keeps the names of sums apart from other checks.
- `core/segment/elimination@1`, `core/segment/corporate@1`, `core/segment/unreconciled@1`: the
  roles of the segment reconciliation (see "Segment Values").
- `core/segment-sum/product@1`: the sum of the members of one axis that cover the company, by the kind
  of the axis (see "Segment Sum").
- `core/line-sum/product@1`: the sum of a line of revenue over the members of one axis, by the kind of the axis
  (see "Line Sum").
- `us-gaap/extension/net-investment-income@1`: a line sum of an approved extension concept of one company (see
  "Line Sum").
- `core/segment/product-level@1`: the mark of a product value as a total or a part (see "Product
  Levels").

The version goes up when we change the rule itself. A new release changes the release on the fact,
not the version. A core rule carries the release of the plug-in that resolved the concept.

> **Note:** until the MVP ships, we ignore the version rule above. Every rule stays at version 1,
> even when it changes (decided by the owner on 2026-11-09). A standardized fact stored before the
> MVP does not need to name the form of the rule that made it. The as-is layer keeps every input, so
> the standardized layer can be built again from it.

### Three Layers

**Layer 1 — Canonical Elements (Concepts Statement 8)**

The root elements are the target. Everything resolves down to these.

```
Assets = Liabilities + Equity
Comprehensive Income = Revenue - Expenses + Gains - Losses
ΔEquity = Comprehensive Income + Investments by Owners - Distributions to Owners
```

**Layer 2 — Resolution (how to populate each element)**

Each element has a tiered resolution chain:

| Tier | Confidence | Mechanism |
| ---- | ---------- | --------- |
| 1 | `Exact` | The first concept of the alias list of a plug-in |
| 2 | `Synonym` | A later concept of the alias list, a part with no other part reported, a proven part, or an ESEF anchor |
| 3 | `Derived` | An identity the core knows: an accounting identity or a period identity |
| 4 | `Computed` | A sum along the calculation tree of a plug-in, the line total of a plug-in, the segment sum (see "Segment Sum"), or the line sum (see "Line Sum") |

```
Element: "Revenue"
  Tier 1  Exact:     Revenues                               -> confidence: Exact
  Tier 2  Synonym:   SalesRevenueNet                        -> confidence: Synonym

Element: "Total Assets"
  Tier 1  Exact:     Assets                                 -> confidence: Exact
  Tier 3  Derived:   Liabilities + Equity                   -> confidence: Derived
  Tier 4  Computed:  AssetsCurrent + AssetsNoncurrent       -> confidence: Computed
```

The first tier that resolves wins. The line totals are the exceptions in the code. They read as-is
facts, so they run with tiers 1 and 2, after the parts. The one of the provision runs before the alias
list (see "Lines of the Bank"). Their `Computed` values win over tier 3 (see "Revenue of Banks,
Utilities, and Producers"). Every
resolved value carries which tier produced it.

**Forms of a line total.** A `LineTotal` has the forms of this table. A definition of
`us_gaap::mappings` names each form that differs from the default. The four sums of "Lines of Every
Template" use `AtLeastOne`, and `InvestmentProceeds` also names replaced parts. `CapitalExpenditures`
uses `First` and names replaced parts and a blocking line. Its parts total uses `OneOfTheFirst`.
`ProvisionForCreditLosses` subtracts a line and uses `BeforeAliases`. The other definitions use the
defaults, and some also name blocking lines.

| Field | Default | Other form |
| ----- | ------- | ---------- |
| `subtracted_lines` | None | The sum subtracts these lines, so each has the weight -1 |
| `needed_lines` | `Each`: every added and every subtracted line needs a value | `AtLeastOne`: one added line needs a value, and the sum leaves out each line without one. `First`: the first added line needs a value, and the sum leaves out each other line without one. `OneOfTheFirst(n)`: one of the first `n` added lines needs a value |
| `replaced_parts` | None | An upper line is a line that already holds its parts. If the filing reports it with a value other than zero, the sum leaves out the parts |
| `blocking_lines` | None | If the filing reports a blocking line, the line total gives no value |
| `only_without` | None | If the filing reports one of these concepts without dimensions in any period, the line total gives no value |
| `own_payment_words` | None | If the filing reports a purchase under an element of the filer with one of these words, the line total gives no value |
| `order` | `AfterParts`: the line total runs if no alias and no part resolves | `BeforeAliases`: the line total runs first |

- A blocking line stops a line total in every form.
- `replaced_parts` needs `AtLeastOne`, `First`, or `OneOfTheFirst`. With `Each`, the upper line must have a value, so a filing that
  reports only the parts gets no value.
- A subtracted line alone gives no value in any form.
- An upper line of zero does not replace its parts. The conflict of a replaced part does not block the
  sum, but the conflict of an upper line does.
- If two lines of the sum have different start dates, there is no value in any form.
- If a line total with `BeforeAliases` gives no value, the alias list and the parts run. A conflict on
  one of its lines blocks the candidate, as a conflict on the winning alias does.
- [ADR 0158](../docs/adr/0158-forms-of-a-line-total.md) gives the reasons.

The level of a derived or computed fact is the weakest of its own level and the levels of its
inputs. `Confidence` orders from `Exact` to `Computed`, so this is the maximum.

**Period identities.** A 10-Q reports Q1 to Q3 and year-to-date values. A 10-K reports the fiscal
year. `core/period/q4-from-fy@2` derives Q4 = FY − 9-month YTD, which is the same as
FY − Q1 − Q2 − Q3. The YTD form also works for the cash flow statement, which a 10-Q reports as
year-to-date only. The result has confidence `Derived`.

- The rule applies only to duration concepts in one currency, with no per-share unit and no dimensions. EPS, share counts,
  and ratios get no Q4 derivation, because they do not add over periods.
- Both inputs come from one fiscal year, after `core/dedup/newest-filing@1`, with two exceptions. First, if
  a later 10-K changed the year and the nine months did not change, the rule takes the year as
  originally filed. A later 10-K can restate the year alone, for example for a discontinued
  operation. The newest year less the old nine months is then a quarter of no basis
  ([ADR 0160](../docs/adr/0160-fourth-quarter-of-one-basis.md)).
- The original year is the newest value from a filing that reports no later year. So a
  10-K/A corrects the original year. The nine months changed if their newest value disagrees with
  the newest value known at the filing of the original year.
- The rule takes the newest year in three more cases: every filing with the year also reports a later
  year, no filing reported the nine months by then, or the original year has another scope than the
  nine months. The Q4 can then mix two bases.
- Second, a filed total, a narrow part or line total, and a parts total are of three kinds. If the two inputs are of
  two kinds and not both are confirmed, the rule replaces one of them with a value that fits, or derives nothing ("Weaker Value of a Newer Filing").
  The same holds for a pretax income of the alias rule and one of the proven part, because the standard element of the
  part leaves out the income of equity method investments. A value of the rule `us-gaap/reversed-sign/pretax-income@1` counts as
  one of the alias rule. A filed net income of the parent also does not fit one that
  replaces a filed total.
- With the original year, the four quarters can differ in total from the restated year. The Q4 names
  the filing of the original year in its `inputs`. The original year has no `restated`, so the Q4 has it
  only if the nine months have it.
- If an input has `restated`, the Q4 value has `restated` too, and chronology reports it.
- `core::period_identity::derive_q4` runs on the output of `core::dedup::newest_filing`, and reads
  the candidates of all filings for the original year. A nine-month value belongs to a
  fiscal year if its end lies one quarter before the end of the year, and its exact start equals
  the start of the year. The Q4 period runs from the day after the nine-month end to the
  year end.
- A unit is a currency if it is one ISO 4217 code and divides by nothing (`Unit::is_currency`).
  The measures carry no prefix. Two tables compiled into the binary tell a currency from a custom
  measure such as `BOE`. `core::currency_codes::iso_4217::CURRENCY_CODES` comes from List One of
  the maintenance agency SIX. `HISTORIC_CURRENCY_CODES` comes from List Three. The withdrawn codes
  count, because a series reaches back to 2009 and an old filing reports in a currency such as
  `HRK`. The tables leave out the codes that are not money: fund codes, and units of account,
  metals, `XTS`, and `XXX`.
- The year must end 47 to 137 days after the nine-month end, so that the Q4 rounds to one quarter.
  If several nine-month values fit, the rule takes the latest end.
- The rule derives nothing for a Q4 that the series already holds or that a conflict blocks.
- The rule derives nothing from a short year, such as a first fiscal year from inception or a
  transition period. Its Q4 is not FY − 9-month YTD. A year is short if it spans under 357 days,
  51 weeks, from its exact start to its end. A 52-53 week year spans 363 or 370 days.
- The Q4 value carries the release of the fiscal year value, and the inputs of both values. It
  carries the scope of its inputs. If the two inputs differ in scope, the rule derives nothing: the
  difference of two scopes is a value of neither. No finding reports such a quarter, and the gap
  check does not see it, because the fiscal year value fills its end.
- A separate level for period derivations was the alternative. It changes every consumer filter,
  and its order against `Derived` and `Computed` is not clear. The rule ID already tells the two
  apart.

**Layer 3 — Validation (invariants as constraints)**

Once elements are populated, enforce the identities:

```
Check:  Assets == LiabilitiesAndEquity == Liabilities + TemporaryEquity + Equity
Check:  NetChangeInCash == Operating CF + Investing CF + Financing CF + ExchangeRateEffect
Check:  every closed group of the roll-up tree adds up
Check:  cash at the day before the start + NetChangeInCash == cash at the end
```

"Roll-Up Tree", "Checks the Tree Gives", lists every check. The cascade of the income statement
replaces the check Net Income = Revenue − Expenses + Gains − Losses.

The weakest confidence of the inputs of a failed check tells what the failure means:

- All inputs `Exact`: the filing is inconsistent.
- At least one input `Synonym`, and none weaker: check the alias list first, then the filing.
- At least one input `Derived` or `Computed`: check the derivation first, then the filing.

The finding of a failed check carries the weakest confidence of its inputs.

### The Key Insight

Resolution and validation are the same graph. The accounting identities define edges between elements. When resolving, you traverse edges to derive unknowns. When validating, you check that the edges hold. Same structure, two modes.

```
Nodes  = Elements       (what you extract)
Edges  = Invariants       (how they relate)
Mode 1 = Resolve          (fill unknowns from knowns)
Mode 2 = Validate         (verify all edges hold)
```

### Graph Structure

Decided: static tables of weighted edges in `xbrl::core`, the same for every plug-in. Each
statement module holds its part, as "Extension Model" describes.

- `Placed::placement()` gives each concept of a statement its placement. A placement is a top line
  or a child of one group with a weight of +1 or −1. A disclosure has none. Each statement module lists its
  groups: the parent, the start of a step, and whether the group is closed. "Roll-Up Tree" holds
  both.
- Resolution and validation share the table. Tier 3 derives the one unknown member of a closed
  group. Validation checks that each closed group adds up. The statement output type reads the
  same table for the layout and the other lines.
- The calculation tree of a plug-in stays a separate structure. It links taxonomy concepts, not
  standard concepts, and Tier 4 reads it.
- No trait for the graph. It has one implementation, and a plug-in adds no edges. `Concept` and
  `Placed` describe one concept, not the graph.
- `CanonicalElementKind` nests by statement, as "Extension Model" describes. The placement holds
  the parent and the weight, because a parent is a sum and not a container.
- The identity `Assets` = `LiabilitiesAndEquity` links two top lines. It stays a named
  check, `core/identity/balance-sheet@1`, next to the table.

---

## 4) Dedup and Chronology

### Dedup Rules

The as-is layer keeps every copy of every fact. The standardized layer applies two rules:

| Rule ID | Scope | Rule |
| ------- | ----- | ---- |
| `core/dedup/more-precise@1` | Facts of one filing with the same value key except `copy_rank`, whose values agree with rank 0 (see "Agreement of copies") | Take `copy_rank` 0 |
| `core/dedup/newest-filing@1` | One standard concept across filings: the same entity, standard concept, exact period end, length in quarters, unit, and dimensions, and the same exact start for a short duration (see "Durations Under 46 Days") | Take the value of the filing with the latest `filed`, then the latest `accepted` (a filing with `accepted` ranks above one without), then the highest filing ID. The filing ID gives a fixed order, not a time order. A weaker value can give way to an older filed total (see "Weaker Value of a Newer Filing"). `DepositsOutsideCash` and `InterestBearingDepositsInBanks` are one series (see "The deposits of a bank outside its cash") |

Agreement of copies:

- Every rank must agree with rank 0 within the precision of the less precise of the two. Only the
  pairs with rank 0 count, so the result does not depend on the order of the checks.
- Filers round a half away from zero or toward zero. So a value exactly half way between two rounded values agrees with both. For
  example, 227,450,000 agrees with 227,500,000 and with 227,400,000, if the rounded value has the decimals −5 ([ADR 0219](../docs/adr/0219-a-half-agrees-with-both-rounded-values.md)).
- If either copy has no `decimals`, as with `adapter::edgar` facts, the values agree only if they are
  equal.
- A rank is a copy of rank 0 only if both have the same exact start. A rank with another exact
  start is another fact, such as a 4-month stub next to a quarter. The rule does not compare it
  with rank 0 or with another rank, and gives it no candidate. It reports a `Conflict` only by the
  next rule. Rank 0 enters the series. If either rank is an instant, the ranks compare as copies
  ([ADR 0025](../docs/adr/0025-exact-start-splits-copies.md)).
- A rank with another exact start whose length lies nearer to its whole number of quarters than
  the length of rank 0 (`Period::distance_to_full_quarters`) is a `Conflict`, as for disagreeing
  copies. So a stub never enters the series in place of
  the quarter. A value key of 0 quarters is the exception: a rank with another exact start never
  conflicts by its length (see "Durations Under 46 Days"). The parsers rank by precision first, so a more precise stub can be rank 0.
- For `adapter::edgar` facts, rank 0 is the first copy in the JSON, not the most precise one.

The order of resolution and dedup, per entity and period. A period here is an exact period end
and a length in quarters, as in the value key:

1. `core/dedup/more-precise@1` on the as-is facts of each filing.
2. Tiers 1 and 2 on each filing: at most one candidate per standard concept, set of dimensions,
   and filing. Then the line sum on each filing (see "Line Sum").
3. `core/dedup/newest-filing@1` across filings, on the standard concept. A newer filing wins over
   the alias order, so a restatement under a renamed concept wins. "Weaker Value of a Newer Filing"
   gives the exception.
4. Tiers 3 and 4 on the values that remain, only on values without dimensions (see "Segment
   Values").
5. The segment sum, on the segment candidates (see "Segment Sum").

**Conflict.** If a copy disagrees with rank 0, the ranks are two or more facts with one exact
period.
`core/dedup/more-precise@1` keeps all ranks and returns a `Conflict` finding to chronology. The
finding names the as-is concept, and the standard concept if a plug-in maps it.

```text
Finding::Conflict {
    entity:            EntityId
    key:               FactKey                   // rank 0: filing, as-is concept, period end, quarters
    ranks:             Vec<u16>                  // the ranks that disagree with rank 0, ascending
    standard_concept:  Option<CanonicalElementKind>  // None if no plug-in maps the as-is concept
}
```

- If tiers 1 and 2 would pick the conflicting concept, that filing gives a blocked candidate for
  the standard concept. A conflict on a lower alias, on a concept no plug-in maps, or on a fact
  with dimensions that is no segment fact blocks nothing. A conflict on a segment fact blocks only the
  candidate of its own dimensions (see "Segment Values").
- Step 3 ranks a blocked candidate with the others. If it wins, the standard concept has no value
  for that entity and period. Step 3 does not fall back to an older filing, because the newer
  filing can hold the restatement. Step 4 derives no value for the blocked concept.
- If a newer filing has a candidate for the standard concept, that candidate wins, and the older
  conflict blocks nothing.

**Candidates.** Steps 1 and 2 give a `Candidate` per standard concept, period, and filing:
`core::dedup::more_precise`, then `core::alias::resolve_aliases`. A candidate holds the fields of
`StandardizedFact` without `restated`, plus its `FilingSource` and a value that is either reported
or blocked. A reported value keeps its `decimals`, so step 3 can tell a restatement from a repeated
comparative. Step 3 is `core::dedup::newest_filing`. It returns the facts and the series keys whose
newest candidate is blocked, so step 4 derives no value for a blocked concept.

Rules the code fixes where the table above leaves a choice:

- The order of filings is total: `filed`, then `accepted`, then the filing ID. A filing with an
  `accepted` time ranks above a filing of the same day without one. "Only if both have it" gives no
  total order: with three filings of one day, the comparison can run in a circle.
- A fact gets `restated` if an older candidate of its series reports a value that disagrees with it,
  by the rule of "Agreement of copies". A blocked older candidate sets nothing.
- In tiers 1 and 2, a fact counts only if it has a unit and a numeric value, and only if the
  registry routes its family to the plug-in of the alias list. A fact with dimensions gives a
  candidate only if it is a segment fact (see "Segment Values"). Every fact with dimensions still
  counts as an other part in the part rule, and its conflict still gives a `Finding::Conflict`. If two plug-ins map one standard concept, the plug-in of the first family in
  name order wins.
- If no concept of an alias list resolves, the part rule runs on its `PartAliases`. Of the parts
  that the filing reports, the first that no other part blocks wins, with `Synonym`. An other part
  in the same period and unit blocks a part. For a value without dimensions, it blocks in any
  dimension. For a segment value, "Resolution of a Segment Value" gives the rule. A value of zero
  does not block. A conflict does.
- If no alias and no part resolves, the line total runs on `ConceptAliases::line_total`, in the
  same period, unit, and set of dimensions. A line total with `BeforeAliases` runs before the alias
  list. If the line total gives no candidate, `ConceptAliases::parts_total` runs in the same way.
  If the filing reports a line of `blocking_lines`, a concept of `only_without`, or an own element of
  `own_payment_words`, the total gives no candidate. Otherwise
  the candidate holds the sum of the lines, with `Computed`. A conflict on a line blocks it. "Three
  Layers" gives every form.
- The candidate takes the scope that `ConceptAliases::scopes` names for the winning concept or
  part, or no scope. A candidate of the line total carries no scope. A definition of `us_gaap::mappings` names its scopes with `with_scopes`. Step 3
  copies the scope to the value.

Other cases:

- An amendment is filed later than its original, so `core/dedup/newest-filing@1` covers it.
- A point-in-time read "as of D" applies the same two rules to the filings known at D. It needs no
  third rule. `core::dedup::newest_filing_as_of` takes D as a time in UTC.
  A filing with an `accepted` time counts if it was accepted at or before D. A filing without one
  counts if it was filed before the date of D in UTC, because a filing of that date can still be in
  the future.
- The `frame` field exists only in the Company Facts API. No rule uses it.

### Restatement and Repeated Comparative

Both are the same fact in a later filing. The value tells them apart:

- **Repeated comparative:** the two values agree within the precision of the less precise copy.
  Example: `68000000` at `decimals = -6` and `68106000` at `decimals = 0` agree.
- **Restatement:** the two values differ beyond that precision.

The as-is layer keeps both in either case. The standardized layer takes the newest value. For a
restatement, it sets `restated`, and chronology reports it.

### Weaker Value of a Newer Filing

A newer filing can leave out a total and report only a part of it. Such a value is usually no
restatement. So `core/dedup/newest-filing@1` compares a weaker value with the newest filed total of the series.

A **confirmed value** comes first: a filed sum, or a value that the filed sum of its filing confirms. The calculation linkbase
of the filer proves it, so a newer confirmed value always wins. A newer value that is not confirmed, a filed total
included, gives way to it if its absolute value is lower, or if the two agree after rounding. Without a confirmed value, or if the newer
value is higher, this table decides:

| Weaker value | Mark | Gives way to the filed total |
| ------------ | ---- | ---------------------------- |
| Value with a scope, such as the debt with finance leases, the cost of the treasury shares, or the future policy benefits with the unpaid claims | `scope` | Always |
| Line total, except of `Revenue` and `ProvisionForCreditLosses` | The kind `total` of the rule | If its absolute value is lower. Always to a closing cash |
| Narrow part | The kind `narrow-part` of the rule | If its absolute value is lower. Always to a closing cash |
| Parts total | The kind `parts-total` of the rule | If its absolute value is lower, or if the two agree after rounding. It also gives way to an equal or higher line total or narrow part |
| None reported | The kind `none-reported` of the rule | Like the parts total. It also gives way to a parts total |

- A **filed total** is a value with none of these marks.
- A **narrow part** is an element that filers also report next to the total. The narrow parts are
  `CashAndDueFromBanks`, `Cash`, `PaymentsOfOrdinaryDividends`, `PaymentsOfDividendsCommonStock`,
  `InterestExpenseDebt`, `TreasuryStockValueAcquiredCostMethod`, and `OperatingLeaseLeaseIncome`. `PartAliases::narrow_parts` holds them.
- The domestic pretax income is no narrow part, although filers also report it next to the total. It
  counts only if the filing reports no foreign amount, so it is usually the whole.
- Every other part can replace a total. Filers use some of them as the new name of the total, such as
  `InterestExpenseNonoperating` and `RevenueFromContractWithCustomerExcludingAssessedTax`.
- A line total or a narrow part always gives way to the closing cash of a bank, `us-gaap/closing-balance/cash-and-equivalents@1`. The
  closing cash can prove that a line, such as the deposits in banks, is no cash.
- A line total or a narrow part above any other filed total wins, because a total cannot be lower than its
  part. PepsiCo files 500 million USD as its intangible assets of 2025, and the lines of the next
  filing give 15,066.
- The kept total has `restated` only if a filing before it reports another value.
- If the newest candidate is blocked, the series has no value, also for a narrow part.
- A line total of `Revenue` replaces the filed total, also if it is lower. The newest filing gives the
  revenue of two years by one method, so the growth usually compares two values of one
  kind.
- **Double count.** A value with the scope `IncludesUnpaidClaims` also holds the claims. If `UnpaidClaims`
  has a value other than zero at the same date, from any filing, `FuturePolicyBenefits` gets no value. The
  claims of a later filing also remove the combined line of an earlier one. The view as of a time reads
  only the filings known then. Inside one filing, the part rule is stricter: claims with a member or with
  a conflict also block the line.
- The rule covers only values without dimensions. No measurement shows its effect on segment values.
- A line total of `ProvisionForCreditLosses` also replaces the filed element. It comes before its alias,
  because the filed element can cover another amount.
- `core/period/q4-from-fy@2` reads the reports of a period with the same rule. It subtracts only two
  values that fit: both filed totals, both a narrow part or line total, both a parts total, or both confirmed
  values, whatever their kinds. Nine months with none reported fit every year. If the two do not fit, it takes
  the newest nine months that have a value of the line and fit the year. If there are none, it takes the newest year that fits the
  nine months. Without such a year, it derives nothing.

[ADR 0161](../docs/adr/0161-a-weaker-value-gives-way-to-a-filed-total.md) records why.

### Year With the Dates of a Quarter

An annual report can show the year with the dates of its last three months.
`core::year_as_quarter::without_years_as_quarters` drops such a quarter from the candidates before
`core::contradicted_total::without_contradicted_totals`
([ADR 0197](../docs/adr/0197-a-year-with-the-dates-of-a-quarter-gives-way.md)).

- **Test.** The quarter equals a value of the year that ends on the same day, and a filing reports the first nine months
  of that year. The nine months are larger than the rounding of the values can explain. The quarter lies nearer to each
  value of the year than to that value less the nine months.
- **Lines with one direction.** The amount of a line such as a revenue or a cost seldom falls in a year. If the year that
  equals the quarter is lower than the nine months, the year can be the wrong value, and the quarter stays.
- **Amounts per share.** The nine months must be more than a third of the quarter, and more than 1.5 cents. The count of
  shares changes in a year, so a correct quarter can equal the year if the nine months are small.
- **Same line.** All values have the same concept, unit, and dimensions.
- **Units.** The rule reads amounts of money and amounts per share. An average count of shares can be the same for the
  quarter and the year, so every count stays.
- **Replacement.** If another filing gives the quarter, that value counts. Otherwise `core/period/q4-from-fy@2` can derive
  an amount of money without dimensions. It needs a year and nine months with the same start. Any other quarter stays
  empty.
- **Values of a year** never change.

**Known limits.**

- A quarter stays if no filing reports the nine months. It also stays if no filing gives the year its own dates and
  "Year Filed Only as a Quarter" does not apply.
- If the year is wrong, the derived quarter can be wrong too.
- If the only filed year is wrong, the rule can drop a correct quarter. A line with one direction keeps it only if that
  year is lower than the nine months.

### Year Filed Only as a Quarter

A filing can give an amount of the year only the dates of the last three months. Then the year has no value.
`core::restored_year::with_restored_years` gives the amount the dates of the year. It runs before
`core::year_as_quarter::without_years_as_quarters`
([ADR 0202](../docs/adr/0202-a-year-filed-only-as-a-quarter.md)).

- **Proof.** Another amount of money of the same filing has the same amount with the dates of the quarter and with the
  dates of the year, and "Year With the Dates of a Quarter" proves its quarter wrong. That line gives the dates of the
  year.
- **Stop.** If an amount of money or an amount per share of the filing gives the quarter another number than the year,
  the rule changes nothing.
- **Lines.** The rule changes only amounts of money with one direction, such as a revenue or a cost. The amount must be
  larger than each value of its nine months. No filing gives the line a value of the year. A year that a conflict blocks
  counts as a value.
- **Provenance.** The amount keeps its rule. Its inputs name the filed fact with the dates of the quarter.
- **Fourth quarter.** `core/period/q4-from-fy@2` can then derive the quarter.

### Contradicted Total

A filer can put the element of a total on one line of it. `core::contradicted_total::without_contradicted_totals`
drops such a total from the candidates before `core/dedup/newest-filing@1`
([ADR 0179](../docs/adr/0179-a-contradicted-total-gives-way.md)).

- **Totals.** The rule tests each cost between `Revenue` and `PretaxIncome` that has parts, in the groups of the
  template of the period: `NoninterestExpense` of a bank and `BenefitsLossesAndExpenses` of an insurer.
- **Proven costs.** These are `Revenue` less `PretaxIncome` and less the other costs, such as
  `ProvisionForCreditLosses`. If `PretaxIncome` has no value, `NetIncome` plus `IncomeTaxExpense` takes its place, but
  only if `OperatingExpenses` equals the proven costs that follow. So a discontinued operation does not count as a cost.
- **Test.** A total is contradicted if its parts add up to more than the total, the proven costs are at least as high as
  the parts, and the total leaves out more than 10% of the proven costs.
- **Replacement.** The newest total that is left counts. If none is left, `OperatingExpenses` gives the total if it
  equals the proven costs within 0.1%. Otherwise the rule gives no total. For a bank,
  `core/roll-up/bank-pretax-income@1` can then derive it.
- **Correct totals below their parts** stay. A gain on market risk benefits lowers the total and the proven costs alike.
- **Values.** The total of a filing meets the values of that filing, so a restated year does not contradict the total of
  the original year. For each value that the filing lacks, such as the revenue, the newest value of all filings counts.
  Values with dimensions never count. If a conflict blocks one of the values, the rule keeps the total.

**Known limits.**

- If a filing lacks the revenue or the pretax income, a restated value of a later filing can contradict its correct
  total.
- The rule does not test a derived fourth quarter. If the rule corrects a year and the nine months stay wrong, the
  fourth quarter is wrong too.
- A part with a wrong element stays. State Auto Financial files its claims without those of its affiliates.

### Mislabeled Total

A filer can put the element of the other comprehensive income on the line of the comprehensive income.
`core::mislabeled_total::without_mislabeled_totals` drops such a value of `OtherComprehensiveIncome` from the candidates
after `core::contradicted_total::without_contradicted_totals`
([ADR 0210](../docs/adr/0210-a-mislabeled-comprehensive-income-gives-way.md)).

- **Test.** The value equals the comprehensive income or the net income within 0.1%, and no filing reports the net income
  plus the value as the comprehensive income of the period.
- **Second proof.** The comprehensive income is within 25% of the net income, or another filing gives an other comprehensive
  income that fits both. If neither holds, the comprehensive income can be the wrong value, and the value stays.
- **Replacement.** If another filing has a value that is left, it counts. Otherwise
  `core/roll-up/comprehensive-income@1` can derive it.
- **Doubtful values.** A value within 25% of the net income also goes if its sum fits no filing and one of these holds:
  - Another filing has a mislabeled total for the same period.
  - The value is the first nine months of a year with a mislabeled total. If no filing gives their comprehensive income,
    the fourth quarter then stays empty, because the year less a total is wrong.
- **Comprehensive income of a doubtful value.** If a filing gives one with another sign, or one that is not within 25% of
  any net income of the period, the value stays. That comprehensive income can hold an error.
- **Equal values whose sum fits** stay. An example is a net income of zero.
- **Values.** The value of a filing meets the net income and the comprehensive income of that filing. For each one that
  the filing lacks, the newest value of all filings counts. Values with dimensions never count. If a conflict blocks one
  of the values, the rule keeps the value.

**Known limits.**

- A value stays if no filing gives the comprehensive income, except the first nine months of a mislabeled year.
- If a filer puts the element of the comprehensive income on the line of the other comprehensive income, the rule can
  drop a correct value. This needs a value within 25% of the net income, and no filing with the correct total.
- Doubtful nine months go without a proof. If such a value is correct and no filing gives their comprehensive income, the
  figure is empty and not wrong. If a filing gives a wrong one near the net income, the roll-up derives a wrong value.

### Durations Under 46 Days

A **short duration** lasts 45 days or less from its exact start to its end. It has 0 quarters, the
same length as an instant. An example is June alone in the fixture 10-Q `0001628280-26-068246`. The
standardized layer keeps a short duration and adds no finding
([ADR 0064](../docs/adr/0064-durations-under-46-days.md)). The rules below stop a short
duration from replacing an instant, a quarter, or another short duration:

| Rule | A short duration |
| ---- | ---------------- |
| Series key | Holds the exact start. The key of an instant or of a duration of 1 quarter or more holds no start |
| `core/dedup/more-precise@1` | A rank with another exact start is another fact with no candidate, and never a `Conflict` by its length. Rank 0 enters the series |
| Chronology | Fills only an expected period of 0 quarters, such as a `10-KT` within 45 days of the previous fiscal year end. It fills no expected quarter or fiscal year. A blocked short key gives the reason `Conflict` only to a gap of 0 quarters |
| Required check | Fills the period of report only of a `10-KT` within 45 days of the previous fiscal year end. A blocked short key gives the reason `Conflict` only to such a period |
| `core/period/q4-from-fy@2` | Reads only 4 and 3 quarters, so it never reads a short duration |
| Closed groups and the roll-up check | Keep their slots on the end and the length in quarters. A slot keeps every value of a concept. If a group holds two values of one concept, or two members, with different starts, it gives `MixedStarts`, no derived value, and no other check. The blocked balances are the blocked keys without a start |

- A duration of 1 quarter or more has a series key without the start, so a 52-53 week quarter of
  two filings stays one series.
- The value key holds no start. A valid filing cannot report one element as both an instant and a
  duration, so the value key of a short duration never meets an instant of a valid filing.
- Silver keys a row of `standardized_facts` of a short duration on `period_start` too
  ([`silver_layer.md`](../sec/design/pipeline/silver_layer.md), "`standardized_facts`").

### Gap Check

The gap check runs on the standardized series of one entity and one concept. It reports findings.
It never fails. Chronology reads only values without dimensions (see "Segment Values").

- **Expected periods** come from the forms the entity files. A 10-Q filer expects Q1, Q2, Q3, and
  FY. A filer of only 10-K, 20-F, or 40-F expects FY.
- **A gap** is an expected period with no value, between the first and the last period of the
  series. The time before the first period and after the last period is never a gap. So an IPO or a
  delisting makes no gap.
- **A change of fiscal year** shows as a new fiscal year end in `Filing`. A gap or a short period
  next to it gets the reason `FiscalYearChange`.
- **A finding** has a kind (`Gap`, `Overlap`, `MissingReport`, `Restatement`, `Conflict`,
  `SuspiciousPeriod`, `RollUpMismatch`, `NegativeOther`, `MixedStarts`, `MixedScopes`,
  `RollForwardMismatch`, `SumMismatch`, `MissingRequired`, `ProductTotal`), the entity, the concept or concepts (see
  "Conflict"), the periods, and a reason if one is known. A finding is not an error type.
- **Report:** chronology returns its own `Gap`, `Overlap`, `MissingReport` (see "Missing Report
  Check"), `Restatement`, and `SuspiciousPeriod` findings next to the
  series, together with the `Conflict` findings of `core/dedup/more-precise@1`. Chronology derives
  `Restatement` from the `restated` flag of `StandardizedFact`.
- **A blocked period** (see "Conflict") has no value, so it is a gap with the reason `Conflict`.
  A blocked period after the last value is no gap. Only its `Conflict` finding reports it.
  `Conflict` wins over `FiscalYearChange` as the reason.

`core::chronology::check_chronology` fixes these rules where the list above leaves a choice:

- **Timeline.** One entity, standard concept, unit, and dimensions. `DepositsOutsideCash` and `InterestBearingDepositsInBanks` are one
  timeline, because the deposits of a bank can change sides. A gap of it names `InterestBearingDepositsInBanks`. Values of every length belong
  to it. A value of any length fills an expected period if its end lies within 7 days of the
  expected end. A short duration is the exception: it fills only an expected period of 0
  quarters (see "Durations Under 46 Days"). A 52-53 week year ends up to 6 days away from the end of its month.
- **Forms.** The form counts without its `/A` suffix. `10-Q` and `10-QT` make a quarterly filer.
  `10-K`, `10-KT`, `20-F`, and `40-F` are annual reports. A `T` form reports a transition period.
  An entity with neither expects no period.
- **Expected ends.** The period of report of each annual report is a fiscal year end. Between two
  fiscal year ends, the check steps back from the later end while the step lies more than 7 days
  after the earlier end. The step is 3 months if the annual report for the later end is a `10-K` or
  `10-KT` and the entity filed a quarterly report before that end, otherwise 12 months. So an issuer
  that moves from 20-F to 10-K and 10-Q expects quarters only from the year of its first quarterly
  report on. A 10-Q filer that skips the 10-Q filings of a whole year still expects its quarters. A
  filer that moves to 20-F or 40-F expects only fiscal years again. After the last fiscal year end,
  the check steps forward up to the latest period of report. The step is 3 months if the last annual
  report is a `10-K` or `10-KT` and the entity filed any quarterly report, otherwise 12 months.
  Before the first fiscal year end, only the quarterly reports give expected ends. The period of
  report of a quarterly report replaces an expected end within 7 days of it. The fiscal period
  that the report names replaces the computed one. So a filing that never came still leaves an
  expected period. Without an end within 7 days, a report with the fiscal period `Q1`, `Q2`, or
  `Q3` replaces the computed end of that fiscal period, as "Fiscal period of a quarterly report"
  in "Missing Report Check" says. So a filer with 12, 12, 12, and 16-week quarters gets no gap at
  a computed end that its report misses by more than 7 days
  ([ADR 0067](../docs/adr/0067-missing-report-finding.md)). If no such end is free, the report adds
  an end of its own. The reports with an end within 7 days go first, then the others in the order
  of their periods of report. The search uses the expected fiscal year ends, so a fiscal year
  without an annual report still bounds it.
- **Length.** `Finding::Gap` names the length of the expected period in `quarters`, as in the
  value key. A Q4 value and a fiscal year value share `period_end`, so the length is part of the
  key.
  - A step of 3 months gives 1 quarter, a step of 12 months 4 quarters.
  - A quarterly report gives 1 quarter, a `10-QT` included.
  - A fiscal year end gives 4 quarters, except at a `10-KT`.
  - A `10-KT` reports a transition period, which is shorter than a year. Its length runs from the
    previous fiscal year end, rounded as `Duration::from_dates` rounds, and is limited to 4
    quarters. So a `10-KT` within 45 days of the previous fiscal year end gives 0 quarters, as its
    value key does. A `10-KT` more than a year after the previous fiscal year end gives 4
    quarters, because a fiscal year report between them is missing. A `10-KT` with no previous
    fiscal year end gives 4 quarters.
  - If no value of the timeline is a duration, as on a balance sheet, the gap has 0 quarters.
- **Same periods for every timeline.** Every timeline of an entity expects the same periods. So a
  concept that a 10-Q filer reports only in its 10-K gets a gap for each quarter. This follows
  "A 10-Q filer expects Q1, Q2, Q3, and FY" above. Two cadences of the trait `Timed` are
  the exceptions. A timeline with `FiscalYearEnd` expects only the fiscal year ends (see "Debt
  Maturities"). A timeline with `WhenFiled` expects no period (see "Share Counts as Filed").
- **Fiscal year change.** The filings count in the order they were filed, because a filing
  states its fiscal year end as of its filing date. An amendment does not count, because it can
  state the end of the year it amends. The text `0930` of the Notes data set and
  `--09-30` of an instance document give the same end. Two ends more than 7 days apart around the
  year are a change. A gap in the 12 months after the latest period of report under the old end
  gets the reason `FiscalYearChange`. A short period gets no finding: no finding kind exists for it.
- **Overlap.** Two values of one timeline and the same length overlap if their ends lie closer
  than that length less 7 days. An instant has no length, so it never overlaps.
- **Order.** The gaps and overlaps of each timeline, then the missing reports (see "Missing Report
  Check"), then the restatements, then the suspicious
  periods (see "Suspicious Periods"), then the findings of dedup in the order the caller gives
  them.

### Missing Report Check

The gap check reads values, so a later report that repeats a year as a comparative hides a missing
report. The missing report check reads the filings. It runs in `check_chronology` on the expected
ends of "Gap Check". It reports findings and never fails.
[ADR 0067](../docs/adr/0067-missing-report-finding.md) records the decisions.

```text
Finding::MissingReport {
    entity:         EntityId
    period_end:     Date                          // the expected end
    fiscal_period:  FiscalPeriod                  // FY for an annual report, Q1 to Q3 for a quarterly report
    reason:         Option<MissingReportReason>   // FiscalYearChange, or None
}
```

- **Entities.** The check runs for each entity of the filings, also for an entity with no value.
  It reads every expected end of the calendar. The cadence of a concept does not apply.
- **Covered.** A periodic report covers an expected end if its period of report lies within 7
  days of the end. The form counts without its `/A` suffix.

  | Form | Covers |
  | ---- | ------ |
  | `10-K`, `10-KT`, `20-F`, `40-F` | Any expected end |
  | `10-QT` | Any expected end |
  | `10-Q` | The end of `Q1`, `Q2`, or `Q3`. Never a fiscal year end |

- **Fiscal period of a quarterly report.** A quarterly report with the fiscal period `Q1`, `Q2`, or
  `Q3` and no expected end within 7 days takes the computed end of that fiscal period. The computed
  end must lie after the previous fiscal year end of the calendar and no later than the next one.
  Without a next fiscal year end, the latest period of report is the limit. The report then covers
  the end, and the gap check reads the period of report as the end. If another quarterly report
  already covers that computed end, or the report has no fiscal period, the report adds an end of
  its own, as "Expected ends" in "Gap Check" says.
- **Finding.** Each expected end that no report covers gives one `MissingReport`. `fiscal_period`
  is `FY` at a fiscal year end, else the fiscal period of the end.
- **Range.** The calendar ends at the latest period of report of any filing. The check reads its
  ends only up to 7 days after the latest periodic report, because an `8-K` or `6-K` can follow a
  period whose report is still due. Before the first fiscal year end, the calendar holds only the
  periods of report of quarterly reports. So a report due before the first periodic report or after
  the latest one gives no finding.
- **Reason.** `FiscalYearChange` if the end lies in the 12 months after the latest period of report
  under the old fiscal year end, as for a `Gap`. Otherwise no reason.
- **Order.** After the gaps and overlaps, before the restatements: the entities in the order of
  their IDs, then the ends in date order.

Filers whose form or fiscal year changes:

| Case | Expected reports |
| ---- | ---------------- |
| Fiscal year change with a `10-KT` | The `10-KT` is an annual report, so its period of report is a fiscal year end and is covered |
| Fiscal year change with a `10-QT` | The `10-QT` covers the expected end at its period of report, a fiscal year end included |
| Fiscal year change without a transition report | The calendar steps back from the new fiscal year end. An end with no report gets a finding with the reason `FiscalYearChange` |
| `10-KT` within 45 days of the previous fiscal year end | A fiscal year end of 0 quarters, covered by the `10-KT` |
| Move from 20-F to 10-K | A fiscal year end for each year. A quarter end only in a year that closes with a `10-K` or `10-KT` after the first quarterly report |
| Move from 10-K to 20-F or 40-F | A fiscal year end for each year again |

Silver stores each finding as one row of `findings`: `kind` `MissingReport`, empty `concepts`, one
entry in `periods` with the end, `quarters` 0, and a null `period_start`. `subject` holds the fiscal
period, `reason` holds `FiscalYearChange` or null, and `filing_id` is null.

Expected results on the Supermicro 10-Ks of the fixture set:

| Filings | `MissingReport` findings | `Gap` findings |
| ------- | ------------------------ | -------------- |
| FY2017 `0001375365-19-000039` alone | None | None |
| FY2017 and FY2019 `0001375365-19-000079` | One: 2018-06-30, `FY`, no reason | None, as A7 asserts |

Both 10-Ks state the fiscal year end `0630`, so the finding has no reason. The fixture set holds no
10-Q of Supermicro, so the calendar steps 12 months. With all filings of Supermicro, the calendar
steps 3 months and the check also reports 2017-09-30 `Q1`, 2017-12-30 `Q2`, and 2018-03-30 `Q3`.

### Suspicious Periods

Some Notes periods are typos of the filer. For example, a 10-Q of 2024 reports revenue for 3,603
quarters that end on 2923-06-30. The filer meant 2023-06-30. The as-is layer keeps every value as
filed. The series step flags the value with `Finding::SuspiciousPeriod` and keeps its period as
filed. `core::suspicious_period::suspicious_periods` runs inside `check_chronology`.

```text
Finding::SuspiciousPeriod {
    entity:            EntityId
    key:               FactKey            // the first input: filing, as-is concept, period end, quarters
    standard_concept:  CanonicalElementKind
    signals:           Vec<PeriodSignal>  // StartBeforeEarliestYear, EndFarFromReport, OneYearShift
    confirmed_by:      Option<FilingId>   // the newest other filing with the same value, or None
}
```

**Signals.** A value that hits a signal gets one finding. The finding names every signal the value
hits, so an instant before 1900 names both. A value whose period differs from the period of its
first input, such as a Q4 of `core/period/q4-from-fy@2`, gets no finding. The finding on the
input names the typo.

| Signal | Rule |
| ------ | ---- |
| `StartBeforeEarliestYear` | The period starts before 1900. For an instant, the date counts |
| `EndFarFromReport` | The end lies more than 100 years before or after the period of report of the filing of the value |
| `OneYearShift` | See "One-Year Shift in One Filing". This signal has its own rule of confirmation |

**Confirmation.** For `StartBeforeEarliestYear` and `EndFarFromReport`, another value confirms a
flagged value if it meets each condition:

- It has the same entity, concept, unit, dimensions, and value.
- It hits no signal.
- It ends on the same month and day as the flagged value, in a year at most 3 from the year of the
  period of report of the flagged filing.
- It comes from another filing.

The limit of 3 years keeps a common value, such as 0, of another year from confirming by chance.
Every confirmation in the measurement ends within 2 years. A typo in a comparative has its
original in an earlier filing. A typo in a new value has its comparative in a later filing. So
both directions count. If several filings confirm, the finding names the newest, in the order of
`core/dedup/newest-filing@1`.

#### Measurement

The thresholds come from a measurement over 24 Notes files, `2023q1` to `2025q3` and `2025_10`
to `2026_10`. It counts rows of copy rank 0 in filings of 2023-10-01 to 2026-10-30, so every hit
has 9 months of earlier filings that can confirm it. The window holds 305,793 filings of 10,211
entities. A confirmation uses
the rule above on the as-is rows of every concept, not only standard concepts.

| Signal candidate | Rows | Filings | Entities | Confirmed |
| ---------------- | ---- | ------- | -------- | --------- |
| Start or instant before 1900 | 22 | 18 | 11 | 4 |
| End more than 100 years after the period of report | 28 | 10 | 7 | 21 (11 by a later filing, 18 by an earlier one, 8 by both) |
| End 10 to 100 years after the period of report | 365 | 203 | 61 | 15 |
| End 10 to 100 years before the period of report | 42,681 | 10,977 | 2,316 | 2,157 |

- **Before 1900.** Every hit is a typo, such as `0205` for `2025`, except 7 rows of one filer that
  tag the area of a property on 1870-12-31.
- **More than 100 years away.** 21 of 28 hits are confirmed. The `qtrs` of 4,007 in `2024q1`
  belongs here: its end is 3024-07-31, and its start of 2022 is plausible. Ends 10 to 100 years
  ahead are mostly real, such as debt terms, carbon prices, and health cost trend rates. Their 15
  confirmations are equal values by chance, such as a gas price of 3.0. So the limit is 100 years.
  No end in this window lies more than 100 years back and after 1899.
- **Comparatives.** Of the 25 confirmed hits of the first two signals, 15 are comparatives whose
  original came first, and 10 are new values that a later comparative repeats.

#### Start Before the First Filing

The check has no signal for a period that starts before the first filing of the entity
([ADR 0069](../docs/adr/0069-no-signal-for-a-start-before-the-first-filing.md)). A typo of a few
years in the start year gets no finding. The ADR holds the measurement of each bound.

#### One-Year Shift in One Filing

A typo of one year in a start or an end of a value of 1 to 3 quarters can make a value of 5 to 7
quarters. For example, a 10-Q for
the first quarter of 2026 reports net income for 2025-01-01 to 2026-03-31, next to the quarter of
2026. The filer meant the comparative quarter of 2025. A third signal, `OneYearShift`, finds such a
value from the values of its own filing
([ADR 0072](../docs/adr/0072-signal-for-a-one-year-shift-in-one-filing.md)).

Terms of the rule:

- The two **moved periods** of a value from S to E are S + 1 year to E, and S to E − 1 year. A
  date matches a date of a moved period within 7 days, so a 52-53 week year matches.
- A **sibling** is a value of the same filing with the same concept, unit, and dimensions. A
  sibling that a conflict blocks shows that the filing reports its period, but has no value.
- A value is **tiled** if it is the sum of two siblings: one starts at S, the other ends at E, and
  the first ends where the second starts, within 7 days.

A value without dimensions hits `OneYearShift` if it lasts 5 to 7 quarters and one of these holds:

- Its filing has a sibling for exactly one of its two moved periods, and the value is not tiled.
- Its filing has a sibling with the same value for one of its two moved periods.

The signal reads the candidates of the entity, not the series. The series holds one value per series
key from the newest filing, so a sibling of the flagged filing can be missing there.

**Confirmation of `OneYearShift`.** Another value confirms the flagged value if it meets each
condition:

- It has the same entity, concept, unit, dimensions, and value.
- Its period matches a moved period of the flagged value.
- It hits no signal.
- It comes from another filing.

The moved period fixes the start and the end, so this rule needs no limit of years. A value that
also hits `StartBeforeEarliestYear` or `EndFarFromReport` keeps the rule of "Confirmation" above.
If several filings confirm, the finding names the newest, in the order of
`core/dedup/newest-filing@1`.

#### Cases Next to the Signals

The measurement also counted four cases that the signals do not catch. Each has a ticket.

| Case | Count | Decision |
| ---- | ----- | -------- |
| Short fiscal year: 320 to 349 days, USD, no dimensions, with a 9-month value of the same filer and concept that ends 46 to 136 days earlier | 95 years of 93 entities | The identity gives no right fourth quarter for a short year. The rule `core/period/q4-from-fy@2` skips it ("Period identities" in "Three Layers") |
| Transition reports and fiscal year changes | 41 `10-KT` and 6 `10-QT` filings, 276 changes of `fye` of 184 entities | The guard above reads the day count of the year, so it needs none of these filings |
| Duration under 46 days, which rounds to 0 quarters like an instant | 595,875 rows in 52,253 filings of 7,517 entities, 1.4% of all durations | Keep the value with no finding, and key its series on the exact start ("Durations Under 46 Days") |
| Copies of one value key whose lengths differ by at least 0.1 quarters and whose values disagree, such as a 4-month stub and a quarter | 3,291 keys in 510 filings of 311 entities | The exact start splits them into two facts ("Dedup Rules", "Agreement of copies") |

Notes `durp` is `qtrs` less the true length in quarters, where a quarter is 91.25 days. June
alone, 29 days from its start to its end, has `qtrs` 0 and `durp` −0.32. The description of the
SEC gives the opposite sign.

---

## 4a) Transform Integration

The `xbrl` crate holds the types and the rules. The transform runs them as states of the state
machine. This section gives the proposed shape and lists what the transform design must decide.
[`transform_per_filing.md`](../sec/design/pipeline/transform_per_filing.md) holds that design.

### Proposed Shape

```mermaid
flowchart LR
  NF[Notes file] --> SP[Split by filing] --> PN[Parse Notes filing]
  IX[Instance document] --> PI[Parse instance filing]
  PN -- "try_from(): AsIsFact, Filing" --> SF[Standardize filing]
  PI -- "try_from(): AsIsFact, Filing" --> SF
  PN --> AS[(Silver: as-is)]
  PI --> AS
  SF -- "candidates, blocked ones included, Conflict findings" --> CS[(Silver: candidates)]
  CS --> SE[Standardize series]
  AS -- "Filing: forms, fiscal year end" --> SE
  SE --> ST[(Silver: standardized, findings)]
```

- **One state per step, one filing per run.** A parse state outputs `Vec<AsIsFact>` and one
  `Filing`. It calls `adapter::edgar::instance` on one instance document, or
  `adapter::edgar::notes` on the rows of one filing that a split step cut from a Notes file. The standardize state takes the parse output as its
  input.
- **The transition only moves data.** `TryFrom<ParseNotesFiling> for StandardizeFiling` hands over
  the parse output, as the existing transitions of the `sec` crate do. It fails only if the parse
  state has no output. Parsing and resolution run in `compute_output_data` of their state, because
  they can fail and they return findings.
- **As-is is an output of its own.** The parse output goes to the as-is layer, and the
  standardize state takes the same output. A replay of a rule runs the parse again from the raw
  store.
- **The registry comes in through the context.** The context of the standardize state holds the
  registry. The state does not name a taxonomy, and a test can pass a fake registry. The
  transform design picks the lifetime.

The order of "Dedup Rules" splits the work at the filing boundary:

| Steps | Needs | Runs in |
| ----- | ----- | ------- |
| The facts of the filer in a combined report (see "Coregistrants"), 1. `core/dedup/more-precise@1`, 2. tiers 1 and 2 | One filing | The standardize filing state |
| 3. `core/dedup/newest-filing@1`, 4. tiers 3 and 4, chronology | Every filing of one entity | A series step over the stored candidates |

So the standardize filing state outputs candidates, not final standardized facts.

### Decisions for the Transform Design

Parsers. The transform owns the split of a Notes file and the choice of the main instance. The
tickets of `adapter::edgar::notes` and `adapter::edgar::instance` decide the units, the value-key
rules, the drop of equal rows, and the copy ranks. The transform design decides the run unit of the standardize filing state. The
ticket of the instance parser adds the cross-source test.

- How the split step cuts a Notes file into filings, and how it streams a file larger than the
  memory of one task. [`transform_per_filing.md`](../sec/design/pipeline/transform_per_filing.md),
  "The Split", sets it.
- How the transform picks the main instance of a filing and skips the filing-fee exhibit. Extract
  picks it, see [`transform_per_filing.md`](../sec/design/pipeline/transform_per_filing.md), "The
  Filing Day Reader".
- How each parser fills the value key: the exact end from `ddate` and `datp`, the copy rank from
  `iprx` or the SEC order, dimension pairs without prefixes, and the legal entity axis from `coreg`.
- How the Notes parser restores `/shares` on per-share units and drops rows that are equal in value,
  in `decimals`, and in every key field except `copy_rank`, before it numbers the copies, such as the rows that the filing-fee exhibit repeats.
- How each parser numbers the copies of one key. The parser assigns `copy_rank` itself, in the
  `iprx` order where Notes gives it. If two rows still share a key and differ in value, for
  example after the parser strips dimension prefixes, the second row gets the next free rank. So
  the key stays unique, and `core/dedup/more-precise@1` compares the rows.
- Whether the standardize filing state runs once per filing or once per source. A read takes one
  source per filing, the instance over Notes ([`silver_layer.md`](../sec/design/pipeline/silver_layer.md), "Current Facts"). The same rule picks one
  `candidates` unit per filing, so step 3 needs no tie-break inside one `FilingId`.
  [ADR 0043](../docs/adr/0043-standardize-filing-once-per-source.md) runs it once per source.
- A test that runs both parsers on filings in both sources and compares their as-is facts.
  `xbrl/tests/it/parser_comparison.rs` runs them on one 10-Q. Both give the same value keys, and the
  same content after the Notes losses that the test lists. The fixture set in
  `xbrl/src/tests/fixtures/data/` holds both sources of five more filings, and the Notes rows of
  105 filings of 33 companies. `manifest.tsv` lists them, and `xbrl/tests/it/fixture_set.rs` parses
  each Notes filing ([ADR 0039](../docs/adr/0039-gzip-fixture-set.md)).

The parsers take seven rules from the segment findings of 2026-10-18. The rules make a Notes row
equal to an instance fact. The as-is layer keeps every value and leaves dedup to the standardized
layer, so some rules change:

| # | Rule in the findings | In the as-is row |
| - | -------------------- | ---------------- |
| 1 | Shorten axis and member names the way the SEC does | `dimensions` holds the pairs without prefixes, as above |
| 2 | Keep a typed member as written | `dimensions` keeps the content of the typed member |
| 3 | Notes drops `/shares` from a per-share unit | The Notes parser restores `/shares`. `unit` holds the full unit |
| 4 | The exact end date is `ddate` minus `datp` days | `period` holds the exact end, and the exact start of a duration |
| 5 | A fact reported twice is two rows, keep the higher `dcml` | Both rows stay. The parser numbers them in `copy_rank`, in the `iprx` order. `decimals` holds `dcml`, and 32767 becomes `Infinite` |
| 6 | Skip a nil fact | A nil fact stays, as `FactValue::Nil` |
| 7 | Drop a value with a `coreg`. Keep a value only if every axis is on the list | Every value stays. `coreg` becomes the legal entity axis in `dimensions`. The list of segment axes is a read rule |

Where each field of `AsIsFact` comes from:

| Field | Notes data set | Instance path |
| ----- | -------------- | ------------ |
| `filing` | `sub.adsh` | The accession number of the filing |
| `entity` | `sub.cik` | The entity identifier of the context |
| `concept` | `tag` with the namespace of `version`, from `num` or `txt` | The element name |
| `taxonomy_version` | `num.version` or `txt.version` | The registry split of the namespace URI. The extension is the namespace whose URI ends with the date of the schema file, as in `fdxf-20260930.xsd`, or else the one whose prefix names the file |
| `period` | The end is `ddate` minus `datp`. The start is the end minus `round((qtrs − durp) × 91.25)` days, and the length in quarters follows from the start and the end. `qtrs` 0 is an instant only if `durp` is 0, so a duration whose start equals its end becomes an instant | The period of the context |
| `unit` | `num.uom`, with `/shares` restored if `tag.datatype` is `perShare`. `None` for a `txt` row | The unit of the fact |
| `dimensions` | `dim.segments` through `dimh`, and `coreg`. A lowercase prefix before a capitalized name is stripped. A typed member such as `abc:Def` loses its prefix too. A row with `segt` 1 is cut and gives a finding | The members of the context, without prefixes. An explicit axis loses a leading `Statement` and a trailing `Axis`, and its member loses a trailing `Member` or `Domain`. A typed axis loses only a trailing `Axis`. A typed member keeps its content, and loses a prefix by the Notes rule |
| `member_families` | The `tag` row of each member: a row of the filing gives the filing ID, a standard row the family of its `version`. A member without a `tag` row has no family | The prefix of each explicit member, resolved to its namespace and split as the namespace of a concept. The extension namespace gives the filing ID. A typed member has no family ([ADR 0129](../docs/adr/0129-member-family-next-to-each-dimension.md)) |
| `value` | `num.value` or `txt.value`. An empty `num.value` is nil. An empty `txt.value` is nil only if `txt.srclen` is 0, else an empty text. The parser drops `txt.lang`, which is not part of the key of `txt`. Every `txt` row of `2026_10` is `en-US` | The content of the fact, or `xsi:nil` |
| `decimals` | `num.dcml`. 32767 is `Infinite`. -32768, which only nil rows carry, is `None`. `None` for a `txt` row | The `decimals` attribute |
| `copy_rank` | Assigned by the parser in the order of `iprx`, over the `num` and `txt` rows | Assigned by the parser in the SEC order of `iprx`: higher `decimals` first, then the length nearer a full quarter, then document order. The facts of one key share one exact end, so the distance to a month end never decides |
| `footnotes` | `num.footnote` or `txt.footnote` | The footnote links, with the text of each footnote and its whitespace collapsed |
| `filed`, `accepted` | `sub.filed`, `sub.accepted` in the time of New York, converted to UTC | The filed date of the daily index. `accepted` is empty |

The instance parser reads the dimension rule and the extension rule from data, not from a
standard:

- The readme of the Notes data set says that `dim.segments` drops a leading `Statement`, a trailing
  `Axis`, and a trailing `Member` or `Domain`. The data of `2026_10_notes.zip` shows that a typed
  axis keeps `Statement`: `StatementOfIncomeLocationBalance` and
  `StatementOfFinancialPositionLocationBalance` are typed, and explicit axes such as
  `StatementBusinessSegmentsAxis` become `BusinessSegments`.
- An instance names its schema file, but not the namespace that the schema defines. The SEC names
  the schema file `<prefix>-<date>.xsd`. The parser takes the one namespace whose URI ends with that
  date as the extension, because some filers use another prefix
  ([ADR 0178](../docs/adr/0178-namespace-of-the-filer-by-the-date-of-its-schema-file.md)). If no URI or more than one ends with that
  date, the parser takes the namespace whose prefix names the file. A filing without a match
  gives its extension facts an undeclared family and a finding.

The instance parser maps the cover facts in the `dei` namespace into the `Filing`:
`dei:DocumentType` gives the form and, through its context, the entity. `dei:AmendmentFlag`,
`dei:DocumentPeriodEndDate`, `dei:DocumentFiscalYearFocus`, `dei:DocumentFiscalPeriodFocus`,
`dei:EntityRegistrantName`, `dei:CurrentFiscalYearEndDate`, `dei:TradingSymbol`, and
`dei:SecurityExchangeName` give the rest. A cover fact other than `dei:DocumentType` with empty
text, such as a nil fact, gives no value, as an empty Notes field does. The instance has no industry
code. Its period of report
is the exact date, where Notes `sub.period` is the month end.

States and errors, set in [`transform_per_filing.md`](../sec/design/pipeline/transform_per_filing.md),
"The Filing Machine":

- The names of the states, their inputs, outputs, and contexts, and the super-state around them.
- The error types of each state, in the format of `AGENTS.md`, "Error Display Format".
- Where the ingestion provenance joins each as-is fact.
- The state that loads as-is facts from silver for a replay. The MVP has none: a replay parses
  again.

Series step:

- Whether the series step runs as a state per entity or as a batch over silver.
- Which filings trigger a new run of the series step for an entity.
- The storage in the diagram is a proposal. The
  [silver layer design](../sec/design/pipeline/silver_layer.md) fixes the datasets, including
  where the `Conflict`, `Gap`, `Overlap`, `Restatement`, and `SuspiciousPeriod` findings live.

---

## 5) Validation

Data quality checks to validate that parsed data makes sense.

Three levels, applied in order of strictness:

1. **Completeness** — Does each periodic report have a value of each required standard concept?
   See "Completeness Check".
2. **Consistency** — Do the accounting identities hold? A structural violation (e.g., `Assets != Liabilities + Equity`).
3. **Precision** — Do sub-items sum exactly to their reported parent totals? A rounding or classification issue.

Specific checks include:
- Balance Sheet Identity holds (`Assets == LiabilitiesAndEquity`)
- Each closed group of the roll-up tree adds up, and no other line of a breakdown falls below zero
  (see "Roll-Up Tree", "Checks the Tree Gives")
- The debt maturity ladder adds up to the total long-term debt within ±5% (see "Debt Maturities")
- Sign checks (Assets > 0, Liabilities > 0, Revenue > 0 for non-loss companies)
- Cross-statement consistency (Net Income in IS == Net Income in CF reconciliation)
- Rules inspired by DQC Rules (https://github.com/DataQualityCommittee/dqc_us_rules)

### Completeness Check

`core::required_check::check_required` runs in `standardize_series`, after Tier 3. It reports and
never fails. The shape of its finding follows
[ADR 0050](../docs/adr/0050-missing-required-finding.md).

- **Required concepts** are the concepts with the flag `required` (see "Alias Lists After the
  Tree"), then those of the template of the filing (see "Industry Templates"). The caller passes the
  first ones and the template assignments to `standardize_series`.
- **Filings.** The check covers each annual report (`10-K`, `10-KT`, `20-F`, `40-F`) and quarterly
  report (`10-Q`, `10-QT`) that is no amendment and has a period of report.
- **Filled.** A value without dimensions of the concept fills the period of report if its end lies
  within 7 days of it. A value of any length fills it, except a short duration (see "Durations
  Under 46 Days"). A value of the series counts, from any
  filing, and so does a value of Tier 3, of `core/period/q4-from-fy@2`, or of the segment sum.
- **Finding.** Each required concept that no value fills gives one `MissingRequired` finding with
  the entity, the filing, the concept, and the period of report.
- **Reason.** `Conflict` if dedup blocks a value of the concept at the period of report.
  Otherwise `Untagged` if the filing has no candidate of the concept without dimensions, for any
  period: no concept of the alias list or the parts. Otherwise no reason.
- **Order.** The findings follow the order of the filings, then the order of the required
  concepts. `standardize_series` puts them after the sum checks and before chronology.

### Precision Threshold

For values computed by the resolution engine (Tiers 3 and 4), precision must be exactly 100% — our math must be exact.

When cross-checking a company's own reported values (e.g., their reported `Assets` vs the sum of their reported `AssetsCurrent + AssetsNoncurrent`), allow a small tolerance. Companies report in thousands or millions, introducing ±1 rounding differences. Threshold: ±0.1% of the largest absolute value in the group of the check, as "Roll-Up Tree", "Checks the Tree Gives", explains. The debt maturity ladder uses ±5%, because its parts hold principal and its total holds the carrying amount ([ADR 0028](../docs/adr/0028-debt-maturity-check-tolerance.md)).

Rule: **our math must be exact, their math gets a tolerance.**

---

## 6) Error Handling

Uses `thiserror` with `#[error("...")]`. Follows the same conventions as the `sec` crate:
- `[BracketedName]` prefix on every printed segment
- `Caused by:` chains to an inner error, with no quotes around it. `InvalidDataPointValue` uses it.
- `Reason:` for leaf errors with free-form descriptions (quoted)
- No periods between segments — commas separate description from `Caused by:` / `Reason:`
- A layer prints a segment only if it adds a fact: an action, an object, a cause, or an ID. `ErrorKind::Xbrl`, `XbrlErrorKind::FailedParsing`, and `XbrlErrorKind::FailedValidation` add none, so they pass through with `#[error(transparent)]`. The leaf names the failure. To tell parsing from validation, match on the variant.

### Error Hierarchy

```
ErrorKind
  ::Xbrl(XbrlErrorKind)
    ::FailedParsing(ParseErrorKind)
      ::InvalidJson { reason: String }
      ::UnexpectedJsonSchema { reason: String }
      ::MissingTopLevelKey { key: String }
      ::InvalidDataPoint { concept: String, reason: String }
      ::InvalidDataPointValue { concept: String, source: InvalidValue }
      ::InvalidSubmissionRow { adsh: String, source: InvalidValue }
      ::InvalidCalculationFile { filing: FilingId, reason: String }
    ::FailedValidation(ValidationErrorKind)
      ::IncompleteData { missing_elements: Vec<CanonicalElementKind> }
      ::InconsistentIdentity { invariant: Invariant, left_value: BigDecimal, right_value: BigDecimal }
```

Every error is a value type: it derives `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, and
`Hash` ([ADR 0015](../docs/adr/0015-error-hierarchy.md), Amendment 1). A failed check of the
roll-up tree is a finding, not an error (see "Roll-Up Tree", "Checks the Tree Gives").

### Error Severity

- **`FailedParsing`** — Fatal. Bad input, cannot proceed.
- **`IncompleteData`** — Fatal. Missing required elements, cannot validate or produce statements.
- **`InconsistentIdentity`** — Hard error. A financial identity is broken.

### Types

```rust
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum ErrorKind {
    #[error(transparent)]
    Xbrl(XbrlErrorKind),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum XbrlErrorKind {
    #[error(transparent)]
    FailedParsing(ParseErrorKind),

    #[error(transparent)]
    FailedValidation(ValidationErrorKind),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum ParseErrorKind {
    #[error("[InvalidJson] Failed to parse JSON body, Reason: '{reason}'")]
    InvalidJson { reason: String },

    #[error("[UnexpectedJsonSchema] Unexpected JSON schema, Reason: '{reason}'")]
    UnexpectedJsonSchema { reason: String },

    #[error("[MissingTopLevelKey] Expected key '{key}' in response")]
    MissingTopLevelKey { key: String },

    #[error("[InvalidDataPoint] Invalid data point for concept '{concept}', Reason: '{reason}'")]
    InvalidDataPoint { concept: String, reason: String },

    #[error("[InvalidDataPointValue] Invalid value in a data point of concept '{concept}', Caused by: {source}")]
    InvalidDataPointValue { concept: String, #[source] source: InvalidValue },

    #[error("[InvalidSubmissionRow] Invalid sub row of the Notes filing '{adsh}', Caused by: {source}")]
    InvalidSubmissionRow { adsh: String, #[source] source: InvalidValue },

    #[error("[InvalidCalculationFile] Failed to parse the calculation file of the filing '{filing}', Reason: '{reason}'")]
    InvalidCalculationFile { filing: FilingId, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum ValidationErrorKind {
    #[error("[IncompleteData] Missing required elements: {missing_elements}")]
    IncompleteData {
        missing_elements: Vec<CanonicalElementKind>,
    },

    #[error("[InconsistentIdentity] Invariant '{invariant}' violated, left={left_value}, right={right_value}")]
    InconsistentIdentity {
        invariant: Invariant,
        left_value: BigDecimal,
        right_value: BigDecimal,
    },
}
```

### Invariant Enum

All financial relationships are invariants — the only difference is whether they must hold exactly or within a tolerance. `is_exact()` distinguishes the two.

A violation of an invariant produces `InconsistentIdentity`. An exact invariant must hold with zero
tolerance. A non-exact invariant must hold within the tolerance of "Precision Threshold".

The series step does not fail on a broken identity. It records each failed check of the roll-up tree
as a finding (see "Roll-Up Tree", "Checks the Tree Gives"). These errors and `is_exact()` are for a
caller that validates one statement, such as a publish gate.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Invariant {
    // Exact — accounting identities, must hold with zero tolerance
    BalanceSheetIdentity,        // Assets = LiabilitiesAndEquity
    ComprehensiveIncomeIdentity, // Comprehensive Income = Net Income + OCI
    EquityChangeIdentity,        // ΔEquity = CompIncome + Investments - Distributions

    // Non-exact — must hold within tolerance
    CashFlowReconciliation,     // Operating + Investing + Financing + FX ≈ NetChangeInCash
}

impl Invariant {
    pub const fn is_exact(&self) -> bool {
        matches!(
            self,
            Self::BalanceSheetIdentity
                | Self::ComprehensiveIncomeIdentity
                | Self::EquityChangeIdentity
        )
    }
}
```

### Example Error Output

```
[InconsistentIdentity] Invariant 'BalanceSheetIdentity' violated, left=500000000, right=490000000
```

---

## 7) Financial Statement Output Types

Decided: a generic statement built from the roll-up table, and a typed view for each statement on
top of it. There are three statements: the balance sheet, the income statement with comprehensive
income at its end, and the cash flow statement.

### Generic Statement

```rust
#[non_exhaustive]
pub enum StatementKind {
    BalanceSheet,
    IncomeStatement,
    CashFlow,
}

pub struct Statement {
    kind: StatementKind,
    entity: EntityId,
    period_end: jiff::civil::Date,
    quarters: u16, // 0 for the balance sheet
    lines: Vec<StatementLine>,
}

pub enum Line {
    Standard(CanonicalElementKind),
    Other { group: GroupName },
}

pub struct StatementLine {
    line: Line,
    depth: u8,
    value: Option<BigDecimal>,
    fact: Option<StandardizedFact>, // the fact of a standard line with a value
}
```

- `Statement::build(kind, facts)` takes the current standardized facts of one entity, one period
  end, and one length in quarters. It orders the lines by the table, computes the other lines, and skips a parent with no
  value as "Roll-Up Tree" describes.
- A breakdown shows its parent first, then its children one level deeper. A step shows its items
  one level deeper, then its parent. A step whose start belongs to another statement shows the
  start first, at the depth of the parent.
- If the start of a step has no value, the step uses the members of the step that makes the start.
  So `ComprehensiveIncome` with no `NetIncome` starts from `PretaxIncome` less `IncomeTaxExpense`.
  [ADR 0020](../docs/adr/0020-missing-start-uses-the-step.md) records why the step wins over the
  split of `NetIncome`.
- A line of `Line::Standard` with a value holds its standardized fact, so a reader can see its
  confidence, rule, and inputs.
- `build` rejects an empty input, two facts of one concept, and two facts that differ in entity,
  period end, length in quarters, period type, unit, or dimensions. Facts whose periods differ
  only in the exact start build one statement. A group whose members have two exact starts gets
  no other line ([ADR 0025](../docs/adr/0025-exact-start-splits-copies.md)). The statement
  marks no such group. The `MixedStarts` finding names it, and the fact of each line shows its
  start.
- The kind fixes the period type: instant for the balance sheet, duration for the rest. The cash
  flow statement also takes `CashAndRestrictedCash` as an instant at its period end. The facts of
  the period type of the kind fix the length in quarters, and `build` needs at least one of them.
  `build` takes the concepts of its statement, and the start of a step from another statement,
  such as `NetIncome` in the cash flow statement. It rejects every other fact.
- The layout, the other lines, and the checks all come from the table. A new concept adds a row to
  the table and a variant to the concept enum of its statement.
- The fields are private, so a `Statement` cannot change its kind after a check. Getters give
  `kind()`, `entity()`, `period_end()`, `quarters()`, and `lines()`. `StatementLine` has a getter
  for each field.

### Typed Views

```rust
#[non_exhaustive]
pub enum FinancialStatement {
    BalanceSheet(BalanceSheet),
    IncomeStatement(IncomeStatement),
    CashFlow(CashFlowStatement),
}

pub struct BalanceSheet(Statement);

impl BalanceSheet {
    pub fn line(&self, concept: BalanceSheetConcept) -> Option<&StatementLine> { /* … */ }
    pub fn as_statement(&self) -> &Statement { /* … */ }
}

impl TryFrom<Statement> for BalanceSheet {
    type Error = Statement; // gives back a Statement of another kind
    /* … */
}
```

- `BalanceSheet`, `IncomeStatement`, and `CashFlowStatement` each wrap one `Statement` of their
  kind. They hold no data of their own.
- `line` takes the concept enum of its statement, such as `BalanceSheetConcept`. So the compiler
  rejects a concept of another statement, and no list of accessors can drift from the table. If a
  concept moves to another statement, its variant moves to another enum, and each caller that asks
  the old view for it fails to compile.
- A step can start from a line of another statement. `NetIncome` in the cash flow statement is the
  only one. A view with such starts lists them in a `const`, such as `CashFlowStatement::STARTS`,
  and gives each one an accessor, such as `net_income()`. A unit test of each view checks the starts
  from another statement of the groups in the module of its statement, such as `cash_flow.rs`, in
  their order. A new start fails the test until it lands in the `const` of its view, and that change
  adds its accessor. The balance sheet and the income statement have no such start, so their tests
  expect none.
- `line` returns `None` if the statement has no line for the concept: a parent with no value, which
  is transparent. A child with no value has a line with `value: None`.
- `as_statement` gives the generic `Statement`, so a caller also reaches the period and the other
  lines.
- `From<Statement> for FinancialStatement` wraps a statement in the view of its kind, and
  `FinancialStatement::as_statement` gives the generic `Statement` of any view.
- `TryFrom<Statement>` checks the kind. A function that takes a `&BalanceSheet` cannot receive an
  income statement, so the compiler catches a wrong statement and a wrong period type.
- `FinancialStatement` holds any of the three. It has `#[non_exhaustive]`, so a later statement,
  such as the changes in equity, adds a variant, a `StatementKind`, and a view. No existing view
  changes.
- Each view converts up with `From<BalanceSheet> for FinancialStatement`, and down with
  `TryFrom<FinancialStatement> for BalanceSheet`, as the `sec` error hierarchy does. Unlike `sec`,
  the downward conversion gives the value back if it holds another statement. "Extension Model" lists the
  modules.
- Disclosures need no layout. A reader takes their values from the standardized facts.
- Silver stores no statement. The gold load builds statements with these types.

---

## 8) Data Modeling — Concepts Below the Top Lines

A concept has a placement in a tree of one statement, or in a disclosure ("Roll-Up Tree"). Each
concept keeps the tiered resolution: exact, synonym, derived, computed.

---

## Open Questions

### Resolved

**Fact sets** — One entity and one period form one fact set. The parser emits as-is facts. Resolution groups them into fact sets in the order of "Dedup Rules" and fills one standardized fact per standard concept.

**Roll-ups** — Not a parsing concern. The parser emits flat as-is facts. The tree structure is in `xbrl::us_gaap::taxonomy` and applied during resolution.

**Period vs point-in-time** — Solved at parse time by the `Period` type. Every as-is fact carries `Instant { end }` or `Duration { start, end, quarters }`.

**Member aggregations / segments** — The SEC JSON APIs serve only consolidated, undimensioned facts of standard taxonomies. The Notes data set and the instance XML carry dimensions and extension concepts. `AsIsFact` holds both, so one fact model covers every source. The as-is layer keeps every fact with its dimensions. In tiers 1 and 2, a fact with dimensions gives a candidate only if every axis is a segment axis. "Segment Values" gives the rules.

**Coregistrants** — A coregistrant is a second registrant, with its own CIK, that files the same report as the filer. An example is a subsidiary in the combined report of a utility group. Its facts carry a member of the legal entity axis, which the instance XML gives as `dei:LegalEntityAxis` and Notes as `coreg`. A filer can also tag other entities on that axis, such as its parent. Both parsers write the member into `dimensions` on the `LegalEntity` axis. So tiers 1 and 2 give a coregistrant fact no candidate, and the standardized layer holds only facts of the filer.

Some combined reports give the facts of the filer only under a member too, as Cinemark Holdings does with the member `Cnk`. `adapter::edgar::registrant::FilerFacts` runs before step 1 of "Dedup Rules". If the filing proves which member is the filer, it takes the axis off the facts of that member:

- The filing reports total assets only under members, and its CIK without dimensions is the CIK of the filer.
- The cover page names at least one other registrant under a member, by its CIK. If it gives no CIK, the name counts. Case and punctuation of a name do not count. If the cover page gives no name without dimensions, a name proves nothing.
- **Cover page.** At least one member with total assets is another registrant. Exactly one other member with total assets remains.
- **Values.** At least two values other than zero stand without dimensions and under two or more members with total assets, and equal the value of one member alone. All of them name the same member, which is no other registrant.
- One proof is enough. If the proofs name different members, or if there is none, no fact changes.
- If more values of the member differ from the values without dimensions than agree with them, no fact changes. Two zeros do not count. So the column of a parent alone, next to consolidated statements, does not become the filer.
- A value without the member wins over a value of the member with the same key.
- If an amount for a line of a line total or a parts total stands only without the member, the other lines of this sum keep the member. A zero does not count, and neither does an upper line next to the part that it replaces. The two lines can show one amount. For example, the 10-Q of MGE Energy 0001161728-11-000034 gives one issue of debt under two elements.
- The as-is facts and the `inputs` of a candidate keep the member, so each input names a fact as filed.

[ADR 0189](../docs/adr/0189-the-filer-of-a-combined-report-by-its-cover-page-and-values.md) records the decision.

**Overlapping concept names** — First alias in the priority list wins. Already how `ConceptDefinition` works.

**Crate boundary** — `xbrl::adapter::edgar` takes `&str` or `&serde_json::Value`. The `sec` crate owns HTTP.

### Deferred (not needed for Phase 1)

**Filing amendments to existing data storage** — The as-is layer keeps the original and the amendment side by side. The standardized layer picks one value with `core/dedup/newest-filing@1`. The write rule of the store is a fact store concern.

**Adjustments (change in accounting policy / correction of error)** — Companies restate prior periods when policies change. A restated value arrives as a new fact of a later filing. The as-is layer keeps both values. The standardized layer takes the newest value and sets `restated`. See "Restatement and Repeated Comparative".

**Variance (budgeted vs actual)** — Not applicable. SEC filings contain actuals only, not budgets. Not needed.

**Fragments** — Not applicable for the JSON API pipeline. Fragments are an XBRL instance document concept relevant only to Phase 2 (raw XBRL parsing).

**Roll forwards** — Relevant for Changes in Equity statement. Deferred until that statement type is implemented.

---

## Decisions Needed Before Implementation

1. **Standard concepts** — Decided: the hierarchy of `CanonicalElementKind`. See "Roll-Up Tree", "Extension Model", "Placement of the Concepts", and "Concepts to Add"
2. **Graph structure** — Decided: a static table in `xbrl::core`. See "Graph Structure"
3. **Financial statement output types** — Decided: a generic `Statement` and a typed view per statement. See "7) Financial Statement Output Types"

The `AsIsFact` and `StandardizedFact` types and the `Taxonomy` trait are decided above.

---

## Key Findings From Investigation

- All three SEC JSON APIs serve data points with identical 9-key schema
- No segment data, no dimensional context, no company extensions in any JSON API. The Notes data set and the instance XML carry them
- Concept names shift over time (FASB taxonomy updates) — alias lists must cover historical names
- 15-17 years of history available for most S&P 500 companies
- The FASB calculation linkbase is universal (one tree, same for every company)
- Sub-item data (COGS, SG&A, R&D, PP&E, etc.) is available in the JSON API — sufficient for the lines below the top lines
- Segment data requires the Notes data set or the instance XML
- No FASB release is behind `us_gaap/mappings.rs`. Its aliases span releases by design. A tag that the 2026 release lacks gets its data from the table of removed elements
- The FASB 2026 files in the repository lack the element schema, which holds the data type and balance of each element
