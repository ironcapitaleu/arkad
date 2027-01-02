# Arkad

Arkad is a production-grade financial data engineering framework written in Rust, built on a hierarchical finite state machine (HFSM) foundation. It provides invariant-based, type-safe, and testable ETL pipelines for processing financial data — starting with SEC filings — with predictable execution semantics, structured error handling, and support for asynchronous and parallel execution.

## Architecture

[How a Figure Is Made](docs/design/how_a_figure_is_made.md) explains on one page how a filing becomes a figure and how we check it.

Arkad is structured as a Rust workspace with these main crates:

### `state_maschine`

A general-purpose HFSM library providing the core trait abstractions and execution model that all pipelines are built on. Designed to be extended for domain-specific use cases without modification to the core.

### `sec`

Extends `state_maschine` for processing SEC filings — handling data acquisition, validation, transformation, and storage in a structured, type-safe pipeline.

### `xbrl`

The XBRL domain vocabulary: parsing EDGAR documents (the Notes data set, instance documents, and the Company Facts API), resolving concepts against the US-GAAP taxonomy, and validating financial statements against the accounting identities of FASB Concepts Statement 8.

### `data_quality`

The plausibility checks of the company data, and the benchmark that scores a few companies against their reports. Each check finds the values of one company file that contradict each other, such as treasury shares that rise in a year without a buyback. A hit is a suspect, not a proven fault. [`data_quality/DESIGN.md`](data_quality/DESIGN.md) describes each check and the benchmark.

### `storage`

The persistence layer: backend-agnostic `ReadRepository` and `WriteRepository` traits, their error types, and the backends behind them. The filesystem backend stores each document byte for byte as a file beneath one root directory, with a JSON metadata file beside it.

### `api`

An axum binary for company fundamentals. It listens on `$PORT` and answers `GET /health` for uptime checks.

At start, the binary fetches the public keys for login tokens from the Supabase project at `$SUPABASE_URL`. If the fetch fails, the binary does not start.

At start, the binary also reads the limits and the depth of each plan from `$PLAN_LIMITS`, a JSON value. If the value is missing or invalid, the binary does not start. The rustdoc of `api::config::plan_limits` gives the shape. The repository holds no real limits. A deployment sets the value from a variable of its GitHub environment ([ADR 0186](docs/adr/0186-plan-limits-as-a-github-variable.md)).

The binary keeps the API keys and the quota counts in the Postgres database of the Supabase project at `$DATABASE_URL`. The URL sets `sslmode=require`, or `sslmode=disable` for the local stack, which has no TLS. With `sslmode=require`, the binary trusts only the root certificate "Supabase Root 2021 CA", which it holds compiled in. `$API_KEY_ENVIRONMENT` is `live` in production and `test` elsewhere. It sets the environment of the keys that the binary creates and accepts. If either variable is missing or invalid, the binary does not start. The binary opens a database connection when a request needs one, so an unreachable database fails the request, not the start.

`$SITE_URL` is the base URL of our website. The tools of `/mcp` read the company files at `$SITE_URL/data`. A browser lets only pages of this site read the answers of the routes under `/v1/account` ([ADR 0203](docs/adr/0203-only-our-website-calls-the-api-from-a-browser.md)). If the variable is missing or invalid, the binary does not start.

`$API_PUBLIC_URL` is the public address of the API, such as `https://api.example.com`. It turns on the OAuth sign-in of `/mcp` through the Supabase project ([ADR 0208](docs/adr/0208-mcp-accepts-supabase-oauth-tokens.md)). The variable is optional: without it, `/mcp` accepts an API key only. Leave it unset in `production` until the audience of a token is checked or decided again (ADR 0208, Decision 5). If the value is invalid, the binary does not start.

To run the binary locally, start the local Supabase stack (see "Local Supabase Stack"). Then run these commands from the root of the repository:

```bash
cp .env.example .env
cargo run -p api
```

A debug build loads `PORT`, `SUPABASE_URL`, `SITE_URL`, `API_PUBLIC_URL`, `PLAN_LIMITS`, `DATABASE_URL`, and `API_KEY_ENVIRONMENT` from `.env` in the working directory. `.env.example` holds made-up plan limits. Git ignores `.env`, so it can hold secrets. A variable set in the shell wins, as in `PORT=9000 cargo run -p api`. A release build reads no file. The file `supabase/.env` is a separate file: the Supabase CLI reads it, and `api` does not.

