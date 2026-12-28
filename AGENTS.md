# Development Guidelines for This Rust Project

---

## General Rules (For All Code)

### Code Quality

- The Rust version comes from **`rust-toolchain.toml`** at the root. CI and the `Dockerfile` build
  stage use the same version.
- Code must be **properly formatted** (`rustfmt`).
- Dependencies must be **free of known security vulnerabilities** (`cargo audit`).
- Documentation must **build without warnings** (`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --workspace --all-features`).
- Code must **compile without errors** and pass:
  - Linting (`clippy`)
  - Doc linting (every `rustdoc` warning is an error)
  - Unit tests
  - Integration tests
  - Doctests
- Every bug fix ships with a regression test that fails on the old code (see the `testing` skill, "Regression Tests").

### No Scraping

Never parse an HTML page for people to get data, and never add a dependency that does. A page for
people changes its layout without notice, and code that parses it fails or returns wrong data.
Inline XBRL is not such a page: its data has tags under a published standard.

Get data from a machine-readable source: a JSON or XML API, a file listing such as `index.json`, or
the files themselves. To learn whether a file exists, send a `HEAD` request for its URL. If no such
source exists, ask the lead before you write code.

### Codebase-Wide Propagation

When making a change that applies to multiple places (renaming a pattern, replacing a dependency,
migrating an endpoint, fixing a convention), proactively **apply it everywhere in the same pass**. Do not fix
one file and leave identical occurrences in other files for a follow-up PR. Search the entire
codebase for all instances before considering the change complete.

### Open-Closed Principle

A public trait that other code implements is open for extension and closed for modification. This
covers the framework traits, such as `State` and `Transition`, the client traits, such as
`SecClient` and `RateLimiter`, and the storage ports, such as `ReadRepository`. Before you change
such a trait, check whether a new trait or impl can hold the change.

- Add a new capability as its own trait next to the existing traits.
- Make the new trait a subtrait only if every type with the new capability must also have the
  existing capability. A type that has both today does not count. A subtrait forces each
  implementor of the new trait to implement the existing trait too. For example, every
  `HasResponse` is a `RequestKind`, so `HasResponse` is a subtrait of `RequestKind`. A store can
  list without reading, so `ListRepository` is not a subtrait of `ReadRepository`.
- A marker trait that only combines existing traits, such as `ReadWriteRepository`, is an
  extension. It is allowed.
- Do not move items out of an existing trait to make room for a new trait.
- If a design must modify an existing trait, name the trait and say why an extension cannot work.
  List the implementors and callers that change.
- Do not propose a shape that a later step has to modify again.

The rule covers traits only. A new enum variant or a new method on a struct is not in scope.

Example: `ListRepository` is a standalone trait with its own `Key`, so a caller can list without
`get`, and `ReadRepository` stays unchanged. The marker `ReadListRepository` combines the two
([`repository_listing.md`](storage/design/data_model/repository_listing.md), "The Trait").

### Missing or Wrong Figures

Fixed rules make every figure in the product, from an API or a published data file. No machine learning and no scraping
takes part ([ADR 0195](docs/adr/0195-fixed-rules-make-every-figure.md)). If a figure is missing or wrong, follow the
[`data-quality` skill](.claude/skills/data-quality/SKILL.md).

### Architecture Decision Records

An ADR records one decision that later work must follow, with the facts and assumptions behind it
at its date. It tells a later agent or person why the project took a direction. ADRs live in
`docs/adr/` as `NNNN-<short-description>.md`, and a search of that folder answers "why is the code
like this".

**Check for an ADR when you make a decision, not when a person asks.** When a task makes you choose
between options, run this test before you write the code. If a person questions a choice, run the
test again:

| Write an ADR if one of these holds | Keep it in the design doc, the ticket, or the PR |
| ---------------------------------- | ------------------------------------------------ |
| Another ticket, crate, or run must follow the choice | The choice stays inside one module |
| A reversal costs a migration, stored data, or a public interface | A reversal is one PR |
| The choice rests on a measurement that can go out of date | The choice follows from the code or from a rule of this file |
| The code does not show why one option won, and the options were close or a person questioned the choice (a review agent does not count) | The code shows why one option won, for example in a comment |

If a row of the left column holds, write the ADR, even if a row of the right column also holds.
The test covers decisions about the code and the systems it runs on. A guideline edit needs no
ADR if it sets how agents or people work, or how code is written, such as names or import order.
This file or the skill that holds the rule is its record.

- If the test says ADR, write the ADR in the PR that first acts on the decision. A decision from a
  ticket without a PR, such as a SPIKE, gets its ADR in the first PR that changes the code. If the
  choice is already on `main`, write the ADR in the PR where a person questions it.
- An ADR has no approval step. The agent or person who makes the decision writes the ADR, names
  who decided, and ships it in the PR. Never ask a person to accept an ADR.
- If the test is unclear, write the ADR.
- A design doc explains how the code works. An ADR explains why one option won. Link from the
  design doc to the ADR. Do not copy the decision into the design doc.
- Never rewrite an ADR on `main`. Add an amendment to it, or write a new ADR that supersedes it.
  Before the merge, fix the ADR in the PR that adds it.

The **[`adr` skill](.claude/skills/adr/SKILL.md)** holds the template and the procedure. Read it
before you write or amend an ADR.

### Documentation

- Public items in libraries **must include docstrings** (`///`).
- All implementation changes must be **reflected in documentation**, including:
  - Docstrings
  - Design documents (if applicable, e.g., mermaid diagrams)
