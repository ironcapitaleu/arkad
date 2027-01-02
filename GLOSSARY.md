# Glossary

This file defines the business terms of this repository. A definition says what a thing is. It
does not say how the code stores, computes, or names it. Those details belong in the design
documents.

## How to Read an Entry

Each entry has a definition, and can add these lines:

- **Example:** one real case of the term.
- **Synonyms:** other words that mean the same thing. Use the entry name in new text.
- **Not to confuse with:** a term that a reader can take for this one.
- **Name:** how a single case of the term gets its name.
- **Related:** other entries of this file.

The sections are contexts. A term means the same thing everywhere inside its section. If one word
means two things in two sections, each section has its own entry, with a qualifier in the name.

## How to Change This File

- If a document gives a term a new meaning, or adds a term that a reader can misread, change this
  file in the same PR.
- If a term leaves use, delete its entry.
- If this file passes 100 entries, the team splits it into one `GLOSSARY.md` per crate.

## SEC Filings

### Accession Number

The ID that the SEC gives to one filing.

- **Example:** `0000320193-26-000001`.
- **Synonyms:** `adsh`, in the Notes data set.
- **Related:** Filing.

### Amendment

A filing that corrects or adds to an earlier filing of the same entity. Its form ends in `/A`.

- **Example:** a 10-K/A that restates the revenue of a 10-K.
- **Related:** Filing, Form.

### Combined Report

One filing that two or more registrants submit together, such as a holding and its subsidiary.

- **Example:** the quarterly report of Cinemark Holdings, Inc. and Cinemark USA, Inc.
- **Not to confuse with:** combined financial statements, which add companies under common control.
- **Related:** Filing, Registrant.

### Company

A business that the product shows to its users. One company can have several entities over time,
for example after a merger that creates a new parent.

- **Not to confuse with:** Entity.
- **Related:** Entity.

### Concept

The name of what a fact measures, as a taxonomy defines it.

- **Example:** `us-gaap:Revenues`.
- **Not to confuse with:** Standard Concept.
- **Related:** Fact, Standard Concept.

### Entity

The legal body that files with a regulator, as the regulator identifies it. The SEC identifies an
entity by its CIK.

- **Example:** CIK `0000320193`, Apple Inc.
- **Not to confuse with:** Company.
- **Related:** Company, Filing.

### Fact

One value that a filing reports for one concept, one period, one unit of measure, and one set of
dimensions.

- **Example:** the revenue of one entity for one quarter, in USD.
- **Related:** Concept, Fact Value, Filing, Unit of Measure.

### Fact Value

The number or the text that a fact reports.

- **Not to confuse with:** State Value.
- **Related:** Fact.

### Filing

A report that one entity submits to a regulator at one time.

- **Example:** the quarterly report of one entity for one quarter.
- **Related:** Accession Number, Amendment, Entity, Form.

### Form

The type of a filing. It says what the filing reports.

- **Example:** 10-K, the annual report of a US entity. 10-Q, its quarterly report. 10-KT and
  10-QT, the reports of a transition period after a change of the fiscal year. 20-F and 40-F, the annual reports of
  foreign entities.
- **Related:** Amendment, Filing.

### Instance

The XBRL document of one filing. It holds every fact that the filing reports.

- **Not to confuse with:** Notes File.
- **Related:** Filing, Source.

### Kind of a Share Count

The stock that a share count counts: common, preferred, redeemable, or treasury.

- **Related:** Measure of a Share Count, Place of a Share Count.

### Measure of a Share Count

What a share count says about the stock.

- **Example:** the shares outstanding, the shares issued, the shares bought back in a period.
- **Not to confuse with:** Unit of Measure.
- **Related:** Kind of a Share Count.

### Notes File

One file of the SEC Financial Statement and Notes data set. It holds the facts of every filing of
one month or one quarter, as tables.

- **Example:** the file of the first quarter of 2024.
- **Not to confuse with:** Dataset, Instance.
- **Related:** Source, Split.

### Place of a Share Count

The part of a company that a share count refers to: the whole company, one class of stock, or one
component of equity.