- `POST /mcp` serves the tools for an AI client over the Model Context Protocol. It accepts an API key, and never a login token of our website. If `$API_PUBLIC_URL` is set, it also accepts the token that an AI client got through the OAuth sign-in, and `GET /.well-known/oauth-protected-resource/mcp` serves the metadata of the sign-in. The tool `find_company` finds a company by name, ticker, or CIK. The tool `get_financials` returns lines of the statements and metrics of one company, per fiscal year or quarter. The tool `get_segments` returns the revenue and the operating income of the segments of one company ([`mcp.md`](api/design/mcp.md)).
- `GET /v1/concepts` lists the concepts that `xbrl` maps from US-GAAP.
- `GET /v1/companies`, `GET /v1/companies/{company_id}`, `…/facts`, and `…/filings` are in the spec. Until the data store is live, each route answers `501` with the code `not_implemented`.
- `POST /v1/account/api-keys` creates an API key for the account of a login token. If the account holds 10 active keys, it answers `409` with the code `api_key_limit_reached`. If an active key of the account already has the name, it answers `409` with the code `api_key_name_taken`. `GET /v1/account/api-keys` lists its keys, and `POST /v1/account/api-keys/{key_id}/revoke` revokes one. These routes accept a login token only: an API key gets `403` with the code `login_required`.
- `GET /v1/account/usage` returns the API calls of the last 30 UTC days and the limits of the plan, for the account of a login token. It counts the calls with an API key and the calls of connected apps, and no call of the website. The list `sources` gives the calls and the rejected calls per API key, and of all connected apps together.
- `GET /v1/openapi.json` serves the OpenAPI 3.1 spec of `/v1`. `utoipa` generates it from the handlers.
- If `INTERNAL_DOCS_ENABLED=true`, the binary serves Swagger UI at `/internal/docs`. The page is off by default.
- Every response carries an `X-Request-Id` header.
- A path that no route matches answers `404` with an RFC 9457 problem body, sent as `application/problem+json`, with the code `not_found`.
- The access middleware `check_access` checks the credential in `Authorization: Bearer <credential>` and the plan of the account before a handler runs. It guards `/mcp` and the routes under `/v1/account`. A credential that starts with `ak_` is an API key. Every other credential is a login token.
  - An `OPTIONS` request to a route under `/v1/account` needs no credential and costs no call.
  - Without the header, every other request gets `401` with the code `missing_credentials`.
  - A malformed or unknown API key gets `401` with the code `invalid_credentials`. An API key of another environment than the server gets the same answer. So does a login token that fails its check. So does the login token of an OAuth client, such as an AI client. Such a token has the claim `client_id`, and only `/mcp` can accept it. A malformed key and a key of another environment fail before any store read.
  - A revoked API key gets `401` with the code `revoked_api_key`.
  - An API key of a plan without API access gets `403` with the code `plan_required`. So does the token of an OAuth client on `/mcp`.
  - A failed read of the key, the signing keys, or the plan gets `500`, and the handler does not run.
  - Every `401` carries a `WWW-Authenticate` header with the `Bearer` scheme. `invalid_credentials`, `revoked_api_key`, and `api_key_required` add `error="invalid_token"`. If `$API_PUBLIC_URL` is set, the header of `/mcp` also names the address of the metadata in `resource_metadata`.
  - The handler gets an `AuthenticatedAccount` with the account, the credential kind, the plan, and the depth of the plan for that kind. A `moka` cache in each instance keeps each key and each plan for 60 seconds, 10,000 entries per cache. So a revoked key works for 60 seconds at most on an instance that cached it.