- **Documentation must be version controlled**.
- **Describe the current state.** Every kind of documentation, such as rustdoc, comments, design
  documents, READMEs, and skills, says what an item is and does now. It never says what the item
  or a cited standard replaced, or what changed from an earlier version. Commits and PRs hold that
  history. If a decision behind the change passes the test in "Architecture Decision Records",
  record it in an ADR, and link the ADR from the design doc. A `.rs` file names no ADR. To learn
  why the code is as it is, read the current docs and the ADRs.
  [`DOCUMENTATION.md`](DOCUMENTATION.md), "Temporal references", gives examples.
- **Date each external link.** Each link to a page outside the repository names the date you read
  the page: `([Title](https://…), accessed YYYY-MM-DD)`. So does each link to a ticket or a pull
  request. [`DOCUMENTATION.md`](DOCUMENTATION.md), "External Links and References", holds the
  rule.
- **Use the business terms of [`GLOSSARY.md`](GLOSSARY.md).** [`DOCUMENTATION.md`](DOCUMENTATION.md),
  "General Principles", holds the rule.
- **Refer to [`DOCUMENTATION.md`](DOCUMENTATION.md) for the full documentation guidelines** — how to structure module, item, and error docs; when to include `# Sections`; intra-doc link and doc-test conventions; and the wording style to follow. Consult it whenever writing or reviewing documentation.

### Writing Style

All English text this project produces must be plain and readable on the first pass. This covers
chat replies, documentation, comments, commit messages, PR descriptions, error strings, design
documents, tickets, and the skills themselves.

The full rules live in the **[`plain-english` skill](.claude/skills/plain-english/SKILL.md)**. Read
it before writing prose of any length. The non-negotiable core:

- Sentences of 20 words at most for instructions, 25 for explanations.
- Active voice. Simple tenses. `can`, `will`, `must` — not `should`, `may`, `might`, `could`.
- One word per concept, used the same way in the whole document. No synonym rotation.
- Condition before command: "If the build fails, read the log."
- No phrasal verbs, no semicolons, no filler, no adjectives that claim quality instead of showing it.
- State what something does, not how it feels. Give an instruction, a fact, a number, or a mechanism.

**This style layer is cross-cutting and takes precedence over the wording in any other skill.** Other
skills decide what to write and in which structure; `plain-english` decides how the words read. When
a template inside another skill contains wordy or promotional text, fix the wording and keep the
structure. Out of scope: code, identifiers, quoted errors, vendored text, and generated files.

---

## Import Order Conventions

Group and order all Rust imports as follows:

1. **Standard Library Imports** — `std::*` first
2. **External Crate Imports** — third-party crates (e.g., `serde`, `tracing`)
3. **Internal Crate Imports** — `crate::*` and `super::*` last

Within each group, order alphabetically by path. Separate groups with a single blank line.

After the final line of imports, module declarations (`mod foo;`) can be made. Public re-exports (`pub use foo::Bar;`) should follow module declarations.

**Example:**

```rust
use std::collections::HashMap;
use std::fmt;

use pretty_assertions::assert_eq;
use serde::Deserialize;

use crate::traits::state_machine::State;
use super::context_data::ContextData;
```

---

## Error Naming Conventions

### Error Types

**Adjective-First Pattern** (for describing the *state* of something):

- Format: `Invalid[Noun]`, `Missing[Noun]`, `Unexpected[Noun]`
- Examples: `InvalidCikFormat`, `InvalidSecResponse`, `MissingOutput`

**Failed-First Pattern** (for describing *failed actions*):

- Format: `Failed[Action/Noun]`
- Examples: `FailedClientCreation`, `FailedRequestExecution`
- Avoid: `[Action]Failed`

**General Guidelines:**

- Keep error names concise but descriptive
- Be consistent within the same error domain or module
- Prefer specific names over generic ones

### Error Display Format

Error messages follow a consistent chaining convention:

- **Chaining errors** (wrapping an inner error): Use `Caused by:` to link to the next error in the chain. Do **not** wrap the inner error in quotes — it formats itself.
- **Leaf errors** (the root cause, no inner error): Two forms depending on whether the error is self-describing:
  - **With `Reason:`** — when the error carries a free-form explanation that isn't obvious from the error name alone: `[InvalidJson] Failed to parse JSON body, Reason: 'unexpected EOF at position 4096'`
  - **Without `Reason:`** — when the structured fields already say everything: `[MissingTopLevelKey] Required key 'facts' not found in response`

**Format pattern:**

- `[ErrorName] High-level description, Caused by: {inner_error}` — for errors that wrap another error
- `[ErrorName] High-level description, Reason: '{detail}'` — for leaf errors describing the root cause

No periods between segments — commas separate the description from `Caused by:` or `Reason:`. Every error segment must have a `[BracketedName]` prefix.

Quotes go around the free text after `Reason:`. A wrapped error after `Caused by:` never takes quotes.

**Every segment adds a fact.** A layer prints a segment only if the segment adds a fact: an action,
an object, a cause, or an ID. A layer that adds no fact passes its inner error through:

- Mark the variant `#[error(transparent)]`. Its `Display` prints the inner error, and its `source()`
  returns the source of the inner error.
- If `thiserror` cannot express the layer, write `Display` and `source()` by hand that do the same.
- Keep the type, its derives, and its `From` and `TryFrom` conversions. `Display` and `source()`
  change. Rewrite each test that downcasts `source()` to the inner type.