- **Example:** class A of Berkshire Hathaway.
- **Related:** Kind of a Share Count.

### Registrant

An entity that submits a report under its own CIK. The filer of a combined report is the registrant whose CIK the cover
page gives without a member.

- **Example:** Cinemark USA, Inc., a second registrant in the report of Cinemark Holdings, Inc.
- **Related:** Combined Report, Entity, Filing.

### Unit of Measure

What the number of a fact counts.

- **Example:** USD, shares, USD per share.
- **Not to confuse with:** Write Unit.
- **Related:** Fact.

## Storage Layers

### Bronze

The layer that keeps the files of the SEC as they arrived, unchanged.

- **Synonyms:** raw store.
- **Related:** Raw Document, Silver.

### Gold

The layer that the screener and the API read: the companies and their facts, ready to serve.

- **Related:** Silver.

### Raw Document

One file in bronze.

- **Example:** one Notes file, one instance.
- **Related:** Bronze, Source.

### Silver

The layer between bronze and gold. It holds the facts of every filing as filed, the standardized
facts, the findings, the company attributes as filed, and reference data such as taxonomy
releases, in tables that a query can read.

- **Related:** Bronze, Dataset, Gold, Write Unit.

## Silver Data

### As-Is Fact

A fact as the filing reports it, with no choice among copies and no mapping to a standard concept.

- **Not to confuse with:** Standardized Fact.
- **Related:** Candidate, Fact, Value Key.

### Candidate

The value of one standard concept that one filing gives, before the filings of an entity are
compared with each other.

- **Related:** As-Is Fact, Standardized Fact.

### Copy Rank

The number that tells apart two facts of one filing that agree in every other part of their value
key. The first copy has rank 0.

- **Example:** a filing reports one revenue twice, once rounded to millions. The two copies get
  ranks 0 and 1.
- **Related:** Value Key.

### Current Unit

Of the write units of one unit key, the one that silver wrote last. A normal read takes only current units. The
results of the series step are the exception: a read takes the last full run that finished, and
the changes of each finished run after it.

- **Related:** Replay, Unit Key, Unit Manifest, Write Unit.

### Dataset

One table of silver, such as the as-is facts, the filings, or the standardized facts.

- **Not to confuse with:** Notes File.
- **Related:** Silver, Unit Key.

### Dropped Row

A row of a raw document that the transform leaves out of silver on purpose, with a reason.

- **Example:** a row of a form that the pipeline does not select.
- **Related:** Rejected Filing.

### Entity Bucket

One of a fixed number of groups of entities. The series step works on one set of buckets at a time.

- **Related:** Entity.

### Filing Day

The write unit of one filed date: every selected filing of that date, read from its instance.

- **Example:** the filings of 2026-11-06.
- **Related:** Write Unit.

### Finding

A problem or a remark that a step reports about the data without failing.

- **Example:** a gap in the quarters of an entity. Two values of one concept that disagree in one
  filing.
- **Related:** Candidate, Standardized Fact.

### Industry Template

The industry whose statement layout a filing follows: industrial, bank, insurer, broker-dealer,
real estate, lender, finance company, investment fund, or asset manager. It says which rules of the standardized layer fit the filing.

- **Example:** the filings of Goldman Sachs follow the bank template, because deposits are more than
  25% of its liabilities.
- **Synonyms:** template, in the XBRL and silver documents.
- **Not to confuse with:** the SIC code, which the SEC gives to the company.
- **Related:** Finding, Standard Concept.

### Replay

A new run of the transform on the raw documents that bronze already holds. It writes new write
units next to the old ones, and deletes nothing.

- **Example:** a run after a fix of a parser.
- **Related:** Current Unit, Write Unit.

### Source

The kind of raw document that a fact came from: a Notes file or an instance. One filing can arrive
from both.

- **Not to confuse with:** Call Source.
- **Related:** Instance, Notes File.

### Standard Concept

A concept of our own model. Several concepts of a taxonomy can map to one standard concept.

