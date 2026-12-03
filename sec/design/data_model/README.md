# Data Model & Storage Design — Index

Design artifacts from SPIKE
[STA-130](https://linear.app/state-machine/issue/STA-130/spike-design-hybrid-data-model-graph-knowledge-base-analytical-data)
(hybrid data model / storage abstraction). This README is the entry point — read in the order
below; each doc's header states its own status.

## Reading order & status

| # | Document | Status | What it is |
|---|----------|--------|------------|
| 1 | [`hybrid_data_model.md`](./hybrid_data_model.md) | **Authoritative** (findings complete) | The SPIKE findings: universal canonical core (LEI-keyed, rooted in the elements of FASB Concepts Statement 8) + regulator adapters, knowledge-graph & canonical-fact tiers, consistency/provenance model, storage-tech research, deployment options |
| 2 | [`storage_traits_design.md`](./storage_traits_design.md) | **Current**, matches the `storage` crate | The storage overview: crates, ports, raw store, and the planned Postgres tiers. Links the trait designs in `storage/design/data_model/` and ADRs 0005 and 0006 |
| 3 | [`load_superstate_design.md`](./load_superstate_design.md) | Exploratory, non-normative | The Load `SuperState` through the ports-and-adapters lens; for iteration before Load tickets are cut |
| 4 | [`design_patterns_primer.md`](./design_patterns_primer.md) | Background | Shared vocabulary: Repository, Ports & Adapters, Unit of Work, CQRS — each mapped onto arkad |
| 5 | [`design_patterns_demo.py`](./design_patterns_demo.py) | Background (runnable) | Dependency-free Python model of the same pattern combination: `python3 design_patterns_demo.py` |
| 6 | [`identifier_model.md`](./identifier_model.md) | **Current** | The identifiers and classification codes of companies, securities, and listings, as rows of `(scheme, value)` with a source and a validity |
| 7 | [`ontology_guardrails.md`](./ontology_guardrails.md) | Future reference, non-normative | Ontologies as guardrails / axiomatic enforcement on graph data: the arkad ↔ ontology mapping, reuse targets (FIBO, GLEIF L2, SKOS, Wikidata model), enforcement levels, and the adoption triggers for when to revisit |

## Decisions so far

- **Logical model settled** — universal core + regulator adapters; raw stores are the rebuildable
  system of record, graph + canonical facts are materializations (`hybrid_data_model.md` §2–§12).
- **Physical deployment deliberately deferred (2026-08-08)** — storage is fully abstracted behind
  the `storage` crate's ports; Option A / Option B (§14) is the framework for a *later*, trigger-
  gated decision, not a pending question.
- **Identifiers have three levels: company, security, and listing.** Each identifier and code is a
  row of `(scheme, value)` with a source and a validity. The stores keep only schemes that need no
  paid licence ([ADR 0009](../../../docs/adr/0009-three-levels-of-identity.md),
  [ADR 0010](../../../docs/adr/0010-identifier-schemes-by-licence.md)).
- **Crate topology** — `storage` holds the ports and the backends. A backend with a database
  driver compiles only behind a Cargo feature, such as `postgres`. Only a composition root and the
  adapter modules name a database
  ([ADR 0096](../../../docs/adr/0096-database-backends-in-storage-behind-a-feature.md)).
- **Core = axiomatic identity; everything else is derived or a claim (2026-08-08 review
  iteration)** — the core splits into an axiomatic ring (`Company` + `Identifier`s, verifiable
  against registries) and a derived ring (canonical facts as provenance-attributed
  materializations); relationship edges are source-attributed claims that coexist rather than
  merge; multi-adapter facts coexist by `source_ref` with read-time selection; the fact table
  is the long-form time series. (`hybrid_data_model.md` §2.1, §4, §5, §6.1)

## What happens next

Linear tracks the work. The roadmap comment on STA-130 lists the ticket series. The section
[Planned](./storage_traits_design.md#planned-silver-graph-and-facts) of the storage overview lists
the storage work that has no code: silver, the load step, and the Postgres graph and fact tiers.