- Give the layer the docstring sentence that `DOCUMENTATION.md` ("Pass-Through Errors") requires.

A pass-through layer prints no segment, so every segment that prints still has a `[BracketedName]`
prefix. A caller that walks `source()` meets each printed segment once. The walk meets the layer in
place of its inner error, so a downcast of `source()` to the inner type does not match. To reach the
inner type, match on the layer. At a layer that holds its inner error as text, the walk ends.

A layer with a kind, such as `BackendError`, passes a wrapped error through only if the text of the
wrapped error already names that kind. Otherwise the kind is a fact, and the layer prints it.

A wrapping error names its action, for example "Failed to store the document". It does not repeat
a fact that an outer segment prints. For example, `StreamError` prints the state name, so a state
error does not print it again.

**Example chain** (one segment per line here, one line in the log):

```text
[StreamError][…] 'state_failed' in 'Store Notes Archive',
Caused by: [FailedDocumentWrite] Failed to store the document,
Caused by: [FailedFilesystemOperation] Filesystem operation failed, Reason: 'Failed to write, no storage space', Path: '…'
```

Five layers in this chain add no fact, so they pass through and print no segment: `StateMachine` and
`StateError` above `FailedDocumentWrite`, and `FailedDocumentStorage`, its `FailedBackend` reason,
and `BackendError` below it.

Use `thiserror` with `#[error("...")]` and `#[source]` for deriving `Display` and `Error` on error types.

**Never use `Debug` formatting (`{:?}`) in error `Display` implementations.** Debug output is Rust-internal, unstable across versions, and produces format-dependent strings (e.g., `["foo", "bar"]` from `Vec::fmt`) that downstream code cannot reliably parse. Instead, implement `Display` on wrapper types to produce a stable, human-readable format. If a field is a collection, create a newtype with an explicit `Display` impl that formats it deterministically.

---

## Library Code

### Testing

- Write a **comprehensive unit test suite** for all implemented code.
- Write **integration tests** where applicable.
- Include **doctests** where useful.
- Use **pretty assertions** (via `pretty_assertions` crate).
- Follow the **"Arrange, Define, Act, Assert"** pattern:
  - **Arrange**: Set up the test environment, and bind the input of the code under test to a named variable. In review, an inline input is a 🟣 nit (see the `testing` skill, "Arrange the Input")
  - **Define**: Define expected result (usually `expected_result`)
    - Write the value out, so the reader sees the output without running code in their head. Do not compute it with `map`, `collect`, or a loop. In review, a computed expected result is a 🟣 nit (see the `testing` skill, "Show the Expected Result")
  - **Act**: Execute code under test, capture result (usually `result`)
    - Use `Result<T, E>` for error handling
  - **Assert**: Verify results
    - Use `assert_eq!`, `assert_ne!`, or `assert!(condition)`
    - If the test checks a value, compare it with `assert_eq!(result, expected_result)`. Compile-time tests, tests that check only that an operation completes, and `#[should_panic]` tests need no `assert_eq!`. In review, an `assert!` on a check of the result, as in `assert!(result.is_none())`, is a 🟣 nit (see the `testing` skill, "Compare the Value")
    - **IMPORTANT**: Write **EXACTLY ONE** assertion per test function (`assert_eq!`, `assert_ne!`, or `assert!(...)`). The three kinds of test in the `testing` skill, "Compare the Value", need none
- Unit tests go in the same file as the code under a `#[cfg(test)]` module.
- Test function names are `snake_case`. `when` names a condition, `for` names a subject.
  - A test with a real condition reads `should_<behavior>_when_<condition>`.
    Example: `should_return_false_when_state_has_not_computed_the_output`.
  - A test named after its subject reads `should_<behavior>_for_<subject>`.
    Example: `should_store_company_facts_for_sp500_companies`.
  - A compile-time trait test has no condition, so it reads `should_<check>_for_<type>`.
    Example: `should_implement_auto_traits_for_backend_error`.
  - Names can be verbose — clarity over brevity.
- Integration tests go in `tests/it/` of the crate, each file as a module of `tests/it/main.rs`.
  So the crate builds one integration test binary, `it`. A test that sets its own
  `#[global_allocator]` is the exception: it stays its own binary in `tests/`
  ([ADR 0135](docs/adr/0135-one-integration-test-binary-per-crate.md)).
- `.expect()` messages must explain **why the operation should not fail** in that context:
  - Bad: `.expect("should work")`
  - Good: `.expect("Given a valid hardcoded CIK, the creation of a CIK object should always succeed")`
  - Capitalize the first word. Do **NOT** end with a period.

#### Fast Tests

Tests follow the F.I.R.S.T. rules of *Clean Code*, chapter 9: fast, independent, repeatable,
self-validating, and timely. Tests run in two tiers. The PR lane must run on every PR. The
end-to-end tier must run nightly.

- A unit test runs in milliseconds. It reads no file, opens no socket, starts no process, and
  builds its input in memory.
- A test that reads or decompresses a fixture corpus, or calls a service, is an end-to-end test.
  It must run nightly, never on the PR lane.
- A PR that changes neither the SEC client nor a file with live tests must merge without an answer
  from the live SEC. CI runs the live tests on a PR only for a path in `LIVE_PATHS` of `ci.yaml`, or
  for the label `full-ci`.
- A critical rule has unit tests on the PR lane. An end-to-end test adds coverage, but it never
  guards a rule alone.