- **Example:** `Revenue`, which `us-gaap:Revenues` and `us-gaap:SalesRevenueNet` map to.
- **Not to confuse with:** Concept.
- **Related:** Candidate, Standardized Fact.

### Standardized Fact

The value of one standard concept for one entity and one period, after the filings of the entity
are compared and one value wins.

- **Not to confuse with:** As-Is Fact.
- **Related:** Candidate, Standard Concept.

### Unit Key

The dataset, the source, and the kind of a write unit, together with its name. The name alone
repeats across datasets.

- **Example:** the Notes file `2024q1` of the as-is facts.
- **Related:** Current Unit, Dataset, Write Unit.

### Unit Manifest

The record of one write unit: its files, its inputs, its counts, its digests, and the run that
wrote it. Each row of the dataset `unit_manifests` holds one unit manifest. Readers find the
current files of a dataset through the unit manifests.

- **Related:** Current Unit, Dataset, Write Unit.

### Value Key

The parts that name one as-is fact within one filing and one source: the concept, the period,
the unit of measure, the dimensions, and the copy rank.

- **Related:** As-Is Fact, Copy Rank.

### Write Unit

The set of rows that one write adds to silver, and that one replay writes again.

- **Example:** every filing of one Notes file. Every filing of one filing day.
- **Synonyms:** unit, in the silver and transform documents.
- **Not to confuse with:** Unit of Measure.
- **Related:** Current Unit, Filing Day, Unit Key, Unit Manifest.

## Transform

### Filing Step

The work of the transform on one whole filing: read its facts, standardize them, and build its
rows for silver.

- **Not to confuse with:** Series Step.
- **Related:** Rejected Filing, Whole Filing.

### Rejected Filing

A filing that the filing step cannot process as a whole, for example because its header is broken.
The write unit goes on without it. Too many rejected filings fail the write unit.

- **Related:** Dropped Row, Filing Step.

### Series Step

The work of the transform that compares the candidates of every filing of one entity, and picks
its standardized facts.

- **Not to confuse with:** Filing Step.
- **Related:** Candidate, Entity Bucket, Standardized Fact.

### Split

How the transform cuts a Notes file into whole filings: in one pass when the file is sorted by
filing, or in several passes over groups of filings when it is not.

- **Related:** Notes File, Whole Filing.

### State Value

The data that one state of a state machine takes, or hands to the next state. In the transform, one
state value holds one whole filing.

- **Example:** "one value per filing": each state of the filing step takes and returns the data of
  one whole filing.
- **Not to confuse with:** Fact Value.
- **Related:** Whole Filing.

### Whole Filing

Every fact and header of one filing, gathered in one place before any step reads it.

- **Related:** Filing Step, Split.

## Gold Data

### Dependent Company

A company that names a listed company as a large customer in its latest annual report.

- **Example:** a supplier that makes 30% of its revenue with Walmart is a dependent company of Walmart.
- **Not to confuse with:** a subsidiary, which another company owns.
- **Related:** Company, Filing.

### Derived Quarter

A quarterly value that no filing reports. Gold computes it as the difference of two cumulative
values of the same fiscal year.

- **Example:** the fourth quarter of a fiscal year, as the fiscal year minus its first nine months.
- **Related:** Standardized Fact, Trailing Twelve Months.

### Finance Company

A lender whose income statement starts with gross revenue. Its interest expense is one of its costs.

- **Example:** Ford Credit. Caterpillar Financial. Credit Acceptance.
- **Not to confuse with:** a lender such as Annaly, whose income statement starts with net interest income.
- **Related:** Industry Template, Statement Layout.

### Funds From Operations

The net income of a real estate company without the depreciation, the impairment, and the gains on sales of its
real estate.

- **Example:** our estimate for Realty Income is 3,887.7 million USD for fiscal year 2025.
- **Synonyms:** FFO.
- **Not to confuse with:** the figure that a real estate company publishes, which also adjusts for joint ventures
  and noncontrolling interests.
- **Related:** Industry Template.

### Management Fee

The fee that an asset manager gets for managing the money of its clients, mostly a share of the managed amount.

