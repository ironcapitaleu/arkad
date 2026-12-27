# ADR 0181: Only a Share of the Total Revenue Counts as a Customer Share

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1093 |
| Ticket | [STA-1093](https://linear.app/state-machine/issue/STA-1093) (accessed 2026-12-26) |

## Context

A company tags the share of a large customer as `ConcentrationRiskPercentage1`. The same element holds shares of
receivables, of purchases, of one segment, and of one product. Three axes tell them apart: the benchmark, the
type of the risk, and the customer. A **benchmark** is the total that the share refers to. Filers can define
benchmarks of their own, such as `TotalRevenue`. Each later file or page with customers reads the shares that this
decision lets in.

## Assumptions

- A benchmark on the list stands for the total revenue of the company, except for the gap of
  `RevenueFromContractWithCustomer` in "Consequences". A report that uses one of them for a part
  of the revenue shows this to be false.
- Silver sorts the dimensions of a fact by axis. A change of this order leaves the table empty.

## Decision

1. **A checked list names each benchmark of the total revenue.** `total_revenue_benchmarks` in
   `gold/sql/refresh_mirror.sql` holds two US GAAP members and ten members of filers. For each of the ten, a
   report of one filer states the tagged share as a share of its total revenue. "Sources" names the reports. The
   labels of the two US GAAP members name a benchmark of revenue: "Revenue Benchmark" and "Revenue from Contract
   with Customer Benchmark". Their filers were not checked one by one. The name decides, not
   the filer. A benchmark outside the list gives no row.
2. **A share has exactly the three axes.** A fourth axis, such as a segment, stops the row.
3. **The type is the risk of customers or of government contracts.** A share with the type of a supplier, a
   place, or a product gives no row. The table keeps the type.
4. **The member stays as filed.** `CustomerA` stays `CustomerA`.

## Amendment 1: A Checked List Links a Filed Name to a Listed Company

Date: 2026-12-26. Decided by: the agent of [STA-1093](https://linear.app/state-machine/issue/STA-1093), accessed
2026-12-26. Reason: "Open Questions" leaves the link of a member to a later part.

1. **Only an exact name on a checked list gives a link.** The list is in `gold/sql/customers.sql`. The comparison
   ignores case, punctuation, and a final `Member`. Each other name, such as `CustomerA`, gets no link.
2. **A name can stand for a subsidiary**, such as `VerizonWireless` for Verizon. A name that can mean two
   companies stays out.
3. **A store is not a customer.** Duolingo names Apple and Google, and Koss names Amazon, because their users buy
   there. These pairs get no link. Checked in the annual reports 0001628280-26-012494 of Duolingo and
   0000056701-26-000034 of Koss.
4. **Some companies get a link only from the year of their first own annual report on.**
   - They were a part of another company before: GE HealthCare from 2022, and Phillips 66 from 2012.
   - Another company filed under the CIK before: T-Mobile US from 2013 (MetroPCS), Oklo from 2024 (AltC
     Acquisition), ANI Pharmaceuticals from 2013 (BioSante Pharmaceuticals), TG Therapeutics from 2012 (Manhattan
     Pharmaceuticals), and Caesars Entertainment from 2020 (Eldorado Resorts).
   - Another company had the name before: General Motors from 2009 (Motors Liquidation Co, 0000040730).
5. **If a new parent company takes over the reports of a group, each year links to the new parent.** ExxonMobil
   Holdings Corp (0002115436) stands for Exxon Mobil Corp (0000034088) in older years too.

A comparison of similar names was rejected. It can link a name to a wrong company with a similar name, and nobody
sees the error. The cost of the list: a new spelling gets no link until a person adds it.

Measured on 2026-12-26: each CIK of the list has a company in `gold.companies` in dev. The names come from the
SEC Notes files of November 2025, and of February, March, and August 2026. The registrant names of their file
`sub.tsv` confirm each CIK. Not every name was read in its report. The years of point 4 come from
the former names and the annual reports in `data.sec.gov/submissions` (accessed 2026-12-26). That source has one
record per CIK, and the records of all CIKs of the list were checked for an earlier company.

## Amendment 2: A Checked List of Companies That Name a Segment, and a Mark for Groups

Date: 2026-12-27. Decided by: the agent of [STA-1137](https://linear.app/state-machine/issue/STA-1137), accessed
2026-12-27. Reason: point 2 of "Decision" drops the shares of NVIDIA for its fiscal years 2025 and 2026. Its report
says "sales to one direct customer represented 22% of total revenue", and tags the share with a segment.

1. **A share with the axis `BusinessSegments` enters only for a company on a checked list.** The list
   `segment_tag_companies` in `gold/sql/refresh_mirror.sql` holds 12 companies. The report of each one states the
   tagged shares as shares of the total or consolidated revenue. Any other fourth axis still stops the row. If the
   filing holds a total share of the customer for the year, or a share with another segment, the share stays out.
2. **Such a share enters only for a year that ends on or after 2023-12-01.** The checked reports state the shares of
   three years. An older year has no checked report at all.
3. **`gold.customers` marks a group of customers by the name of the member.** `is_group` is true for a count with a
   rank, such as `TopTenCustomers`, and for a plural, such as `TwoCustomers`. A page can then show "Ten Largest
   Customers" apart from the single customers. The company file holds the mark as an optional key, so
   `schema_version` stays 4.

A rule without a list was rejected, because the tags of both kinds look the same. Six companies in the SEC Notes file
of February 2026 tag a share of the segment: Oshkosh, CVR Energy, Otter Tail, Roku, BWX Technologies, and Callaway.

Measured on 2026-12-27 on the annual reports in the SEC Notes file of February 2026: 30 companies tag 74 shares of
their own year with this axis. 21 of them have no share without it. The rule for groups was
checked by hand on the 419 member names in `gold.customers` in dev that hold a plural or a rank.

Consequences:

- A company outside the list still has no such share, even if its report states a share of the total revenue. Atlas
  Energy Solutions is one, because it names its second customer `TwoCustomers`. Zebra Technologies and Valaris are
  others, because they give one share per segment and the sum only in the text.
- MGP Ingredients, Philip Morris International, and Ginkgo Bioworks tag one customer in two segments, so they are not
  on the list. The text of six more did not settle the meaning: ConocoPhillips, Cronos, Gibraltar, Great Lakes Dredge
  & Dock, SBA Communications, and TrueBlue. They are not on the list either.
- `customers` takes a share from the report of its own year. Nobody read the tags of the earlier reports of the 12
  companies. If one of them tags a share of the segment, a wrong share enters for that year.
- The companies of the other three Notes files, such as Cardinal Health and Warner Music, were not checked. No text of
  their reports was at hand.
- If a company on the list starts to tag shares of a segment, a wrong share enters. No rule finds this case.
- The mark misses a group without a plural or a rank, such as `MedicareAndMedicaid`. A company with a plural and no
  legal form in its name, such as `AmericanTireDistributors`, counts as a group.
- The rows of older reports enter with the next run in the mode `full`.

The reports, read on 2026-12-27 in the file `txt.tsv` of the Notes file: DMC Global, 0000034067-26-000009. Tutor
Perini, 0000077543-26-000028. NVIDIA, 0001045810-26-000021. Kratos, 0001069258-26-000013. Novanta,
0001193125-26-064230. Fluor, 0001124198-26-000007. Owens Corning, 0001370946-26-000067. Energy Recovery,
0001421517-26-000022. FTAI Aviation, 0001628280-26-012940. JELD-WEN, 0001674335-26-000043. Fulgent Genetics,
0001193125-26-079169. Noble, 0001895262-26-000076.

## Amendment 3: Two Members of One Customer Give One Row

Date: 2026-12-27. Decided by: the owner of the project, on a proposal of the agent of
[STA-1137](https://linear.app/state-machine/issue/STA-1137), accessed 2026-12-27. Reason: Kratos tags the share of the
U.S. government twice, as `USGovernment` with a segment and as `UnitedStatesGovernment` without one. Since Amendment 2,
both shares enter, and the company page shows two customers.

1. **Two members of one report give one row if their shares are equal and their names differ only in the spelling.**
   The names are equal if they differ only in the case, the punctuation, a final `Member`, or `US` for `UnitedStates`.
   A member with a `customer_cik` stays, else the longer member.

The removal of Kratos from the checked list was rejected. It loses the share of fiscal year 2023, which the report tags
with a segment only.

Measured on 2026-12-27 on `gold.customers` in dev, with 20,300 rows: the rule drops 2 rows, both of Kratos.

Consequences:

- Two members with equal shares and different words keep both rows, such as `WirelessCarrier` and `WirelessProvider`.
  They can be one customer or two, and no step guesses.
- Two different names of one listed company, such as `Walmart` and `WalmartInc`, keep both rows too. A rule by the
  `customer_cik` would also merge a company with its subsidiary. No report in dev has such a pair with equal shares.

## Options Considered

Measured on 2026-12-26 on the SEC Notes file of February 2026, with the shares of four quarters above 0 and at
most 1. The numbers cover all forms.

| Option | Shares | Companies |
| ------ | ------ | --------- |
| **A (chosen): the checked list** | 2,630 | 495 |
| B: only the two US GAAP members | 2,575 | 485 |
| C: every benchmark without the word `Receivable` | 3,086 | 560 |

- A keeps 10 companies that B loses. One is Church & Dwight, whose own member `SalesRevenuesGoodsNet` stands for
  its consolidated net sales.
- C lets in shares of one product line, of one segment, of payables, and of premiums. A new member of a filer
  enters without a check. Incyte shows the risk: its member `SalesRevenueGoodsServicesNet` stands for the net
  product revenue only.
- The US GAAP member `Sales` is not on the list. Of the 14 filers that use it in this file, Arcutis uses it for
  gross product sales, and Chord Energy for product sales. Its label does not say which sales it means.
  Without it, the list loses 81 shares and 12 companies.

## Consequences

- The list comes from filings of February 2026 only. Older filings can use other names, and their shares give no
  row.
- In the Notes file of February 2026, no customer has two types or two benchmarks in one filing and year. A
  filing that has them gives one row for each.
- `RevenueFromContractWithCustomer` leaves out revenue from leases and interest. For a company with such revenue,
  the filed share can be above its share of the total revenue. The column `benchmark` shows these rows.
- Another filer can use a name of the list for a part of its revenue. No rule finds this case.
- 351 shares of 72 companies have the right type and benchmark, but other axes. They give no row.
- A filer that tags a customer with the type of a place gives no row, such as Fresh Del Monte for Walmart.
- A share that a report states in the text only gives no row. Kraft Heinz states about 21% for Walmart in 2025,
  but the Notes file holds only its shares of 2023 and 2024.
- So a count of the companies that name a customer is a count of tagged shares, not of all reports.
- The list does not grow by itself. A new member of a filer needs a check against its report.

## Open Questions

- Which listed company a member stands for. The next part of STA-1093 answers it with a checked list of names.

## Sources

- [SEC Notes file of February 2026](https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2026_02_notes.zip)
  (accessed 2026-12-26), files `num.tsv`, `dim.tsv`, and `sub.tsv`.
- The annual reports on SEC EDGAR that state the shares, by accession number, read on 2026-12-26:
  - `ConsolidatedSalesRevenue`: Devon Energy, 0001193125-26-056485
  - `NetSalesBenchmark`: nVent Electric, 0001628280-26-008608
  - `Revenue`: Excelerate Energy, 0001193125-26-078407
  - `RevenueBenchmark`: Coda Octopus, 0001493152-26-008174
  - `RevenueNet`: PepsiCo, 0000077476-26-000007
  - `RevenuesNet`: Bausch Health, 0000885590-26-000023
  - `SalesNet`: Rambus, 0001193125-26-057101
  - `SalesRevenuesGoodsNet`: Church & Dwight, 0001193125-26-048139
  - `TotalRevenue`: Clipper Realty, 0001437749-26-005856
  - `TotalRevenues`: Koil Energy Solutions, 0001683168-26-002462
- The reports behind the other examples, read on 2026-12-26: Incyte, 0000879169-26-000010. Arcutis,
  0001787306-26-000018. Chord Energy, 0001486159-26-000005. Fresh Del Monte, 0001047340-26-000015. Kraft Heinz,
  0001637459-26-000009.