- CI must report every PR-lane test over 1 s and fail one over 5 s.
- While you work, test only the modules that you change. This is the quick check, for example
  `cargo nextest run -p xbrl --all-features --lib core::share_total::`. Do not start the local run
  after each edit. Start it before the PR. If you have a concrete reason to expect a break in
  another module or crate, start it earlier.
- Before an agent opens a PR, it runs the PR lane plus every end-to-end test that needs no service,
  once. This is the local run. Its command is `python3 scripts/affected.py test`.
  `.config/nextest.toml` holds the profiles of the tiers. The end-to-end tier has two: `live` for
  the tests that call the live SEC or another live service, and `e2e` for the others
  ([ADR 0133](docs/adr/0133-test-tiers-and-a-nightly-end-to-end-run.md)).
- The local run and the PR lane test only the affected crates: each crate with a changed file, and
  each crate that depends on it. `scripts/affected.py` selects them from the files that differ from
  the merge base with `origin/main`. A change to a file that forces a full run, such as
  `Cargo.lock`, selects the whole workspace. The job `changes` of CI calls the same script, so both
  select the same crates and run the same commands. Only the nextest profile differs: `default`
  locally, `ci` in CI. `--crates all` tests the whole workspace
  ([ADR 0137](docs/adr/0137-affected-only-tests-from-one-python-script.md)).
- The Test Plan of the PR names the command of the local run and its result line.

The `testing` skill, "Test Tiers", says how to place a test in a tier.

---

## Application Code

### Logging

- Use **structured logging** in application code only (not in libraries).
- Logs must:
  - Be formatted as **JSON**
  - **Avoid sensitive data** (passwords, API keys, PII)
  - Use the correct log level:
    - `info`: Regular application state
    - `debug`: Development-level details
    - `warn`: Unexpected but non-breaking situations
    - `error`: Critical issues

### Structured Logging Format

All logs must be JSON with exactly **five required fields**:

- **`level`**: `info`, `debug`, `warn`, or `error`
- **`timestamp`**: ISO 8601 UTC (e.g., `2024-10-12T14:30:00Z`)
- **`event`**: `snake_case` singular noun identifier for the event type
- **`message`**: Human-readable summary of what happened
- **`context`**: Nested object with arbitrary key-value pairs for additional state

**Example:**

```json
{
  "level": "info",
  "timestamp": "2024-10-12T14:30:00Z",
  "event": "user_authentication_success",
  "message": "User successfully authenticated",
  "context": {
    "user_id": "12345",
    "session_id": "abc-xyz-789",
    "ip_address": "192.168.1.100"
  }
}
```

### Logging Infrastructure

- Use `log` crate as a **facade**
- Use `tracing` crate as the **implementation backend**

---

## Deployment

Every binary that runs in a container is a static binary. [ADR 0002](docs/adr/0002-static-binaries.md)
records the decision, the measured options, and the fallback.

- **Build** with `cargo zigbuild --release --locked --target x86_64-unknown-linux-musl`. zig is
  the linker.
- **Run** on `gcr.io/distroless/static-debian13`, as user `10001:10001`.
- **One container runs one binary.** The root `Dockerfile` has one shared build stage and one final
  stage per binary (`--target <binary>`). Never add a second `Dockerfile`. Never put two binaries
  into one image.
- **TLS goes through `rustls`.** Never add a dependency that links OpenSSL or `native-tls`, or that
  needs a system library at runtime. If you add a dependency, run `cargo tree -i openssl-sys`. It
  must find no package.
- **Allocate with mimalloc on x86_64.** Each binary that runs in a container sets `mimalloc::MiMalloc` as its
  `#[global_allocator]` under `#[cfg(target_arch = "x86_64")]`. The allocator of musl makes the
  memory of a run with many threads grow
  ([ADR 0103](docs/adr/0103-mimalloc-in-the-static-binaries.md)).
- **Compile data in.** Distroless has no shell. If a binary needs data such as time zones, compile
  it in, as `jiff` does with its feature `static`, so the binary does not depend on the files of
  the image ([ADR 0047](docs/adr/0047-jiff-for-dates-and-time-zones.md)).
- **Fallback:** if a binary cannot build static, use `gcr.io/distroless/cc-debian13` with a glibc
  build on a `trixie` stage, and name the reason in the PR.

---

## Commit Guidelines

```sh
<type>[<scope>]: <short summary>

[<commit body>]

[<footer>]
```

### Commit Types

- **`feat`**: Adds new functionality
- **`fix`**: Fixes bugs (including linting errors)
- **`refactor`**: Improves existing code without adding functionality
- **`style`**: Formatting/indentation changes only (no logic changes)
- **`perf`**: Performance-focused refactoring
- **`test`**: Adds or modifies tests
- **`doc`**: Documentation-only changes
- **`ci`**: CI pipeline configuration changes
- **`cd`**: CD pipeline configuration changes
- **`build`**: Build system or dependency changes (e.g., `Cargo.toml`)
- **`revert`**: Reverts a previous commit
- **`chore`**: Routine maintenance not affecting app logic, CI/CD, or build output

`.claude/` holds tooling for agents, such as skills, routines, and settings. It is not product code. A commit that changes only `.claude/` has the type `chore`, never `feat`, `fix`, or `doc`. A commit that also changes product code takes the type of the product change.

### Scope (Optional)

- Package, service, or module name
- Examples: `feat(auth): add user login validation`