- After `check_access`, the middleware `enforce_quota` counts the call once against the daily and the per-minute limit of the account and its channel, before the handler runs. It runs on the same routes as `check_access`. On `/mcp`, the messages that a client sends on its own do not count, and a call for a list of companies counts once per company ([`mcp.md`](api/design/mcp.md)).
  - Every response after the count carries `RateLimit-Policy` and `RateLimit` for the `day` and the `minute` window, such as `RateLimit: "day";r=876;t=40213, "minute";r=57;t=21`. `r` is the calls left, and `t` the seconds until the window resets. The day resets at 00:00 UTC.
  - A call past the daily limit gets `429` with the code `quota_exceeded`. A call past the per-minute limit gets `429` with the code `rate_limited`. Both carry `Retry-After` with the `t` of that window, and the problem body names the window in `policy` and its reset in `resets_at`. The call does not count toward a limit, and the handler does not run.
  - A list of companies that is longer than the calls left gets `400`, if both windows have calls left. If only the minute has no call left, it gets `rate_limited`. A list that is longer than a limit of the plan also gets `400`, and no table counts it.
  - The middleware also counts each call for its API key, or for the connected apps of the account, in its own table. That count includes the calls that a limit rejects, but no calls of the website. A failed count there changes no answer ([ADR 0212](docs/adr/0212-calls-per-source-in-their-own-table.md)).
  - A failed count toward the limits gets `500`, and the handler does not run.

The repository holds the spec in `api/openapi.json`, and a test fails if the generated spec differs from it. If you change a route, write the file again and commit it: `UPDATE_OPENAPI=1 cargo test -p api --test it -- openapi::`.

The workflow `.github/workflows/openapi.yaml` checks `api/openapi.json` on each PR with two jobs:

- `lint` runs Redocly CLI with the rules in `api/redocly.yaml`. An error fails the job.
- `breaking-changes` runs `oasdiff breaking` on the spec of the base and the spec of the merge of the PR, for the paths under `/v1`. A break of level `WARN` or `ERR` fails the job, and the log names each break. To merge a breaking change, add the label `breaking-change` to the PR, or put a `!` before the colon of its title, as in `feat(api)!: remove the field X`. The job then lists each break and passes. [ADR 0119](docs/adr/0119-breaking-changes-to-v1.md) gives the reasons.

Both jobs run a pinned Docker image. To run a check locally, run its `docker run` command from the workflow.

## Design

### ETL Pipeline as a Hierarchical State Machine

The SEC processing pipeline is modelled as a three-stage HFSM: `Extract`, `Transform`, and `Load`. Each super-state encapsulates its own internal states and transitions, enforcing clean separation of concerns and deterministic execution.

```mermaid
---
title: "SEC Data Processing Pipeline: State Machine Overview"
---
stateDiagram-v2
    direction LR
    [*] --> Extract
    state Extract {
        ValidateCikFormat --> PrepareSecRequest
        PrepareSecRequest --> ExecuteSecRequest
        ExecuteSecRequest --> StoreCompanyFacts
        note right of StoreCompanyFacts : The stream ends after this state
    }
    Extract --> Transform
    state Transform {
        ParseCompanyFacts --> CreateFinancialStatements
    }
    Transform --> Load
    state Load {
        StoreData
    }
    Load --> [*]
```

### Trait Hierarchy

Each pipeline state implements a layered trait system that enforces correctness at compile time. The SEC-specific traits (`State`, `StateData`, `Context`, `StateMachine`, `Transition`) extend the `SM`-prefixed base abstractions from `state_maschine`, enabling reuse of the execution engine while allowing full domain customisation.