- **Example:** BlackRock had management fees of 19,179 million USD in fiscal year 2025.
- **Synonyms:** investment advisory fee.
- **Not to confuse with:** a management fee that a fund pays, which is a cost of the fund.
- **Related:** Industry Template.

### Medical Cost Ratio

The medical costs of a health plan, divided by the premiums that it earned. It shows which share of the premiums pays for care.

- **Example:** Humana had 0.902 in fiscal year 2025, from 110,812 million USD of medical costs and 122,825 of premiums.
- **Synonyms:** medical loss ratio, MLR, benefit expense ratio.
- **Not to confuse with:** the ratio that a health plan reports to a regulator, which adjusts both amounts.
- **Related:** Industry Template.

### Net Asset Value per Share

The assets of a fund less its liabilities, for one share. The fund reports the figure.

- **Example:** Ares Capital had 19.94 USD on 2025-12-31.
- **Not to confuse with:** the book value per share of a lender, which our rules compute.
- **Related:** Industry Template.

### Net Revenue of a Bank

Net interest income plus noninterest income, before the provision for credit losses.

- **Example:** JPMorgan Chase had 182,447 million USD in 2025.
- **Not to confuse with:** gross revenue, which does not subtract the interest expense of the bank.
- **Related:** Industry Template, Net Revenue of a Broker-Dealer.

### Net Revenue of a Broker-Dealer

The total revenue that a broker-dealer reports. It is after interest expense, or after another cost, only if
the company reports such a total.

- **Example:** StoneX had 2,053 million USD in fiscal year 2025, after interest expense, clearing fees,
  commissions, and the cost of its commodities.
- **Not to confuse with:** the net revenue of a bank, which is always after interest expense. The net revenue of LPL
  is before it.
- **Related:** Industry Template, Net Revenue of a Bank.

### Statement Layout

The lines that a statement shows for an industry template, in their order.

- **Example:** the income statement of a bank starts with interest income and shows no gross profit.
- **Related:** Industry Template, Standard Concept.

### Trailing Twelve Months

Four quarters of a company in a row, as one period. The screener ends them with its latest quarter,
which [`gold/DESIGN.md`](gold/DESIGN.md), "Latest Quarter", defines. A flow over the trailing twelve
months is the sum of its four quarterly values. If they give no sum, it is the latest year, plus the year to date,
less the same months of that year. If a company has no quarter for the end of its latest fiscal year, the trailing
twelve months can be that year, as "Fiscal Year Without a Quarter" in the same file says.

- **Synonyms:** TTM.
- **Related:** Derived Quarter.

## API

### Call Source

What an API call of an account came from: one API key, or all connected apps of the account
together.

- **Example:** the API key that a customer named `claude`.
- **Not to confuse with:** Source, the kind of raw document that a fact came from.

## Data Quality

### Answer Key

The figures that a person or an agent read from the original reports, without reading the values of arkad.

- **Related:** Benchmark, Figure.

### Benchmark

A comparison of the figures of a few companies with the answer key.

- **Not to confuse with:** a plausibility check, which finds suspects in all companies and knows no true value. Also
  not a performance benchmark, which measures the speed or the memory of a program.
- **Name:** a letter and a number, such as D1 or F1. The form of the annual report decides the letter, not the country of
  the company. `D` is for domestic filers, which file a 10-K. `F` is for foreign filers, which file a 20-F or a 40-F.
  The number says the order of the benchmarks of one letter. A name is never used again, even after its benchmark ends.
  Before you name a benchmark of another group, add the letter of that group here.
- **Related:** Answer Key.

### Figure

One amount of one line of a company for one period or date, as a reader of the company file sees it.

- **Example:** the revenue of Apple for fiscal year 2025.
- **Related:** Standardized Fact.

### Proven Figure

A figure for which the filing itself shows that the amount is the whole line, not a part. The proof is a sum of
the filing that gives the amount, or that contains it.

- **Example:** the capital expenditures that the lines of a proven investing cash flow give.
- **Related:** Figure.