### Short Summary

- Imperative mood ("add", not "added")
- Under 72 characters

### Commit Body (Optional)

- Explain **why**, not what
- Separate from summary with a blank line

### Footer (Optional)

- Reference issues or breaking changes
- Use when relevant for context

**Example Commit:**

```text
fix: prevent racing of requests

Introduce a request id and a reference to latest request. Dismiss
incoming responses other than from latest request.

Remove timeouts which were used to mitigate the racing issue but are
obsolete now.

Reviewed-by: Z
Refs: #123
```

---

## Branching & PR Size

This project uses **trunk-based development**: `main` is always releasable, and work reaches it
through short-lived branches that merge quickly.

### Branch Policy

- **One ticket → one branch → one PR.** Branch from the latest `main`.
- **Target 2 days; 5 days maximum.** A branch that cannot merge within a work week was scoped
  too large — split the remaining work into a follow-up ticket and merge what is done.
- **Rebase or merge `main` daily.** Divergence is what makes integration painful.
- **Delete the branch after merge.** Never stack new work on already-merged history.

### Branch Naming

Name a branch `<type>/<short-description>`:

- **`<type>`** — one of the commit types above (`feat`, `fix`, `refactor`, `chore`, `test`, `doc`, …).
- **`<short-description>`** — a few kebab-case words describing the *functionality*, short enough to
  read at a glance. A noun phrase (`error-hierarchy`) or a verb phrase (`bump-clippy-lints`) — both
  are fine; clarity is what matters.

Do **not** encode ticket IDs, nor a slug of the ticket title, in the branch name — the PR links the
ticket. The name describes *what the branch does*, kept short.

Examples: `feat/storage-scaffold`, `feat/repository-port`, `fix/rate-limiter-backoff`,
`refactor/error-hierarchy`, `chore/bump-clippy-lints`.

### PR Size Budget

Review quality collapses on large diffs — defect detection per line drops sharply once the
reviewer can no longer hold the change in their head. **PR size is a correctness concern, not a
matter of taste.**

- **Target ~200 reviewable LoC; 400 is the hard ceiling.**
- **Reviewable LoC** = hand-written code a human must reason about. It **excludes** generated
  scaffolding, lockfiles, test fixtures and snapshots, vendored code, and pure moves/renames
  with no behavioral change.
- **Documentation and design docs are budgeted separately from code.** Reviewing prose is a
  different activity than reviewing logic; do not let a large doc crowd out the code budget, or
  vice versa. A doc has **no hard line ceiling**, but past **~400 lines changed** the PR must
  include a short **reading guide**: which sections are new vs. moved, which carry decisions, and
  what specifically needs scrutiny. Length is not what makes prose hard to review — not knowing
  where to focus is; the reading guide is what a reviewer needs and slicing prose is not.

**Work is committed to this budget at ticket creation, not at PR time** — see the Linear skill's
"Ticket Sizing" section for the sizing test and how to split a ticket. Slicing once the code
exists is when it costs the most.

### Exceeding the Ceiling

An oversized PR is permitted **only with a declared exception** in the PR description, stating:

1. **Why it cannot be split** — e.g. a rename that must land atomically to keep `main` compiling.
2. **How to review it** — commit-by-commit ordering, which files carry the real logic, and what
   is mechanical.

A silently oversized PR is itself a defect in the PR. If the answer to (1) is weak, split it.

### Before Opening a PR

The line budget misses a second way a PR becomes too much to review: a diff can sit well under
200 lines and still overwhelm a reviewer when it bundles separable concerns or embeds many open
decisions at once. Run this scope gate **before** opening — splitting after a reviewer flags the
bloat is the reactive, expensive path.

- **One-sentence scope test.** State the PR's purpose in a single sentence. If it needs an "and",
  it is more than one PR — "scaffold the crate *and* settle the doc conventions *and* fix an
  unrelated import order" is three.
- **Mechanism before convention.** A code skeleton and the docs or guideline edits that introduce
  a *new* convention do not ship together. Land the code with minimal docs, then refine contested
  prose in a follow-up. Convention debates are where review rounds multiply.
- **No unrelated fixes.** A fix noticed in passing — an import order, a typo in another module —
  rides its own PR, never the feature's.
- **Stack, don't pile.** For genuinely sequential work, open a short stack of small PRs, each
  reviewable in one sitting, rather than one PR that grows across review rounds.

---

## Pull Request Creation

**Open the PR without asking.** This rule is the explicit standing permission of the owner. If a
task changes the repository, commit the work and push the branch. If the branch has no open PR,
open one against `main`. If the branch has an open PR, push to it and open no new PR. Then run the
`pr-iterate` skill until a review finds nothing new. A CI job that an `@claude` comment starts runs
no `pr-iterate`: it pushes and reports in its own comment, and merges nothing.

**Merge the PR without asking.** This rule is also the standing permission of the owner. When
`pr-iterate` reaches its Step 8 and the required check `ci (ubuntu-22.04)` is green on the head,
squash-merge the PR and report to the owner. If the brief says "report, do not merge", report the
PR as ready and stop. The `main` branch requires an approving review,
and no one approves the PR of an agent. The merge passes through the admin bypass of the owner's
token, so GitHub logs it as a bypass. Never merge a PR in these cases:

- It has a red check, or an open 🔴 or 🟡 finding. `pr-iterate`, Step 8, says when a finding is
  closed.
- It carries the GitHub label `needs-human`. A routine can remove the label that it added itself, if
  its file says so.
