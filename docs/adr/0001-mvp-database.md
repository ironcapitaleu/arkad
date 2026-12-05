# ADR 0001: Physical Store for the MVP

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-10-21. The student reviews it by 2026-11-06. If that review changes the decision, a new ADR supersedes this ADR. The project lead accepted [Amendment 1](#amendment-1-load-reads-silver) of 2026-11-08 on 2026-11-14 ([STA-512 comment `e112485d`](https://linear.app/state-machine/issue/STA-512/docs-replace-the-storage-trait-design-with-an-overview-and-adrs#comment-e112485d)). The amendment comes from the silver prototype, not from the student's review, so it amends this ADR. The project lead accepted [Amendment 2](#amendment-2-gold-facts-in-bigquery) of 2026-12-04 on 2026-12-04 ([STA-695 comment `de7c7524`](https://linear.app/state-machine/issue/STA-695/design-data-contract-of-the-files-that-the-screener-and-the-company#comment-de7c7524)). |
| Date | 2026-10-21 |
| Deciders | The project lead. The master's student reviews it after a two-week leave. |
| Ticket | [STA-272](https://linear.app/state-machine/issue/STA-272) |
| Closes | The deferred decision in `sec/design/data_model/hybrid_data_model.md` §14, for the MVP |

## Context

`hybrid_data_model.md` §14 deferred the physical store on purpose. The pipeline writes through the
`storage` ports (§14.F), so the store can change without a pipeline change.
The [Linear document "Choosing the First Storage Backend: Findings"](https://linear.app/state-machine/document/choosing-the-first-storage-backend-findings-95eae7d5fbc6)
chose a filesystem raw store and deferred the structured store.

The May 2027 MVP needs a structured store by January 2027. The screener and the `/v1` API query
across all companies, and the current ports read one record by key.

Earlier spikes fixed these inputs:

- The `/v1` API returns fundamentals only. Prices live in a separate store for the screener
  ([STA-270](https://linear.app/state-machine/issue/STA-270)).
- Coverage at launch is the S&P 500. The fact tier is append-only, and the newest filing wins
  ([STA-271](https://linear.app/state-machine/issue/STA-271),
  [STA-284](https://linear.app/state-machine/issue/STA-284)).
- Every fact keys on a stable internal `company_id`. CIK and LEI are dated identifiers
  ([STA-288](https://linear.app/state-machine/issue/STA-288)).
- Data checks gate publishing, not persisting. Quarantine works per company
  ([STA-289](https://linear.app/state-machine/issue/STA-289)).
- Supabase already runs Postgres for authentication.

Scale today: about 520 companies, 542 CIK range rows, and a few hundred merger, spin-off, and
subsidiary links. Two to three hops cover every known graph query.

This ADR chooses the store. It does not define the table schema. The schema waits for the Transform
stage to define its output.

## Decision

[Amendment 1](#amendment-1-load-reads-silver) moves the graph and fact writes out of
`ingest` and into a load step that reads silver.

Use **one managed Supabase Postgres database** for the graph tier and the fact tier. The raw store
stays on the filesystem, as the earlier findings decided.

This is a per-tier mixture based on §14 Option A, not Option A itself. Option A puts all three tiers
in one Postgres database. Here `ingest` follows the mixed-engine contract of
`storage_traits_design.md`:

- The raw write is the commit point.
- The graph and fact writes share one Postgres transaction. The raw write is not part of it. So
  `ingest` is a hybrid implementation. It appends the raw record, then runs the graph and fact
  writes as impl-private helpers on one `PgTransaction`, as the co-located rule of
  `storage_traits_design.md` describes. It does not compose `GraphStore::upsert` and
  `FactStore::upsert`, because each of those commits on its own.
- The graph and fact writes are idempotent projections of the raw record.
- The §8 reconciliation job replays every projection that failed after the raw write.

The rest of the decision:

- Do not use `pg_duckdb`. Supabase does not offer it.
- Put the graph tier and the fact tier in a schema that the Supabase Data API does not expose.
  The ETL binary writes them. The `/v1` API binary reads them.
- Store the graph as plain tables behind the graph port. Recursive CTEs answer the traversals.
- Add Neo4j when the first trigger in [Triggers to Revisit](#triggers-to-revisit) fires.
- Keep the graph model ready now. [Entity Resolution and the Graph](#entity-resolution-and-the-graph)
  lists the five design rules.

## Amendment 1: Load Reads Silver

> **Proposed on 2026-11-08, accepted by the project lead on 2026-11-14.** It changes how data reaches Postgres. It keeps
> the choice of the store.

### Why

The Decision above lets `ingest` write the graph and fact projections into Postgres right after the
raw write. Since then, the pipeline gained a silver layer between transform and load
([`silver_layer.md`](../../sec/design/pipeline/silver_layer.md)). Silver keeps the as-is facts of
both SEC sources, the Notes files and the XBRL instances, side by side. It writes Parquet units,
with one manifest per unit (`unit_manifests`). A prototype on real SEC files measured it on
2026-11-08:

- The largest Notes file, `2024q1`, writes its silver unit in 46 s with a streamed split, and in
  97 s with the bucket split. Peak memory stays under 1 GB.
- A Rust job loads one silver unit into Postgres with `COPY` at about 70,000 rows per second. It
  loads the 8.6 million rows of `2024q1` in 116 s.
- A rerun of the load skips, and a new unit of the same key replaces the old rows in one
  transaction.

### Decision

1. **Transform writes silver. Load reads silver.** No step writes Postgres from the raw store.
2. **`ingest` writes the raw store only.** The graph and fact writes leave `ingest`. So the hybrid
   transaction of `ingest` is gone.
3. **One load per silver unit, in one Postgres transaction.** The load job reads the current unit of
   a unit key from `unit_manifests`. It checks the size and CRC32C of each file, copies the rows with
   `COPY`, and checks the row count against `unit_manifests`. The graph rows, the fact rows, and the
   ledger row go through impl-private helpers on one `PgTransaction`, inside `storage-postgres`. For
   each silver unit, one call of a port method owns that transaction, as `ingest` did. The gold
   design names the method. `GraphStore::upsert` and `FactStore::upsert` commit on their own, so the
   load does not compose them.
4. **A ledger of loaded units makes the load idempotent.** Each ledger row names one `unit_manifests`
   row by its unit key (dataset, source, unit kind, and `unit_key`) and its attempt path, the
   segment `<digest>-v<transform_version>/<execution_id>-<attempt>` of
   [Paths](../../sec/design/pipeline/silver_layer.md#paths), with its `-b` suffix. Each
   `unit_manifests` row has its own attempt path. A null `source` matches a null `source`: the ledger
   uses `UNIQUE NULLS NOT DISTINCT`, which needs Postgres 15 or newer, and the skip check uses
   `IS NOT DISTINCT FROM`. If the ledger holds the row, the load skips. A newer unit of the same
   unit key replaces the rows of the older unit in the same transaction.
5. **The load runs as a Rust binary.** DuckDB loaded at the same speed, but it adds a second runtime
   and downloads its `postgres` extension at run time.

The series datasets have no current unit per unit key. If gold loads them, the load reads the
newest `series_base` of a run that counts and every `series_delta` of a run that counts after it,
by the rule of [Series Deltas](../../sec/design/pipeline/silver_layer.md#series-deltas).

The rest of the Decision stands: one Supabase Postgres database for the graph tier and the fact
tier, in a schema that the Data API does not expose, with no `pg_duckdb`.

### What Stays Open

- The gold tables, their write rule, and how gold serves direct reads. A later gold design fixes
  them. The gold design starts from the ledger above. It does not change the ledger.
- How provenance reaches gold. Silver stores it on every row. With these text columns, a numeric
  row took about 418 bytes in Postgres without an index, and 7.8 bytes in Parquet. A copy of the
  whole as-is layer with per-row provenance passes the 50 GB trigger of
  [Triggers to Revisit](#triggers-to-revisit) at about 120 million rows. So the gold design
  decides what gold copies from silver.
- How gold keeps one unit per filing. A filing can sit in an instance unit and a Notes unit, or in
  a monthly and a quarterly Notes unit, each with its own unit key. The replace rule of Decision 4
  does not reach across unit keys. The gold design applies the rule of
  [Current Facts](../../sec/design/pipeline/silver_layer.md#current-facts), at load or at read.
- How series rows replace each other in gold. The units of one series run each have their own
  `unit_key`, so the replace rule of Decision 4 does not reach the units of older runs. The gold
  design fixes this rule if gold loads the series datasets.

### Consequences of the Amendment

- Two items of [Consequences](#consequences) no longer hold: the hybrid `ingest`, and the §8
  reconciliation job. A load that fails leaves no ledger row, so the next run loads the unit again.
- The Load stage implements `GraphStore` and `FactStore` against Postgres, as before. It reads
  silver instead of raw records. `PgGraphStore` and `PgFactStore` keep their shared `PgPool`,
  because the load of one unit writes both tiers in one transaction.
- A parser fix reruns transform and then load. It never rewrites Postgres from the raw store.

## Amendment 2: Gold Facts in BigQuery

> **Proposed on 2026-12-04, accepted by the project lead on 2026-12-04.** It moves the fact tier out
> of Postgres. It keeps the graph tier and the rest of the Decision.

### Why

Silver in dev holds the standardized facts of every 10-K and 10-Q, and BigQuery reads them. SQL in
BigQuery builds the statements of the screener and the company page from silver. No load step to
Postgres exists. [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) compares the options
and holds the measurements.

### Decision

1. **The fact tier of gold lives in native BigQuery tables, not in Postgres.** ADR 0106 holds the
   decision: how gold is built, and how the frontend reads it.
2. **The graph tier stays in Postgres**, as the Decision above says.

### Consequences of the Amendment

- The load of Amendment 1 writes no facts to Postgres. If gold loads the graph from silver, the
  load follows Amendment 1.
- The trigger "Serve the screener as a CDN snapshot" of [Triggers to Revisit](#triggers-to-revisit)
  has no action left. ADR 0106 serves the screener as a file from the CDN.
- The 50 GB trigger of the fact tier measures BigQuery storage, not Postgres.

## Query Needs of the MVP

The frontend repository `ironcapitaleu/frontend` defines the query needs. Today the screener reads
a sample list and filters and sorts in the browser. It does not call the backend yet.

| Query | Frontend type | What it returns | Size |
| ----- | ------------- | --------------- | ---- |
| Q1 Screener snapshot | `Stock` | One row per company with the latest values | About 500 rows |
| Q2 Peer quartiles | `SectorBenchmark` | Lower quartile, median, upper quartile, and peer count, per metric and peer group | About 500 values per metric |

The `Stock` fields come from three sources:

| Source | Fields |
| ------ | ------ |
| Reference data | `symbol`, `name`, `sector`, `country` |
| Price store | `price`, `marketCap`, `changePercent1M`, `weekLow52`, `weekHigh52` |
| Fundamentals | `quickRatio`, `currentRatio` |
| Price and fundamentals | `peRatio`, `priceToCash`, `priceToFcf`, `dividendYield`, `buybackYield` |

`SectorBenchmark` covers eight metrics. Operating margin and return on equity need fundamentals
only. Dividend yield, buyback yield, P/E, P/FCF, P/B, and EV/EBIT also need prices. Each quartile
lists the latest 10-K of each peer as its source.

Both queries map to the read side of `hybrid_data_model.md` §12b.5 without a new repository:

- `FactRepository` gets one more method: the latest values of given metrics for all companies.
- A service above the repositories computes the quartiles and the price ratios. It must sit there,
  because the price ratios combine `FactRepository` with the price store.

Both queries are small. Postgres computes the quartiles with `percentile_cont`. Nothing at this
scale needs a column store or a graph engine.

## Options Considered

### Option A: One Postgres Database (Basis of the Decision)

The table rates the decision as taken: Option A with the raw store on the filesystem.

| Pros | Cons |
| ---- | ---- |
| One database for the graph tier and the fact tier | Two stores to back up: the raw filesystem and Postgres |
| The graph tier and the fact tier share one transaction | The raw write is not in that transaction, so the §8 reconciliation job is required |
| | Recursive CTEs are longer to write than Cypher |
| | `pg_duckdb` is not available on Supabase |
| Supabase is already the authentication provider, so the team knows its tooling | A move to a graph database or a lakehouse comes later |
| Mature async Rust drivers (`sqlx`, `tokio-postgres`) | One node sets the scaling limit |

### Option B: Separate Stores from Day One

| Pros | Cons |
| ---- | ---- |
| Native graph queries and RDF tooling from day one | A second system and a sync job before the MVP |
| No later move for the graph tier | Reads across two stores do not see one consistent snapshot |
| | The Rust driver `neo4rs` is still `0.9.0-rc.10` and an "experimental Neo4j Labs project" |
| | The `neosemantics` (n10s) plugin lags Neo4j by about 16 months |

### Label Mapping

The project lead's input of 2026-10-17 on STA-272 used its own labels. Its option A is "Postgres plus
Neo4j from day one", which is §14 Option B. Its option B is "Postgres now, the graph as tables,
Neo4j on a fixed trigger", which is §14 Option A plus a trigger. This ADR uses the §14 labels.

### Cost Model

A cost model of 2026-10-19 compared hosting and developer time over three years. All its data sizes,
traffic levels, and effort figures are assumptions. The prices below match the official Supabase
pages, read on 2026-10-21.

| Option in the cost model | 3-year hosting | 3-year extra developer time | 3-year total |
| ------------------------ | -------------: | --------------------------: | -----------: |
| Postgres on Supabase | $1,698 | $0 | $1,698 |
| Postgres and a CDN snapshot | $1,136 | $8,800 | $9,936 |
| Postgres and a Parquet export | $1,664 | $10,400 | $12,064 |
| Lambda and DuckDB on Parquet | $1,590 | $31,200 | $32,790 |
| Iceberg on S3 Tables with DuckDB | $1,487 | $37,600 | $39,087 |
| Iceberg on S3 Tables with Athena | $4,937 | $43,200 | $48,137 |

Developer time uses a placeholder rate of $800 a day. Hosting differs by at most about $3,800 over
three years. Developer time decides the total. The cost model is a Linear document, and it is
not in this repository.

## Supabase Extension Check

Checked on the [official extension list](https://supabase.com/docs/guides/database/extensions)
on 2026-10-21:

| Extension | On Supabase | Effect |
| --------- | ----------- | ------ |
| `pg_duckdb` | No | The column-store path of §14.A needs self-hosted Postgres |
| Apache AGE | No | Matches the project lead's input to skip AGE |
| DuckDB wrapper | Yes, read only | Reads Parquet, Iceberg, and S3 Tables from Postgres |
| Iceberg wrapper | Yes, append only | Writes rows to Iceberg tables from Postgres |

The two wrappers give a later lakehouse path without leaving Supabase. Sources:
[DuckDB wrapper](https://supabase.com/docs/guides/database/extensions/wrappers/duckdb),
[Iceberg wrapper](https://supabase.com/docs/guides/database/extensions/wrappers/iceberg).

## Entity Resolution and the Graph

Entity resolution needs a graph model, not a graph database yet. A graph database will come later.

### Why It Needs a Graph Model

Identity is a graph. One company holds several identifiers: CIK, LEI, DART corp code, and national
register numbers. Each source claims links between them, for example "this LEI belongs to this CIK".
Resolution follows those links. It groups every identifier that the links connect into one
`company_id`. This grouping is a graph operation called connected components.

### Why Not a Graph Database Yet

- With SEC data only, the CIK is the key. Resolution is a lookup in dated CIK ranges and
  predecessor links.
- With GLEIF or DART, most matches are exact key joins. Postgres does joins well.
- The resolver runs once per load as a batch job, with union-find in Rust or a recursive CTE. It
  does not run per user request.

### Why a Graph Database Will Come Later

Live multi-hop questions over large ownership chains need a graph database. An example is "the
ultimate parent across all sources". RDF and SHACL tooling, such as Neo4j `neosemantics`, also
needs one.

The project lead set the second regulator as a trigger as well. This trigger is an architecture choice, not
a performance threshold. From that point the graph is the identity spine across all sources, and
the project lead wants it in a graph engine before the tables hold the claims of several sources. So this
trigger needs no measurement, such as a slow ownership-tree query. The triggers are in [Triggers to Revisit](#triggers-to-revisit).

### Design Rules

Rules 2 to 4 are a first draft. Before the second source loads, a claim resolution spec replaces
them. [Open Questions](#open-questions) lists what that spec must fix.

1. Identifiers are rows, not columns. Each row holds `company_id`, scheme, value, valid from, valid
   to, and source.
2. A link between identifiers is a claim with a source and a date, not a fact. Conflicting claims
   coexist in the store. At each run, the batch resolver picks at most one claim per identifier,
   target scheme, and point in time, by a fixed source priority. A claim enters the grouping only if
   the resolver picks it from both of its ends for its whole validity period. A claim loses only
   where the picked claim names a different identifier. A claim that loses at any point goes to the
   review queue. A claim that names the same identifier as the picked claim is a confirmation, not a
   loss. `ontology_guardrails.md`
   describes this claim envelope.
3. Grouping uses exact keys only. Fuzzy matches by name or address go to a review queue and are
   never chained. Chaining A≈B and B≈C merges A and C by mistake.
4. `company_id` is stable. Nothing reuses or rewrites it. Facts never move.
   - A corporate merger or spin-off is a dated `merged_into` event.
   - If the grouping joins two existing ids, the older id survives. The other id gets a dated
     `same_as` event, and reads follow it to the surviving id.
   - A split of a group is out of scope for the MVP. With SEC data only, no second-source claim
     exists to retract. [Open Questions](#open-questions) holds the
     split rule.
5. One resolver port hides the engine. The engine can change from SQL to Neo4j without a pipeline
   change.

## RDF, OWL, and SHACL Later

Neither option needs a migration now to add RDF later.

| Route | Option A | Option B |
| ----- | -------- | -------- |
| Export job | Tables to Turtle files, then a SHACL engine validates the files | Not needed |
| Virtual RDF view | Ontop maps Postgres to RDF and translates SPARQL to SQL through R2RML. It adds one Java service. | Not applicable |
| Plugin | Not applicable | n10s imports OWL and RDF, exports RDF, and validates SHACL on self-hosted Neo4j |

The cost of a later export job or an Ontop mapping depends on four choices made now:

- A stable `company_id` forms the end of each company URI.
- Edge names match FIBO and GLEIF terms from day one, for example "directly consolidated by".
- Claims carry a source and a date. They map to RDF named graphs.
- Identifiers are rows. They map to the identifier terms of FIBO.

Add RDF when one of these conditions holds:

- The product links to outside ontologies, such as FIBO or GLEIF, for data exchange.
- A customer or a partner asks for RDF or SPARQL.
- Reasoning goes beyond what a recursive CTE does, for example OWL rules on control and ownership.
  A transitive parent chain alone does not need RDF.

### What OWL Needs

OWL reasoning needs four parts:

1. **IRIs.** Every company, identifier, and edge type has a global IRI. The stable `company_id`
   gives the company IRI.
2. **An ontology.** A file defines the classes, the properties, and the axioms, for example "the
   `ultimatelyConsolidatedBy` property is transitive". It reuses FIBO and GLEIF terms and adds its
   own terms only where none exist.
3. **Data in RDF.** The export job or the Ontop view gives the data as RDF triples.
4. **A reasoner.** A batch job reads the ontology and the data, and it writes the derived facts.
   The job writes each derived fact back as a claim with the source "reasoner".

OWL reads data under an open world. Missing data is unknown, not an error. Validation needs a closed
world, so validation uses SHACL, not OWL.

The first two parts cost little and can start at any time. The other two parts wait until one of
the RDF conditions above holds.

## Triggers to Revisit

| Trigger | Action |
| ------- | ------ |
| The first GLEIF parent-chain load or the second regulator, whichever comes first. The project lead decides on the second regulator, see [Why a Graph Database Will Come Later](#why-a-graph-database-will-come-later). | Add Neo4j behind the graph port. Confirm that an n10s release exists for the chosen Neo4j version. |
| The fact tier passes about 50 GB, for example at full US coverage | Add Iceberg next to Postgres, not in place of it |
| Historical screens over many years and thousands of companies become a product goal | Add Iceberg next to Postgres |
| The p95 latency of the screener endpoint stays above 500 ms for a week, or screener queries use more than a quarter of the database CPU | Serve the screener as a CDN snapshot |
| Database egress passes 200 GB a month, the API logs show that `/v1` responses cause most of it, and no edge cache for `/v1` exists yet | Cache `/v1` responses at the edge |
| One of the RDF conditions above holds | Add the RDF export job, or the Ontop view |

The 50 GB threshold comes from the cost model and is an assumption.

The CDN trigger measures load, not egress. At the "Scale" level of the cost model, the egress
splits as follows:

| Source | Raw egress | Share served from a cache | Egress with the cache |
| ------ | ---------: | ------------------------: | --------------------: |
| Screener: 1.5 million loads × 0.08 MB | 120 GB | 95%, the CDN snapshot | about 6 GB |
| `/v1`: 20 million calls × 0.05 MB | 1,000 GB | 70%, the edge cache | about 300 GB |

Without any cache, `/v1` causes about eight times the screener egress. An egress trigger fires
because of `/v1`, and a screener snapshot does not fix that.

With the edge cache, egress stays near 300 GB. The 50 GB above the 250 GB quota costs about $5 a
month, so no further action follows. Egress above the quota costs little in general: 100 GB costs
about $9 a month. The cost model gives the CDN snapshot 2 developer-days to build and a quarter of
a day a month to run. Over three years, that is 11 developer-days, or about $8,800.

The CDN and `/v1` triggers rest on these assumptions:

- The screener snapshot is 0.08 MB compressed. An average `/v1` response is 0.05 MB. Both come
  from the cost model.
- A cache serves 95% of screener loads and 70% of `/v1` calls. Both come from the cost model.
- 500 ms is a placeholder for the latency a user notices. It is a choice, not a measurement.
- "A quarter of the database CPU" is a placeholder for the point where the screener slows other
  queries. It is a choice, not a measurement.
- Supabase reports database CPU per query well enough to show the screener's share. Nobody checked
  this yet.
- Supabase egress does not split by endpoint, so the API logs must show the share of `/v1`.
  Nobody checked this yet.
- The CDN snapshot takes 2 developer-days to build and a quarter of a day a month to run. Both come
  from the cost model.
- 200 GB leaves a margin below the 250 GB of egress that the Pro plan includes.

## Consequences

[Amendment 1](#amendment-1-load-reads-silver) replaces the items on the
hybrid `ingest` and the §8 reconciliation job. The shared pool stays, because the load needs it.

- The Load stage implements `GraphStore` and `FactStore` against one Postgres database, and
  `RawStore` against the filesystem.
- `PgGraphStore` and `PgFactStore` share one `PgPool`, built once at the root. A transaction cannot
  span two pools, so the hybrid `ingest` needs this shared pool.
- The §8 reconciliation job is part of the MVP, because the raw write and the Postgres writes do
  not share one transaction.
- The graph port and the resolver port hide the engine, so Neo4j becomes a new implementation
  behind the graph port.
- `pg_duckdb` is out. If Postgres scans become slow, the next steps are the CDN snapshot or the
  Supabase wrappers to Iceberg.
- The team runs no second database before the MVP.
- Graph queries use recursive CTEs until the Neo4j trigger fires.

## Open Questions

- **Raw archive.** The cost model proposes to keep the raw files of each source unchanged in object
  storage from day one. This touches §12b and §14 and is for the project lead and the student to decide.
- **Identity in the design documents.** `load_superstate_design.md` §3.2 (`LeiResolver`, "LEI
  preferred") and `hybrid_data_model.md` §4 (`CompanyId::Cik(..)`) treat the LEI or the CIK as the
  identity. STA-288 chose an internal `company_id`. A rename of the port to `EntityResolver`, which
  returns `company_id` for any `(scheme, value)` pair, removes the mismatch. The paths in §12b.5 use
  `{lei}` and need the same change.
- **Design documents still say "deferred".** `hybrid_data_model.md` §14 still marks the decision as
  deferred, and §12b.5 and §14.A still name `pg_duckdb`. The student owns that document and updates
  it after the review.
- **Price store.** STA-270 keeps prices out of `/v1` and puts them in a separate store for the
  screener. This ADR does not decide where that store lives. The project lead decides it before STA-280
  sizes the hosting.
- **Supabase project.** STA-280 decides whether the graph tier and the fact tier share the Supabase
  project of the authentication, or get a separate project.
- **Base domain for IRIs.** The company IRI needs a domain. The company is not founded yet.
- **Sector source.** The epic fog log holds a first suggestion: SEC SIC codes and a roll-up table
  of our own.
- **Claim resolution for a second source.** With SEC data only, every link comes from one source,
  so no claims compete. The second source, for example GLEIF or DART, needs a claim resolution
  spec before it loads. Rules 2 to 4 in [Design Rules](#design-rules) are a first draft of that
  spec. The spec must fix these points:
  - The source priority order.
  - How the resolver picks one claim per identifier, target scheme, and point in time.
  - When a claim confirms the picked claim, and when it conflicts with it.
  - How claims with overlapping validity periods enter the grouping.
  - What the review queue holds, and who works it.
  - The split rule below.
- **Split rule.** A retracted claim can split a group once a second source exists. Facts key on
  `company_id` at write time, so the facts of the split-off identifiers stay on the old id. One
  proposal: the part that holds the oldest identifier keeps the id, the pipeline replays the
  affected filings from the raw store under the new id, and the old fact rows go to quarantine.
  The project lead and the student decide the rule before the second source loads.
- **Fact count.** The cost model assumes 15 million fact rows, or about 4.5 GB in Postgres. A count
  against the real SEC company facts for the S&P 500 will confirm the compute size.

## Sources

"Verified" means read on the official page or in the official repository on 2026-10-21.

| Claim | Status | Source |
| ----- | ------ | ------ |
| Supabase extension list, wrappers | Verified | supabase.com docs, linked above |
| Supabase Pro plan $25 a month with a $10 compute credit | Verified | [Supabase pricing](https://supabase.com/pricing) |
| Compute Micro $10, Small $15, Medium $60, Large $110 a month | Verified | [Compute and disk](https://supabase.com/docs/guides/platform/compute-and-disk) |
| 8 GB disk included, then $0.125 per GB | Verified | [Disk size](https://supabase.com/docs/guides/platform/manage-your-usage/disk-size) |
| 250 GB egress included, then $0.09 per GB | Verified | [Egress](https://supabase.com/docs/guides/platform/manage-your-usage/egress) |
| A table in an exposed schema without RLS is readable and writable by any role with a grant on it | Verified | [Row Level Security](https://supabase.com/docs/guides/database/postgres/row-level-security) |
| `WITH RECURSIVE`, `percentile_cont` | Verified | [PostgreSQL docs](https://www.postgresql.org/docs/current/) |
| `pg_duckdb` is MIT and offers self-install, Docker, or MotherDuck | Verified | `duckdb/pg_duckdb` README |
| Neo4j is GPLv3 | Verified | `neo4j/neo4j` LICENSE.txt |
| Latest Neo4j 2026.10.0, latest n10s 2025.06.1 | Verified | Git tags of both repositories |
| `neo4rs` is `0.9.0-rc.10`, a Neo4j Labs project | Verified | `neo4j-labs/neo4rs` README and tags |
| FIBO is MIT | Verified | `edmcouncil/fibo` LICENSE |
| Ontop is Apache 2.0 and maps SQL to RDF through R2RML | Verified | `ontop/ontop` README |
| Fact count, data sizes, traffic, and developer effort | Unverified, assumptions | Cost model of 2026-10-19 |
| Trigger threshold of 50 GB, response sizes, and cache shares | Unverified, assumptions | Cost model of 2026-10-19 |
| Trigger thresholds of 500 ms and a quarter of the database CPU | Unverified, placeholders | This ADR |
| Supabase reports database CPU per query | Unverified | Not checked |
| GLEIF data is CC0 | Verified | [GLEIF, LEI data terms of use](https://www.gleif.org/en/meta/lei-data-terms-of-use), read on 2026-11-15 |
| GLEIF publishes RDF | Unverified | Not checked |
| Aura limits plugins, Neo4j Community has only uniqueness constraints | Unverified | neo4j.com is blocked from the container |