```mermaid
---
title: "Sample `SEC` State: `SampleSecState`"
---
classDiagram
    class StateMachine~S: State~{
        << trait >>
        %% SEC-specific StateMachine trait: `SMStateMachine<S> + Display`
    }

    class SMStateMachine~S: SMState~{
        << trait >>
        %% Base StateMachine trait from `state_maschine`

        +current_state(&self) &S
        +current_state_mut(&mut self) &mut S
        +run(&mut self)
        +advance_state(&mut self)
    }

    class SuperState~S: State~ {
        << trait >>
        %% SEC-specific SuperState trait: `State + StateMachine<S>`
    }

    class SMSuperState~S: SMState~ {
        << trait >>
        %% Base SuperState trait from `state_maschine`
    }

    class SMState {
        << trait >>
        %% Base State trait from `state_maschine`
        +type InputData: SMStateData
        +type OutputData: SMStateData
        +type Context: SMContext
        +state_name(&self) impl ToString
        +input_data(&self) &Self::InputData
        +compute_output_data(&mut self)
        +output_data(&self) Option~&Self::OutputData~
        +has_output_data_been_computed(&self) bool
        +context_data(&self) &Self::Context
    }

    class State {
        << trait >>
        %% SEC-specific State trait: `SMState + Display`, async via `#[async_trait]`
        +compute_output_data_async(&mut self) async Result~(), StateError~
    }

    class SMStateData {
        << trait >>
        %% Base StateData trait from `state_maschine`
        +type UpdateType
        +state(&self) &Self
        +update_state(&mut self, updates: Self::UpdateType)
    }

    class StateData {
        << trait >>
        %% SEC-specific StateData trait
        +update_state(&mut self, updates: Self::UpdateType) Result~(), StateError~
    }

    class SMContext {
        << trait >>
        %% Base Context trait from `state_maschine`
        +type UpdateType
        +context(&self) &Self
        +update_context(&mut self, updates: Self::UpdateType)
    }

    class Context {
        << trait >>
        %% SEC-specific Context trait
        +can_retry(&self) bool
        +max_retries(&self) u32
    }

    class SMTransition~T, U~ {
        << trait >>
        %% Base Transition trait from `state_maschine`: `StateMachine<T>`
        +type NewStateMachine: SMStateMachine~U~
        +transition_to_next_state(self) Result~Self::NewStateMachine, &'static str~
    }

    class Transition~T, U~ {
        << trait >>
        %% SEC-specific Transition trait
        +transition_to_next_state_sec(self) Result~Self::NewStateMachine, TransitionError~
    }

    class NonTerminal {
        << trait >>
        %% Marks a state machine as sitting at a non-terminal state
        +type Current: State + Serialize
        +type Next: State
    }

    class IntoStateMachineStream {
        << trait >>
        %% Drives a state machine to completion as an async event stream
        +into_stream(self, execution_id: Uuid) StateMachineStream
    }

    class StateError {
        << enum >>
        %% SEC-specific state errors, see `sec_error_handling.md`
        +InvalidCikFormat(InvalidCikFormat)
        +InvalidNotesPeriod(InvalidNotesPeriod)
        +InvalidIndexDate(InvalidIndexDate)
        +InvalidDailyIndex(InvalidDailyIndex)
        +FailedRequestExecution(FailedRequestExecution)
        +MissingDailyIndex(MissingDailyIndex)
        +FailedDocumentSelection(FailedDocumentSelection)
        +FailedDocumentWrite(FailedDocumentWrite)
        +IncompleteCompanyFacts(IncompleteCompanyFacts)
        +InvalidInput
        +InvalidContext
        +FailedOutputComputation
        +StateDataUpdateFailed
        +ContextUpdateFailed
    }

    class TransitionError {
        << enum >>
        %% SEC-specific transition errors, see `sec_error_handling.md`
        +MissingOutput(MissingOutput)
        +FailedOutputConversion(FailedOutputConversion)
        +FailedContextConversion(FailedContextConversion)
    }

    class SampleSecState {
        << struct >>
        %% A sample SEC State implementation, represents any 'SecState'
        -input: SampleSecStateInput
        -context: SampleSecStateContext
        -output: Option~SampleSecStateOutput~
        +new(input, context) Self
    }

    class SampleSecStateInput {
        << struct >>
        %% Input for SampleSecState
        +input_data: String
    }

    class SampleSecStateOutput {
        << struct >>
        %% Output for SampleSecState
        +output_data: String
    }

    class SampleSecStateContext {
        << struct >>
        %% Context for SampleSecState
        +data: String
        +max_retries: u32
    }

    %% is-relationships
    StateMachine --> State : "is in a"
    SuperState --> StateMachine : "is a"
    SuperState --> State : "is a"

    %% SEC-specific trait inheritance
    StateMachine --> SMStateMachine : "extends"
    SuperState --> SMSuperState : "extends"
    State --> SMState : "extends"
    StateData --> SMStateData : "extends"
    Context --> SMContext : "extends"
    Transition --> SMTransition : "extends"

    %% Streaming
    NonTerminal --> State : "declares Current/Next as"
    IntoStateMachineStream --> NonTerminal : "blanket impl for"
    IntoStateMachineStream --> Transition : "blanket impl requires"

    %% Trait implementations
    SampleSecState --> State : "implements"
    SampleSecStateInput --> StateData : "implements"
    SampleSecStateOutput --> StateData : "implements"
    SampleSecStateContext --> Context : "implements"

    %% Struct relationships
    SampleSecState --> SampleSecStateInput : "has"
    SampleSecState --> SampleSecStateOutput : "has"
    SampleSecState --> SampleSecStateContext : "has"

    %% Error relationships
    State --> StateError : "can return"
    StateData --> StateError : "can return"
    Transition --> TransitionError : "can return"