- Its ticket carries `pr-only` or `needs-human` ("Agent Labels on Tickets").

A merge to `main` starts CD, which builds the images and applies `deploy/tofu/` in `development`.
This deploy to dev needs no question. If the PR changes or removes a resource in `deploy/tofu/`
that holds data, such as a bucket, a BigQuery dataset or table, or the image registry, ask the
owner before you merge. CD stops a delete of a bucket or the registry, but not of a dataset or a
table.

Open a PR only when the task changes files in the repository. A ticket whose output lives outside
the repository gets no PR. For example, a SPIKE that ends in a Linear document reports its findings
there.

When creating a pull request, always use the repository's PR template located at
`.github/pull_request_template.md`. Fill in all sections:

1. **Description** — what changed and why
2. **Related** — link to tickets, issues, or prior PRs
3. **Type of change** — check the appropriate box
4. **Test Plan** — how was this tested, how can a reviewer verify. It names the command of the
   local run and its result line (see "Fast Tests")
5. **Checklist** — confirm guidelines are followed

Never use a freeform PR body or a different structure.

---

## Working on Your Own

An agent works from its brief and does not wait for the owner. It decides each open choice alone,
records the reason in the PR description or in an ADR, and names the choice in its report.

An agent asks the owner first only for these actions:

- A deploy to prod.
- A deletion of stored data, in dev or in prod.
- An action that costs money, such as a BigQuery query or a cloud job in dev. The deploy to dev
  that CD starts after a merge is not such an action ("Pull Request Creation").

If a brief forbids an action, the brief wins. If a skill asks before an action, such as the reopen
of a PR in `pr-iterate`, the skill wins. If a skill opens with a questionnaire, an agent that runs
from a brief answers it from the brief and the code, and asks nothing.

### Agent Labels on Tickets

The Linear label group `AGENT` says how far an agent can take a ticket alone. A ticket holds at
most one label of the group. The levels, from the lowest to the highest:

| Label | What an agent can do alone |
| ----- | -------------------------- |
| `needs-human` | Nothing. A person decides first. A comment on the ticket names the decision |
| `pr-only` | Build the ticket, open the PR, and finish the review loop. A person merges |
| `agent-ready` | Everything up to and including the merge into `main` |

- **No label:** no scheduled routine starts the ticket. An agent that a person asks to work on it
  follows that request and "Pull Request Creation".
- **Only a person raises the level**, removes `needs-human`, or sets `pr-only` or `agent-ready` on a
  ticket without a label. An agent can lower the level, and says why in a comment. It never
  removes the last label of the group. A routine can set a label on a ticket it creates, if its file
  says so.
- **On `pr-only`**, add the GitHub label `needs-human` to the PR when you open it. On a PR,
  the label blocks only the merge, and the review loop goes on. Only a person removes it there.
  To let the agent merge, the person sets the ticket to `agent-ready` and removes this label.
- **If you are blocked**, or the next step needs the owner, set the ticket to `needs-human` and
  comment what you need and the label it had before. To let the agent go on, the person sets that
  label again, or removes `needs-human` if there was none. Decide every other open choice alone.
- **Read the label before you start**, and name it in the PR description, such as "Agent label:
  `agent-ready`" or "Agent label: none". A later session never changes a recorded label. Read the label
  again right before you merge. If a person lowered or removed it since the start, or you cannot
  read it, do not merge.
- No label replaces a question that "Working on Your Own", "Pull Request Creation", or a skill
  requires, such as the one before a deploy to prod.

The `linear` skill holds the label IDs.

---

## PR Review Guidelines

### Review Budget & Rubber-Stamping

An approval asserts that you checked the change. It is not a courtesy, and "looks good to me"
without a per-item verdict is not a review.

- **Review in sittings of at most ~400 LoC.** Concentration and defect detection degrade
  measurably beyond that. Split a large review across sittings rather than skimming it in one.
- **Never approve what you did not read.** If you reviewed only part, say which part, and
  approve only that scope — or ask for a split.
- **Review against the Definition of Done, not against vibes.** The ticket's DoD lists
  verifiable assertions; the PR's Test Plan says how to check them. Confirm each item holds.
  This chain — **DoD → Test Plan → per-item verdict** — is what makes an approval mean something.
- **Requesting a split is always legitimate.** A PR over the ceiling with no declared exception
  must be sent back to be sliced, however good the code is. Reviewability is part of done.
- **Raise the finding you are unsure about.** Put it in the list with the uncertainty stated,
  rather than silently deferring to the author.

### Review Stance

Start from the assumption that the PR contains at least one defect, gap, or unjustified decision.
Interrogate the change rather than affirm it. "No material issues" is a valid result, but only
after all four passes below run and the review states the residual risk. Never invent a finding to
fill an empty list. Never approve by silence: a review that finds nothing still names what it
verified and what risk remains.

A review does not interrupt to ask. It never calls `AskUserQuestion` and never waits for an
answer: when a skill below opens with a questionnaire, read the skill for its rules and take the
diff as the scope. An uncertain finding still goes in the list, with the uncertainty stated.

On a pull request the review job restores `.claude/` from the base branch and parks
the PR's copy in `.claude-pr/`. Apply the rules from the copy each pass below links. When
the PR changes a file there, review the version in `.claude-pr/`.

### Review Passes

