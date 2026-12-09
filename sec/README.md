# SEC

A modular state machine library for processing SEC filings in Rust. It provides type-safe, testable workflows for extracting data from the SEC EDGAR API, transforming it into structured financial domain types, and (eventually) loading it into storage.

## Pipeline Overview

The SEC ETL pipeline is composed of hierarchical SuperStates, each containing multiple inner states:

```text
Extract                          Transform                        Load (planned)
  ValidateCikFormat                ParseCompanyFacts                StoreData
  PrepareSecRequest                CreateFinancialStatements
  ExecuteSecRequest
  StoreCompanyFacts
```

### Extract Company Facts SuperState

Fetches raw SEC Company Facts JSON from the EDGAR API and writes it to the store. A stream of the super-state ends after StoreCompanyFacts:

1. **ValidateCikFormat** -- Validates and normalizes CIK strings to 10-digit zero-padded format.
2. **PrepareSecRequest** -- Builds the SEC API request for the validated CIK.
3. **ExecuteSecRequest** -- Executes the HTTP request and returns the validated SEC response.
4. **StoreCompanyFacts** -- Writes the raw body of the SEC response to the store and returns the key of the stored document. It is the last state of the stream.

Build the super-state at its entry state with `ExtractCompanyFactsSuperState::builder()`. Set every field by name, in any order. `build()` exists only once the builder holds all five fields, so a `build()` call with a missing field does not compile:

```rust,ignore
let extract_state = ExtractCompanyFactsSuperState::builder()
    .cik("1067983")
    .sec_client(sec_client)
    .execution_id(Uuid::new_v4())
    .ingestion_mode(IngestionMode::Backfill)
    .repository(repository)
    .build();
```

### Transform SuperState

Validates, resolves, and structures the raw JSON response into typed financial domain objects:

1. **ParseCompanyFacts** -- Parses the SEC response with `xbrl::adapter::edgar::company_facts::parse` into `CompanyData`: the CIK, the entity name, every as-is fact, and one filing per accession number. It keeps every form, amendment, unit, and namespace. It fails if the body is about another CIK than the state context. It also fails if a standard concept of `xbrl::us_gaap::mappings::REQUIRED_CONCEPTS` has no `us-gaap` fact under one of its aliases or parts.
2. **CreateFinancialStatements** -- (Scaffold) Will fan out `CompanyData` to multiple threads to create Balance Sheet, Income Statement, Cash Flow Statement, and Company Info.

## Running

```sh
# Basic extraction demo
cargo run --bin extraction

# Extract pipeline for all S&P 500 CIKs. Stores each response under ARKAD_STORAGE_ROOT
cargo run --features tracing-logging --bin stream_etl

# Deprecated example: the CIKs of stream_etl without its two test CIKs, through the Extraction
# facade. It exits with an error if a CIK failed.
cargo run --features tracing-logging --example stream_extract

# First load: every Notes period up to last month and, at the same time, the new filings of each
# date from the cut-over date to yesterday. It exits with an error if a period, a date, or a filing
# failed.
cargo run --features tracing-logging --bin backfill

# Deprecated example: the Notes periods alone, as the binary notes_backfill ran them.
cargo run --features tracing-logging --example notes_backfill

# New filings of each date from ARKAD_FROM to ARKAD_TO, days in New York. ARKAD_TO defaults to
# yesterday. Each value is YYYY-MM-DD, yesterday, or yesterday-N. The run starts earlier at the
# oldest date of the list of failed dates in the raw store, and exits with an error if a date from
# ARKAD_FROM failed.
ARKAD_FROM=yesterday-3 cargo run --features tracing-logging --bin daily_filings

# The `taxonomy_elements` unit and the `segment_axes` unit of the vendored US GAAP release,
# written to the datasets under ARKAD_DATASET_ROOT. A rerun with the same inputs skips a unit.
cargo run --features tracing-logging --bin taxonomy_elements
```

Each extract binary builds a document store at startup. `ARKAD_STORAGE_ROOT` names its location. `backfill` and `daily_filings` take a path or `gs://<bucket>/<prefix>`, and the prefix is optional. `extraction` and `stream_etl` take a path only, and read a `gs://` value as a local path. If the variable is unset or empty, the root is `data`, relative to the working directory. For a path, the binary creates the root and its missing parents at startup. If it cannot, it stops at startup with an error.

`taxonomy_elements` builds no document store and no `SecClient`. `ARKAD_DATASET_ROOT` sets the root directory of its datasets. If the variable is unset or empty, the root is `datasets`, relative to the working directory. The binary creates the root at startup.

Each extract binary also builds an `SecClient` at startup. `ARKAD_SEC_USER_AGENT` sets the `User-Agent` of every SEC request. The SEC requires the form `Company Name email@domain.com`, for example `ARKAD_SEC_USER_AGENT="Acme Corp ops@acme.com"`. If the variable is unset or empty, the client sends the default `UserAgent`, which is `Test Company contact@test.com`. The binary then warns at startup, because the SEC can throttle a placeholder `User-Agent`. If the value is not valid UTF-8 or does not have this form, the binary stops at startup with a `UserAgentError`. If the value holds a character that an HTTP header cannot carry, it stops with a `reqwest` error.

### Container Images

The `Dockerfile` at the repository root builds one image per binary: `backfill`, `daily_filings`, and `taxonomy_elements`. A shared build stage compiles every binary once, as static musl binaries with `cargo zigbuild`. Each final stage holds one binary on `gcr.io/distroless/static-debian13`, and its entrypoint runs that binary. No image holds an example. [Ingestion Paths](design/pipeline/ingestion_paths.md#deployment) describes the images.

Build each image from the repository root:

```sh
docker build --target backfill -t arkad-backfill .
docker build --target daily-filings -t arkad-daily-filings .
docker build --target taxonomy-elements -t arkad-taxonomy-elements .
```

Each binary exits with an error if a part of its run failed, so a job with retries runs it again. Every write is idempotent.

Each image runs as user `arkad` (uid and gid `10001`) in `/home/arkad`. The image has no shell. It sets no storage root, so the root is `/home/arkad/data` inside the container. Removing the container deletes the documents. To keep them, mount a volume and set `ARKAD_STORAGE_ROOT` to its path. The container user must be able to write to the volume. For a bind mount, run the container as the host user:

```sh
mkdir -p data
docker run --rm \
  --user "$(id -u):$(id -g)" \
  -e ARKAD_SEC_USER_AGENT="Acme Corp ops@acme.com" \
  -e ARKAD_STORAGE_ROOT=/mnt/arkad \
  -e ARKAD_FROM=yesterday-3 \
  -v "$PWD/data:/mnt/arkad" \
  arkad-daily-filings
```

`daily_filings` needs `ARKAD_FROM`. Without it, the image stops at startup with `MissingStartDate`. To run `backfill`, leave out `ARKAD_FROM` and run `arkad-backfill`.

On rootless Docker or Podman, leave out `--user`. Container root maps to the host user there.

The build reads the commit from `.git`, so `.dockerignore` and `.gcloudignore` keep it in the build context.