```

### Error Type Hierarchy

Errors are modelled as a structured hierarchy — from top-level `ErrorKind` down through `StateMachine`, `State`, and `Transition` variants — with each layer wrapping strongly-typed domain errors. This makes all failure modes explicit, exhaustively matchable, and traceable to their origin.

```mermaid
---
title: "`sec` Error Type Hierarchy"
---
classDiagram
    class ErrorKind{
        << enum >>
        %% Top-level error enum for all SEC state machine errors
        +StateMachine(StateMachine)
        +DowncastNotPossible
    }

    class StateMachine{
        << enum >>
        %% Errors during state machine execution
        +InvalidConfiguration
        +State(State)
        +Transition(Transition)
    }

    class State {
        << enum >>
        %% Errors from internal state operations
        +InvalidCikFormat(InvalidCikFormat)
        +InvalidNotesPeriod(InvalidNotesPeriod)
        +InvalidIndexDate(InvalidIndexDate)
        +InvalidDailyIndex(InvalidDailyIndex)
        +FailedRequestExecution(FailedRequestExecution)
        +MissingDailyIndex(MissingDailyIndex)
        +FailedDocumentSelection(FailedDocumentSelection)
        +FailedDocumentWrite(FailedDocumentWrite)
        +IncompleteCompanyFacts(IncompleteCompanyFacts)
        +InvalidInput
        +InvalidContext
        +FailedOutputComputation
        +StateDataUpdateFailed
        +ContextUpdateFailed
    }

    class Transition {
        << enum >>
        %% Errors during state transitions
        +MissingOutput(MissingOutput)
        +FailedOutputConversion(FailedOutputConversion)
        +FailedContextConversion(FailedContextConversion)
    }

    class InvalidCikFormat{
        << struct >>
        %% State-level wrapper for CIK validation errors
        +String state_name
        +CikError cik_error
    }

    class InvalidNotesPeriod{
        << struct >>
        %% State-level wrapper for Notes period validation errors
        +String state_name
        +NotesPeriodError notes_period_error
    }

    class InvalidIndexDate{
        << struct >>
        %% State-level wrapper for index date validation errors
        +String state_name
        +IndexDateError index_date_error
    }

    class InvalidDailyIndex{
        << struct >>
        %% State-level wrapper for a daily index that does not parse into rows
        +String state_name
        +FormIndexError daily_index_error
    }

    class FailedRequestExecution{
        << struct >>
        %% State-level wrapper for request execution errors
        +String state_name
        +FailedSecRequest domain_error
    }

    class MissingDailyIndex{
        << struct >>
        %% State-level leaf error for a daily index the SEC did not send
        +String state_name
        +IndexDate index_date
    }

    class FailedDocumentSelection{
        << struct >>
        %% State-level wrapper for a filing folder with no single XBRL instance or label file
        +String state_name
        +FilingDocumentsError filing_documents_error
    }

    class FailedDocumentWrite{
        << struct >>
        %% State-level wrapper for a write that the store rejected
        +String state_name
        +FailedDocumentStorage domain_error
    }

    class FailedDocumentStorage{
        << struct >>
        %% Domain error for a document that the store did not keep
        +DocumentStorageErrorReason reason
    }

    class DocumentStorageErrorReason{
        << enum >>
        %% Why the store did not keep the document
        +ConflictingWrite(String details)
        +FailedIntegrityCheck(String details)
        +FailedBackend(String details)
        +Other(String details)
    }

    class WriteError{
        << enum >>
        %% `storage::WriteError`, converted at the boundary and never held
    }

    class IncompleteCompanyFacts{
        << struct >>
        %% State-level error for missing XBRL concepts
        -String state_name
        -MissingFields missing_fields
    }

    class MissingFields{
        << struct >>
        %% Newtype over the canonical names of the missing concepts
        -Vec~String~ fields
    }

    class MissingOutput{
        << struct >>
        %% Transition-level error for missing output data
        +String source_state_name
        +String target_state_name
    }

    class FailedOutputConversion{
        << struct >>
        %% Transition-level error for output-to-input conversion failure
        +String source_state_name
        +String target_state_name
        +String reason
    }

    class FailedContextConversion{
        << struct >>
        %% Transition-level error for context conversion failure
        +String source_state_name
        +String target_state_name
        +String reason
    }

    class CikError{
        << struct >>
        %% Domain error for invalid CIK format
        +InvalidCikReason reason
        +String invalid_cik
    }

    class NotesPeriodError{
        << struct >>
        %% Domain error for an invalid Notes period
        +InvalidNotesPeriodReason reason
        +String invalid_period
    }

    class InvalidNotesPeriodReason{
        << enum >>
        %% Why a string failed Notes period validation
        +InvalidNotesPeriodFormat
        +UnpublishedYear(year: Year)
    }

    class IndexDateError{
        << struct >>
        %% Domain error for an invalid index date
        +InvalidIndexDateReason reason
        +String invalid_date
    }

    class InvalidIndexDateReason{
        << enum >>
        %% Why a string failed index date validation
        +InvalidIndexDateFormat
        +EarlyIndexDate
        +FutureIndexDate(today: Date)
    }

    class FormIndexError{
        << enum >>
        %% Domain error for a daily index or a full index that does not parse into rows
        +MissingFormIndexHeader
        +InvalidFormIndexLine(usize line_number, InvalidFormIndexLineReason reason)
        +InvalidFormIndexCik(usize line_number, CikError source)
    }

    class InvalidFormIndexLineReason{
        << enum >>
        %% Why a line of a form index is malformed
        +MissingField
        +InvalidFiledDate(String filed_date)
        +InvalidFileName(String file_name)
    }

    class FilingDocumentsError{
        << enum >>
        %% Domain error for a filing folder with no single XBRL instance or label file
        +MissingXbrlInstance(AccessionNumber accession_number)
        +AmbiguousFilingDocument(AccessionNumber accession_number, FilingDocumentRole role, usize candidate_count)
    }

    class FilingDocumentRole{
        << enum >>
        %% Which document of a filing folder a lookup selects
        +XbrlInstance
        +LabelFile
    }

    class InvalidCikReason{
        << enum >>
        %% Why a string failed CIK validation
        +MaxLengthExceeded(usize cik_length)
        +ContainsNonNumericCharacters
    }

    class FailedSecRequest{
        << struct >>
        %% Domain error for SEC request execution
        +SecClientErrorReason reason
    }

    class SecClientErrorReason{
        << enum >>
        %% `sec_client::error::ErrorReason`, renamed here for diagram uniqueness
        +FailedRequestExecution(String details)
        +TimedOutRequest(String details)
        +InvalidResponse(InvalidSecResponse source)
        +FailedFilingDocument(String file_name, SecClientErrorReason source)
    }

    class InvalidSecResponse{
        << struct >>
        %% Domain error for a response that failed SEC validation
        +SecResponseErrorReason reason
    }

    class SecResponseErrorReason{
        << enum >>
        %% `sec_response::error::ErrorReason`, renamed here for diagram uniqueness
        +InvalidStatusCode(StatusCode status_code)
        +InvalidContentType(ContentType content_type)
        +InvalidBody(String details)
        +FailedBodyRead(String details)
        +TimedOutBodyRead(String details)
        +InvalidContentLength(String content_length, usize body_length)
    }

    %% Error hierarchy relationships
    ErrorKind <|-- StateMachine
    StateMachine <|-- State
    StateMachine <|-- Transition

    %% State error wraps domain errors
    State <|-- InvalidCikFormat
    State <|-- InvalidNotesPeriod
    State <|-- InvalidIndexDate
    State <|-- InvalidDailyIndex
    State <|-- FailedRequestExecution
    State <|-- MissingDailyIndex
    State <|-- FailedDocumentSelection
    State <|-- FailedDocumentWrite
    State <|-- IncompleteCompanyFacts

    %% Transition error wraps specific errors
    Transition <|-- MissingOutput
    Transition <|-- FailedOutputConversion
    Transition <|-- FailedContextConversion

    %% State wrappers contain domain errors
    InvalidCikFormat --> CikError
    CikError --> InvalidCikReason
    InvalidNotesPeriod --> NotesPeriodError
    NotesPeriodError --> InvalidNotesPeriodReason
    InvalidIndexDate --> IndexDateError
    IndexDateError --> InvalidIndexDateReason
    InvalidDailyIndex --> FormIndexError
    FormIndexError --> InvalidFormIndexLineReason
    FormIndexError --> CikError
    FailedDocumentSelection --> FilingDocumentsError
    FilingDocumentsError --> FilingDocumentRole
    IncompleteCompanyFacts --> MissingFields
    FailedRequestExecution --> FailedSecRequest
    FailedDocumentWrite --> FailedDocumentStorage
    FailedDocumentStorage --> DocumentStorageErrorReason
    WriteError ..> FailedDocumentStorage : From
    FailedSecRequest --> SecClientErrorReason
    SecClientErrorReason --> InvalidSecResponse
    SecClientErrorReason --> SecClientErrorReason : FailedFilingDocument
    InvalidSecResponse --> SecResponseErrorReason