Run four passes in this order: code, tests, documentation, wording. On the first review of a PR,
run all four. On every later round, run the code pass in full, then run the test, documentation,
and wording passes on the files that changed since the commit the last review named. When no
earlier review names one, or the commit it names is not reachable from `HEAD`, use the full diff
against `origin/main` and say that you did.

**Pass 1 — Code.** Apply the "Review Budget & Rubber-Stamping", "Code Quality Review",
"Performance", "Correctness & Safety", and "Security" sections. Report:

1. **Summary** — 2-3 bullets on what the change does.
2. **Verdict chain** (required) — follow the chain DoD → Test Plan → per-item verdict. For each DoD item,
   state whether the diff proves it, and how you checked. Name anything you did not verify. If the
   PR links no ticket, use its Test Plan. If it carries no Test Plan, use the stated Type of
   change. Say which one you used.
3. **Adversarial pass** — list the edge cases, error paths, and concurrency or ordering assumptions
   the author most likely did not test. State which are covered and which are not.

**Pass 2 — Tests.** Apply the [`testing` skill](.claude/skills/testing/SKILL.md) in Review mode and
the "Testing Review" section below. A test that passes for a reason unrelated to the property it
names is a 🔴 finding. For each `compile_fail` doctest the PR adds or changes, state why it fails
today, and say whether you compiled it or read it.

**Pass 3 — Documentation.** Apply the [`documentation` skill](.claude/skills/documentation/SKILL.md)
in Check mode against [`DOCUMENTATION.md`](DOCUMENTATION.md) and the "Style & Documentation" and
"Documentation Consistency" sections below.

Report excess, not only absence. Documentation that repeats the signature, restates the code, or
explains a decision the reader cannot act on is a finding, and the fix is a deletion. Quote the
lines to delete.

Budget: this applies to Rust files. For each Rust file in the diff, count the documentation lines
it adds. Lines `DOCUMENTATION.md` requires never count: the what-sentence, the module template,
`# Errors`, `# Panics`, field docs, `# Examples`, and doctest bodies.

- When the count is higher than the code lines the same file adds, report it and name the lines.
- When the file adds no code, use the deletion test above instead.
- When the PR changes no Rust file, there is no budget.

**Pass 4 — Wording.** Apply the [`plain-english` skill](.claude/skills/plain-english/SKILL.md),
which picks its mode from the destination of the text. Read the changed files, the PR description,
and the commit messages in the diff you reviewed. Report the sentence and the rewrite.

### Findings

Report one list for all four passes. Reference the specific file and line.

- 🔴 Bug, security, correctness, or a guard that passes for the wrong reason (must fix)
- 🟡 Improvement, performance, design, or documentation excess (fix or justify)
- 🟣 Nit (optional)

For each 🔴 and 🟡, give a concrete failure scenario (inputs → wrong result, or reader → wrong
conclusion), then a code block with the fix. End the review by naming the commit you reviewed.

### Code Quality Review

- Readability and maintainability
- Flag duplicated code
- Functions should be focused and not overly long
- Follow single responsibility principle
- Follow the **Open-Closed Principle** (see "Open-Closed Principle"). A 🟡 finding is a change to a
  public trait that other code implements, where an extension can hold the change. A subtrait whose
  implementors can lack the existing capability is also a 🟡 finding.
- Avoid side effects in functions
- Naming must follow **Ottinger's Naming Rules** (reveal intent, be pronounceable, avoid encodings)
- Code must follow the **Step-Down Rule** (higher-level concepts first, details later)

### Performance

- Flag inefficiencies; avoid premature optimization

### Correctness & Safety

- Spot potential bugs and edge cases
- Verify sufficient error handling

### Security

- Identify insecure practices (e.g., hardcoded secrets)
- Flag outdated or vulnerable libraries

### Style & Documentation

- Ensure style conventions are followed
- Check for meaningful comments and docstrings

### Documentation Consistency

- Check that the documentation matches the code behavior
- Check that the conventions are in line with the project's documentation guidelines inside [`DOCUMENTATION.md`](DOCUMENTATION.md)
- Cross-check code changes against `README.md`, API docs, and inline examples
- Flag when function names, parameters, or behaviors change but docs are not updated
- Ensure new features or breaking changes are properly documented

### Testing Review

- Confirm sufficient test coverage
- Suggest missing edge cases or error condition tests
- Verify tests follow **"Arrange, Define, Act, Assert"** pattern
- Verify each test has **EXACTLY ONE** assertion, except the three kinds of test in the `testing` skill, "Compare the Value"
- Unit tests in same file; integration tests in `tests/it/`, as modules of `tests/it/main.rs`

### What NOT to Do

- Avoid nitpicks on trivial formatting, in any language
- Do not raise whitespace, line breaks, or anything else `cargo fmt` and `cargo clippy` own
- Do not suggest unnecessary rewrites if code is clear and correct
- Do not enforce rules outside these guidelines, [`DOCUMENTATION.md`](DOCUMENTATION.md), and the
  `testing`, `documentation`, and `plain-english` skills

---

## Skills

### What Is a Skill

A skill is a domain-specific knowledge bundle that loads into the agent's context only when relevant work is triggered. Skills live in `.claude/skills/{name}/SKILL.md` within the project's plugin structure.

### What Belongs in a Skill vs. Elsewhere

| Content | Location | Loaded |
| ------- | -------- | ------ |
| Universal dev rules (all crates) | AGENTS.md | Always |
| Domain knowledge for specific crate work | .claude/skills/{name}/SKILL.md | On trigger |
| Large reference data (lookup tables), few-shot examples, and examples taken from the codebase | .claude/skills/{name}/references/*.md | On demand |
| Live external data queries | MCP tools / WebFetch | Runtime |
| Project decisions, status, strategy | .claude/memory/ | Session |
| Prompts of scheduled, unattended sessions | .claude/routines/*.md | At run time |

### When to Create a Skill

Create a skill when:

- The knowledge is needed only for a specific subset of project work
- The content is substantial enough to waste context budget if always loaded
- The domain has procedures, invariants, or reference data that reduce hallucination
- The domain knowledge is expected to create meaningfully higher quality outputs

Do NOT create a skill when:

- The rule applies to all code universally → put it in AGENTS.md
- The content is a one-off decision → use memory
- You need to execute actions or query live systems → use a tool (MCP)
- The guidance is trivial or obvious from the code → neither

### Adding a New Skill

1. Create `.claude/skills/{name}/SKILL.md` with frontmatter (name, description, version)
2. Write procedures and decision rules in the body
3. Put lookup data, few-shot examples, and examples taken from the codebase in
   `.claude/skills/{name}/references/` as separate markdown files. `SKILL.md` keeps the rules and
   points to the reference file
4. Add staleness headers to reference files. The minimum is `last-verified` and `update-frequency`; add `source` to say where the data comes from. Only add domain-specific fields when they apply (e.g. `taxonomy-year` for the xbrl skill) — do not carry them into skills with no such taxonomy.
5. If reference content derives from source code, note the source file in the header
6. If a reference file holds few-shot examples or examples taken from the codebase, its first
   paragraph says three things:
   - The file is a snapshot of the date in `last-verified`.
   - The file is a full list, or it is not.
   - Where an example differs from the rules of `SKILL.md`, the rules decide.

   A lookup table or a quoted standard needs no such paragraph.
7. Consider adding a **Self-Improvement** section if the skill covers a domain that evolves through usage (templates, conventions, examples). This section instructs the agent to propose updates to the skill when the user corrects or refines a pattern during use.

**Minimal SKILL.md example:**

```markdown
---
name: my-skill-name
description: >
  Use when [trigger conditions — what the user is working on or asking about].
version: 0.1.0
---

# Skill Title

## Purpose

[One paragraph: what domain knowledge this provides and why it matters.]

## Procedures

[Step-by-step rules and decision procedures for the domain.]

## Critical Invariants

[What must never be violated.]

## Authoritative Sources

- [Source name and URL or file path for live lookup]
```

### Best Practices

- Skills are auto-discovered — avoid cataloging other skills inside a skill (references to prerequisite or next-step skills are fine)
- SKILL.md is for procedures and decision rules, not raw data dumps
- Reference files are for lookup data, few-shot examples, and examples taken from the codebase
  that the agent consults during specific tasks
- **Rules in `SKILL.md`, examples in `references/`.** A rule stays true when the code changes. An
  example taken from the codebase drifts. In `references/`, the header dates the example, and the
  first paragraph says how far it holds. So a new crate or a moved file makes the example out of
  date, not the rule
- Include "Authoritative Sources" section with URLs for live lookup when references are insufficient
- Include staleness instructions so the agent knows when to prompt for updates
- **Keep authoritative data as-is in terms of content.** When including external reference data (e.g., taxonomy files, standards documents), store it in its original form or a lossless format conversion. Do not rewrite, summarize, or reinterpret authoritative content — this avoids translation drift and ensures the skill always reflects the source of truth exactly
- **Self-improvement sections** — for skills that encode conventions, templates, or workflows that evolve through team usage, add a "Self-Improvement" section at the end. This instructs the agent to ask the user whether corrections or refinements should be captured back into the skill: a rule goes in `SKILL.md`, an example goes in `references/`. Good candidates: naming patterns, few-shot examples, new variants, checklist items discovered during use. Not every skill needs this — static reference data or fixed procedures do not benefit from it.

---

## Routines

A routine is a scheduled task that starts a fresh cloud session on a fixed schedule, such as the
Linear backlog grooming. Each routine of this repository has one file in `.claude/routines/`.

- **The file holds the routine.** A YAML header holds the name, the scheduled task ID, the
  schedule, the environment, the session, the notifications, the model, and the repositories. The
  body below it is the prompt.
- **The scheduler holds a pointer to the prompt.** The prompt of the scheduled task says: run the
  routine in `.claude/routines/<file>` on `main`. The session reads the file at run time, so a
  merged PR changes the prompt. The header fields still live in the scheduler too.
- **Change a routine through a PR.** If the PR changes a header field, also change the scheduled
  task to match after the merge. The header is the record of what the scheduler holds.
- **One repository, its own routines.** A routine that works on another repository, such as
  `ironcapitaleu/frontend`, lives in that repository. A routine that spans repositories lives in
  `arkad`.
- **Recreate a lost routine from its file.** Create a scheduled task with the fields of the header
  and the pointer prompt.

The **[`routine` skill](.claude/skills/routine/SKILL.md)** holds the file format, the sections of a
prompt, and the rules of an unattended run. Read it before you write or change a routine.

---

## Deviations

If you must deviate from any guideline, **include a code comment** explaining why. Consistency, safety, and clarity are the priorities in this project.

## Reporting

When reporting information to the user, be extremely concise. Sacrifice grammar for the sake of concision. Follow the [`plain-english` skill](.claude/skills/plain-english/SKILL.md).