```

## Quality & Reliability

- **1,000+ unit tests** covering state transitions, input validation, error paths, and edge cases
- **Invariant-based validation** at every state boundary to prevent downstream data corruption
- **Async and parallel execution** via Tokio, preserving pipeline correctness and reproducibility
- **First-class CI** via GitHub Actions with automated testing, linting, and formatting checks
- **Devcontainer support** for reproducible development environments

## Getting Started

Make sure Rust is installed:

```bash
cargo --version
```

If you get a `command not found` error, install the Rust toolchain via [rustup](https://rustup.rs/) or your distro's package manager.

Clone the repository:

```bash
git clone https://github.com/ironcapitaleu/arkad.git
cd arkad
```

Run the extract pipeline with structured JSON logging. Each run writes the SEC response of every CIK to the store under `ARKAD_STORAGE_ROOT`:

```bash
# All S&P 500 CIKs (paced by a rate limiter)
cargo run --features tracing-logging --bin stream_etl
```

### Local Supabase Stack

`supabase/config.toml` holds the Auth settings: sign-in with an email code. Google and GitHub are
off in the local stack. The Supabase CLI runs the whole stack in Docker, with a mail
viewer that catches every mail. It needs no Supabase account.

Install the [Supabase CLI](https://supabase.com/docs/guides/local-development/cli/getting-started)
and Docker, and start the Docker daemon. Then create `supabase/.env` and the signing key once. The
Supabase CLI reads its variables from `supabase/.env`:

```bash
cp supabase/.env.example supabase/.env
echo '[]' > supabase/signing_keys.json
supabase gen signing-key --algorithm ES256 --append
chmod 600 supabase/signing_keys.json
```

Supabase Auth signs every login token with the ES256 key in `supabase/signing_keys.json`. Git
ignores the file, because anyone with the key can sign tokens.
[ADR 0037](docs/adr/0037-es256-signing-keys.md) records why the key is ES256.

Start the stack. The first start downloads the images:

```bash
supabase start
```

On a new database, `supabase start` applies every migration of `supabase/migrations/`. On a
running stack, `supabase migration up` applies the new ones.

`supabase start` prints the URLs and the publishable key. Request a sign-in code with the
publishable key:

```bash
curl -X POST http://127.0.0.1:54321/auth/v1/otp \
  -H "apikey: <publishable key>" \
  -H "Content-Type: application/json" \
  -d '{"email": "you@example.com"}'
```

Open the mail viewer at <http://127.0.0.1:54324>. The mail holds a 6-digit code and a link to
`/auth/confirm` on the site URL. Supabase allows a new code for the same email once a minute.
[ADR 0038](docs/adr/0038-sign-in-mail-with-code-and-link.md) records why the mail holds both.

The public keys for the token check are at <http://127.0.0.1:54321/auth/v1/.well-known/jwks.json>.

The `api` crate checks login tokens with `SupabaseTokenVerifier`. Its integration test signs in a
test user on the local stack and checks the token. CI starts no Supabase, so the test carries
`#[ignore]`. Run it with the secret key that `supabase start` prints:

```bash
SUPABASE_URL=http://127.0.0.1:54321 SUPABASE_SECRET_KEY=<secret key> \
  cargo test -p api --test it -- supabase_token_verifier:: --ignored
```

Stop the stack with `supabase stop`.

## Contributing

See [CONTRIBUTING.md](.github/CONTRIBUTING.md) for guidelines. All contributions are welcome.
