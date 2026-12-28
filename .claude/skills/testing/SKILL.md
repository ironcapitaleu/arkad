---
name: testing
description: >
  This skill should be used when the user asks to "review tests", "add tests", "check test coverage",
  "write integration tests", "add boilerplate tests", "review testing strategy", "fix a bug",
  "address a review finding", or needs to write, review, or improve unit tests or integration tests
  for a module, component, package, or crate.
version: 0.5.0
argument-hint: "[module-or-file-path]"
allowed-tools: [Read, Write, Edit, Bash, AskUserQuestion]
---

# Testing Skill

## Purpose

Write, review, and improve tests for any part of the codebase. Covers unit tests (in-file),
integration tests (`tests/it/`), and boilerplate trait-compliance tests. Proactively
suggests meaningful tests and applies boilerplate tests wherever they're missing.

## Context Gathering

If no specific target is provided, gather context automatically:

1. Check recent conversation history — what was just implemented or discussed?
2. Check `git diff` — what files were recently modified?
3. From context, identify the target and suggest options to the user via `AskUserQuestion`

When a target is identified (either from context or user input), reason about:

- **What crate/module is it in?** — `sec`, `xbrl`, `state_maschine`?
- **What kind of item is it?** — struct, trait, enum, state, domain concept?
- **What role does it play?**
  - A state in a state machine → needs state method tests, async compute tests, auto-trait tests
  - A domain concept (value type) → needs construction tests, validation tests, Display tests, auto-trait tests
  - A trait with behavior (async methods, associated types, invariants) → needs unit tests in the trait file using fakes to verify the trait's contract/design
  - A trait that's just bounds (marker traits, `Send + Sync + Debug`) → compile-time only, no fakes needed
  - A struct that implements a trait → tested as a struct; the trait impl is exercised through the struct's own unit tests
  - StateData/Context → needs update tests, reference tests, auto-trait tests
- **Is it Send + Sync?** → add thread-safety boilerplate tests
- **Does it implement Display?** → add Display format verification tests
- **Is it fallible?** → add error path tests for each error variant
- **Does it wrap an external dep?** → suggest integration tests with real impl

Based on this reasoning, suggest what tests to write/review and let the user confirm or adjust.

## Modes

- **Review** — audit existing tests for a module/component, find gaps
- **Write** — add missing tests (boilerplate + meaningful behavioral tests)
- **Integration** — design and implement integration tests for a component or pipeline
- **Compliance check** — verify all structs have the required boilerplate tests

## Conventions

- **Pattern:** Arrange, Define, Act, Assert. The Arrange step binds the input to a named variable. See [Arrange the Input](#arrange-the-input). The Define step writes the expected value out. See [Show the Expected Result](#show-the-expected-result).
- **Exactly ONE assertion per test function** (`assert_eq!`, `assert_ne!`, or `assert!(...)`). Exceptions: compile-time tests, such as auto-trait checks (bounds enforced by compilation), tests that check only that an operation completes (the `.expect(...)` is the check), and `#[should_panic]` tests (the panic is the assertion). See [Compare the Value](#compare-the-value).
- **Naming:** `when` names a condition. `for` names a subject. Pick the clause that fits what follows it.
  - A test with a real condition reads `should_<behavior>_when_<condition>`, as in `should_return_false_when_state_has_not_computed_the_output`.
  - A test named after its subject reads `should_<behavior>_for_<subject>`, as in `should_store_company_facts_for_sp500_companies`.
  - A compile-time trait test has no condition, so it always takes `for`: `should_<check>_for_<type>`, as in `should_implement_auto_traits_for_backend_error`.
  - Name the test after the type it passes to the helper, not after its module or the trait.
  - When two tests in one module differ only by a type parameter, that parameter names the test, as in `should_be_thread_safe_for_validate_cik_format_super_state`.
  - Always snake_case. Verbose names are fine.
- **Location:** Unit tests in same file under `#[cfg(test)]`; integration tests in `tests/it/`, as modules of `tests/it/main.rs`
- **Assertions:** Use `pretty_assertions` (`assert_eq!`, `assert_ne!`)
- **`.expect()` messages:** Explain WHY the operation should not fail in that context. Capitalize the first word. Do **NOT** end with a period
- **No section-label comments:** Avoid `// Arrange` / `// Act` / `// Assert` markers — the structure speaks for itself

### Arrange the Input

Bind the input of the code under test to a named variable, before `expected_result`. The Act line then calls the code on that variable.

The reason is readability. The name says what the input is, and the Act line holds one thing: the call. In real code, a call usually takes named values, so the test reads like a caller.

An inline input is not a defect. It is harder to read, because the reader parses the input and the call in one line. In review, report an inline input as a 🟣 nit.

The rule applies to new and changed tests, and to doctests.

Do this:

```rust
#[test]
fn should_return_unsupported_form_when_sec_string_has_trailing_whitespace() {
    let sec_string = "10-K   ";

    let expected_result = Err(UnsupportedForm::new(sec_string));

    let result = Form::from_sec_str(sec_string);

    assert_eq!(result, expected_result);
}
```

Not this:

```rust
#[test]
fn should_return_unsupported_form_when_sec_string_has_trailing_whitespace() {
    let expected_result = Err(UnsupportedForm::new("10-K   "));

    let result = Form::from_sec_str("10-K   ");

    assert_eq!(result, expected_result);
}
```

The second test has no Arrange step. It repeats the input, and nothing names it.

- If the input takes several steps to build, give each step its own variable, as in `let line = row_line(...);` and then `let text = format!("---\n{line}");`.
- The receiver is part of the input. If the code under test takes no argument, as in `form.to_string()`, bind the receiver, as in `let form = Form::TenK;`.
- Do not hide the call under test in a helper, such as `fn parse_sample() -> Vec<Row>`. The helper removes the Act step. Call the code under test in the Act line.
- A fixture helper that builds the input, such as `test_input()`, is allowed. Bind its result in the Arrange step.

### Show the Expected Result

Write `expected_result` as the value the test expects, so the reader sees the output without running code in their head. Do not compute it with `map`, `collect`, or a loop.

There are two reasons. The first is the same as for the Arrange step: readability. Computed code in the Define step is a second Act step. The second is correctness: a defect in that code can match the same defect in the code under test.

In review, report a computed `expected_result` as a 🟣 nit. The rule applies to new and changed tests, and to doctests.

Do this:

```rust
let filed_date = date(2026, 10, 27);

let expected_result = vec![
    filing_ref("1702744", "0001702744-26-000031", ParsedForm::new(Form::TenK, false), filed_date),
    filing_ref("2113605", "0001213900-26-112626", ParsedForm::new(Form::TwentyF, false), filed_date),
];
```

Not this:

```rust
let expected_result = ["0001702744-26-000031", "0001213900-26-112626"]
    .map(AccessionNumber::new)
    .to_vec();
```

The second test computes `expected_result` from strings with `map`.

- A constructor or a test helper call per value is allowed, as in `filing_ref(...)` or `Cik::new(...)`. It shows one value.
- A helper that returns the whole expected value, as in `fn expected_filings() -> Vec<FilingRef>`, hides it. Write the values in the test.
- `format!` that inserts Arrange variables into a literal is allowed, as in the "Error type" template below.
- If the full value is too long to write, assert on a smaller part of the output, and write that part out in full.
- If the expected value is long but you assert on all of it, you can name it in the Arrange step, as in `let periods_from_2009q1_to_2026_09 = vec![...];`. Then `expected_result` takes that name. The value must stay written out in the test. This needs no deviation comment.
- If the test checks that two paths agree, `expected_result` can be the output of the reference path. Name both paths in the test name, as in `should_hand_every_stream_item_to_the_caller_when_running_to_the_archive`.
- If the test checks that a value passes through unchanged, `expected_result` can be a clone of the input, as in `let expected_result = input.clone();`. If the code wraps the input, wrap the clone in the same constructor, as in `StateError::UnexpectedCik(error.clone())`. Examples are an accessor that returns a stored field, a `From` that wraps an error, and a state whose input stays the same.
  - Name the test so it says the value stays the same, as in `should_not_change_input_data_when_computing_output_data` in `prepare_sec_request`.
  - The input must differ from its `Default` value. Then code that drops the input and returns a `Default` value fails the test.

### Compare the Value

If a test checks a value, end it with `assert_eq!(result, expected_result)`. Do not hide the value in a check inside `assert!`, as in `assert!(result.is_none())` or `assert!(result.is_err())`. A failing `assert_eq!` prints both values. A failing `assert!` prints only the condition.

Three kinds of test check no value, so they need no assertion:

- A compile-time test, such as `implements_auto_traits::<MyType>()`. It passes if it compiles.
- A test that checks only that an operation completes. The `.expect(...)` on the operation is the check, and its message says why the operation cannot fail.
- A test that checks a panic, with `#[should_panic(expected = "...")]`.

For a test that checks a value, follow these rules:

- If the result is an `Option` or a `Result`, write the expected value out: `None`, `Some(...)`, `Ok(...)`, or `Err(...)`. If the expected value is `None`, write `None`. Never compare `is_none()` with a `bool`.
- If only the error matters, compare `.err()` with `Some(...)` of the written-out error, or with `None` for success.
- Compare a check with a `bool` (`let expected_result = true;`) in two cases only:
  - The value has no `PartialEq` or no public constructor, as with `serde_json::Error` and `TryFromIntError`.
  - The value takes more than 10 lines to write out, the test checks only that it is present, and its name says so.
- If part of the value is not stable, such as the position that `serde_json` appends to an error, compare the stable part with `starts_with`, `ends_with`, or `matches!`. Say in a comment which part the test leaves out.
- Use `assert!(condition)` only for these partial matches and for a condition that has no value to compare, such as `elapsed < limit`.

In review, report an `assert!` on a check of the result as a 🟣 nit.

Do this:

```rust
let expected_result = Err(CikError {
    invalid_cik: "12345abcde".to_string(),
    reason: InvalidCikReason::ContainsNonNumericCharacters,
});

let result = Cik::new(cik_str);

assert_eq!(result, expected_result);
```

Not this:

```rust
let result = Cik::new(cik_str);

assert!(result.is_err());
```

## Test Tiers

`AGENTS.md`, "Fast Tests", holds the rules of the two tiers, the time limits, and the local run.
This section says how to apply them.

### Place a Test in a Tier

Ask what the test does when it runs, not where its file is.

| The test | Tier |
| -------- | ---- |
| Builds its input in memory and calls a function | PR lane, unit test |
| Calls a trait through a fake | PR lane, unit test |
| Lives in `tests/`, builds its input in memory, and runs in milliseconds | PR lane, integration test |
| Lives in `tests/`, reads one fixture file (plain or `.gz`), and runs in milliseconds | PR lane, integration test |
| Reads or decompresses the fixture corpus, such as every Notes filing of the fixture set | End-to-end |
| Measures memory, such as with `dhat` | End-to-end |
| Calls a service that CI starts, such as the GCS emulator or Postgres | End-to-end, marked `#[ignore]` |
| Calls a live service, such as the SEC API | End-to-end, profile `live`, marked `#[ignore]` |

A test that calls a service carries `#[ignore = "..."]`, as "Tests that call a service: use `#[ignore]`"
below says. Then the local run leaves it out, because the local run needs no service. An
end-to-end test that needs no service carries no `#[ignore]`, so the local run covers it.

`.config/nextest.toml` lists the end-to-end tests that call no live service in the `default-filter`
of the profiles `ci` and `e2e`. A filter selects an integration test by its module in the binary `it`, such as
`binary(=it) & test(/^silver_run::/)`. If you add an end-to-end test as a module of `it`, add
`test(/^<module>::/)` to both filters. If it sets its own `#[global_allocator]`, add
`binary(=<name>)`. Otherwise the PR lane runs it and fails it at 5 s.

The profile `live` lists the modules whose ignored tests call a live service. If you add a live test,
put it in a file that holds only live tests, such as `daily_filings_live.rs`. If the file is new, add
its module to the filter of `live`, and the file to `LIVE_PATHS` in `.github/workflows/ci.yaml`. Never
add it to `e2e`: `AGENTS.md`, "Fast Tests", says which PRs must merge without the live SEC.

### Run the Tests of a Change

While you work, run the quick check: the tests of each module that you change.

| You change | Quick check |
| ---------- | ----------- |
| A module of a library | `cargo nextest run -p <crate> --all-features --lib <path>::` |
| A module of a binary | `cargo nextest run -p <crate> --all-features --bin <binary> <path>::` |
| An integration test, or code that one covers | `cargo nextest run -p <crate> --all-features --test it <module>::` |
| A doctest | `cargo test -p <crate> --all-features --doc <path>` |

- `<path>` is the module path in the crate, such as `core::share_total`. The filter matches a part
  of the test path, so a short name such as `fact` also selects other modules.
- Keep `--all-features`. Without it, the build leaves out a module behind a feature, such as
  `lease::gcs` of `storage`. A filter such as `lease::` then passes without the tests of that module.
- The check skips each `#[ignore]` test and still passes. The reason in the attribute names what the
  test needs.
- If you can start the service, such as Postgres, the GCS emulator, or the local Supabase stack,
  start it. Set its variables. Then add `--run-ignored all`.
- If the service is live, such as the SEC, never add that flag. `nextest` starts one process per
  test, and the SEC rate limit holds only inside one process. When the change is complete, run the
  command in the docs of the test file once.
- Read the number of tests in the result line. If it is 0, the filter is wrong, or every test of the
  module is `#[ignore]`.

The quick check tests no other module of the crate, and it compiles no crate that depends on it. So
it finds no break there. Before the PR, do the local run.

`python3 scripts/affected.py test` is the local run. It tests the crates of the change and each
crate that depends on them, as the PR lane does. Run the whole workspace with `--crates all`.

- If a test reads a file outside its crate folder, such as `deploy/workflows/`, a change to that
  file still tests the crate: the script selects the whole workspace for a path outside every
  crate. Do not add such a path to `NO_RUST_PATHS`.
- If a new file can change the build or the tests of every crate, add it to `FULL_RUN_PATHS` in
  `scripts/affected.py`, with a test in `scripts/test_affected.py`.
- If you change `scripts/`, run `python3 -m unittest discover -s scripts`. The job `changes` runs
  these tests on every PR.

### Guard a Critical Rule on the PR Lane

A critical rule is a rule whose break gives wrong data, such as the balance sheet identity or a
roll-up check. Before you write an end-to-end test for such a rule, write unit tests that build the
input in memory and check the rule.

Example: `xbrl/tests/it/acceptance_balance_sheet_identity.rs` decompresses every Notes filing of the
fixture set, resolves each with all rules, and runs the roll-up checks, in one test on one thread.
It takes 36 to 39 s in a debug build, so it is an end-to-end test. The unit tests in
`xbrl/src/core/roll_up_check.rs` build a series in memory and guard the identity on the PR lane.

### Review

- A new unit test that reads a file is a 🟡 finding. So is a new PR-lane test that reads the fixture
  corpus, opens a socket, or starts a process. The fix builds the input in memory, or moves the
  test to the end-to-end tier.
- A critical rule that only an end-to-end test guards is a 🔴 finding. The fix adds unit tests on
  the PR lane.

## Boilerplate Tests (apply to ALL domain types and state structs)

Every domain type and state struct should include compile-time trait compliance tests (auto traits like `Send`/`Sync`/`Unpin` and derived traits like `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash`, `Ord` where applicable):

```rust
const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
#[test]
const fn should_implement_auto_traits_for_my_type() {
    implements_auto_traits::<MyType>();
}

const fn implements_send<T: Send>() {}
const fn implements_sync<T: Sync>() {}

#[test]
const fn should_implement_send_for_my_type() {
    implements_send::<MyType>();
}

#[test]
const fn should_implement_sync_for_my_type() {
    implements_sync::<MyType>();
}

#[test]
const fn should_be_thread_safe_for_my_type() {
    implements_send::<MyType>();
    implements_sync::<MyType>();
}

const fn implements_sized<T: Sized>() {}
#[test]
const fn should_be_sized_for_my_type() {
    implements_sized::<MyType>();
}

const fn implements_hash<T: std::hash::Hash>() {}
#[test]
const fn should_implement_hash_for_my_type() {
    implements_hash::<MyType>();
}

const fn implements_partial_eq<T: PartialEq>() {}
#[test]
const fn should_implement_partial_eq_for_my_type() {
    implements_partial_eq::<MyType>();
}

const fn implements_eq<T: Eq>() {}
#[test]
const fn should_implement_eq_for_my_type() {
    implements_eq::<MyType>();
}

const fn implements_partial_ord<T: PartialOrd>() {}
#[test]
const fn should_implement_partial_ord_for_my_type() {
    implements_partial_ord::<MyType>();
}

const fn implements_ord<T: Ord>() {}
#[test]
const fn should_implement_ord_for_my_type() {
    implements_ord::<MyType>();
}

const fn implements_debug<T: std::fmt::Debug>() {}
#[test]
const fn should_implement_debug_for_my_type() {
    implements_debug::<MyType>();
}

const fn implements_clone<T: Clone>() {}
#[test]
const fn should_implement_clone_for_my_type() {
    implements_clone::<MyType>();
}

const fn implements_unpin<T: Unpin>() {}
#[test]
const fn should_implement_unpin_for_my_type() {
    implements_unpin::<MyType>();
}
```

**When to apply:** For every new type in `shared/` and every state Input/Output/Context, add
Send/Sync/Unpin checks. Add `Hash`/`Eq`/`Ord`/etc. checks only when the type implements those traits.
If you see a type without these tests, add them proactively.

## Fakes

### What is a Fake

A fake is a minimal implementation of a trait that returns fixed, predictable responses.
Fakes decouple unit tests from real external systems (network, file I/O, timers) and
allow testing the trait's contract in isolation.

### Where to put them

Fakes live in the crate's test fixtures directory. For the `sec` crate: `sec/src/lib/tests/fixtures/sample_{concept_name}/`.

Example structure:

```text
sec/src/lib/tests/fixtures/
├── sample_http_client/
│   ├── sample_inner_client/
│   │   ├── always_succeeding.rs
│   │   └── always_failing.rs
│   └── sample_sec_client/
│       └── always_succeeding.rs
├── sample_request/
└── sample_response/
```

### How to define a Fake

A fake implements the trait with fixed behavior. No logic, no state mutation — just
return a predetermined value.

```rust
#[derive(Debug, Clone, PartialEq)]
pub struct AlwaysSucceedingHttpClient;

#[async_trait]
impl InnerClient for AlwaysSucceedingHttpClient {
    type Request = ();
    type Response = String;
    type Error = String;

    async fn execute_request(&self, request: Self::Request) -> Result<Self::Response, Self::Error> {
        Ok(format!("Simulated success response for request: {:?}", request))
    }
}
```

### Naming conventions

- **Low-level trait fakes:** `Always{Behavior}{ConceptName}` (e.g., `AlwaysSucceedingHttpClient`, `AlwaysFailingHttpClient`, `AlwaysReadyRateLimiter`)
- **Domain-level trait fakes:** `Fake{ConceptName}` with behavior in module names (e.g., `FakeSecClient` in `always_succeeding.rs`)

### When to create a Fake

- When a trait has async methods that would hit external systems
- When you need to test error handling paths (always-failing variant)
- When a state or component takes a trait as a dependency (via Context)

### When NOT to create a Fake

- For value types with no trait abstraction — test them directly
- For traits that are only compile-time bounds (marker traits)
- When an integration test with the real implementation is more appropriate

### How and where to use Fakes

Fakes are used in **unit tests for traits** — never in integration tests.
Integration tests use the real implementation against real systems.

Fakes live in `tests/fixtures/` and are imported where needed. A single fake can be
used across multiple trait tests.

```rust
// In a state's test module — use fake client to test compute logic
fn test_context() -> ExecuteSecRequestContext {
    ExecuteSecRequestContext::new(FakeSecClient::new())
}

#[tokio::test]
async fn should_compute_output_data_when_client_succeeds() {
    let mut state = ExecuteSecRequest::new(test_input(), test_context());

    let expected_result = Ok(());

    let result = state.compute_output_data_async().await;

    assert_eq!(result, expected_result);
}
```

## Unit Test Patterns

### Value type — happy path + error path

```rust
#[test]
fn should_create_valid_cik_struct_when_numeric_string_with_ten_digits_is_passed() {
    let cik_str = "1234567890";

    let expected_result = "1234567890";

    let result = Cik::new(cik_str)
        .expect("CIK creation should always succeed with hardcoded ten digit value");

    assert_eq!(result.value(), expected_result);
}

#[test]
fn should_fail_when_given_cik_str_that_contains_non_numeric_chars() {
    let cik_str = "12345abcde";

    let expected_result = Err(CikError {
        invalid_cik: "12345abcde".to_string(),
        reason: InvalidCikReason::ContainsNonNumericCharacters,
    });

    let result = Cik::new(cik_str);

    assert_eq!(result, expected_result);
}
```

### Error type — verify Display output

```rust
#[test]
fn should_format_display_as_expected_when_reason_is_too_long() {
    let invalid_cik = "123456789012345";
    let reason = InvalidCikReason::MaxLengthExceeded {
        cik_length: invalid_cik.len(),
    };
    let cik_error = CikError::new(reason, invalid_cik);

    let expected_result = "[CikError] Invalid CIK, Reason: 'CIK cannot exceed 10 digits. Got: '15'', Input: '123456789012345'";

    let result = cik_error.to_string();

    assert_eq!(result, expected_result);
}
```

### Error chain — verify the printed chain

Assert the full chain, from the outermost error to the leaf, as one literal. A layer that passes
through prints no segment, so the literal shows which layers add a fact. See `AGENTS.md` ("Error
Display Format").

```rust
#[test]
fn should_print_only_the_segments_that_add_a_fact_when_a_store_write_fails() {
    let state_name = "Store Notes Archive";
    let write_error = WriteError::conflicting_write("Key 'a.json' is taken");
    let error = StateError::FailedDocumentWrite(FailedDocumentWrite::new(
        state_name,
        FailedDocumentStorage::from(write_error),
    ));

    let expected_result = "[FailedDocumentWrite] Failed to store the document, Caused by: [ConflictingWrite] Document conflicts with a stored document, Reason: 'Key 'a.json' is taken'";

    let result = error.to_string();

    assert_eq!(result, expected_result);
}
```

### StateData — update tests

```rust
#[test]
fn should_update_state_data_when_update_contains_values() {
    let mut data = test_input();
    let update = InputUpdaterBuilder::default()
        .field_name("updated_value")
        .build();

    let expected = &TestInput::new("updated_value");

    StateData::update_state(&mut data, update)
        .expect("Given a non-empty update, updating state data should always succeed");
    let result = data.state();

    assert_eq!(result, expected);
}

#[test]
fn should_leave_state_data_unchanged_when_empty_update() {
    let mut data = test_input();
    let empty_update = InputUpdaterBuilder::default().build();

    let expected = &test_input();

    StateData::update_state(&mut data, empty_update)
        .expect("Given an empty update, updating state data should always succeed");
    let result = data.state();

    assert_eq!(result, expected);
}
```

### Trait-based (with fakes)

```rust
#[tokio::test]
async fn should_return_expected_success_response_for_fake_sec_client() {
    let client = FakeSecClient::new();
    let request = ();

    let expected_result = Ok(String::from("Simulated success response for sec request: ()"));

    let result = client.execute_sec_request(request).await;

    assert_eq!(result, expected_result);
}
```

## Integration Tests

### When to write integration tests

- A component wraps a real external system (HTTP client, file system)
- A pipeline end-to-end flow needs verification
- Rate limiting or timing behavior needs validation
- Cross-state transitions need real data verification

### Structure

Each crate builds one integration test binary, `it`. Its tests live in `tests/it/`, one module per
component or concern. `tests/it/main.rs` declares each module:

```
sec/tests/it/
├── main.rs                 # mod reqwest_client; mod sec_client; ...
├── reqwest_client.rs       # HTTP client against mock.codes
├── sec_client.rs           # SEC client against SEC EDGAR
├── sec_response.rs         # Response parsing with real data
└── pipeline_coverage/      # Module of several files
    ├── mod.rs
    ├── builder.rs
    └── constants.rs
```

To add a test file, create `tests/it/<name>.rs` and add `mod <name>;` to `tests/it/main.rs`. A test
in it has the path `<name>::<test>`. [Run the Tests of a Change](#run-the-tests-of-a-change) holds the
command that runs one module.

A binary holds one `#[global_allocator]`. A test that sets its own, such as a peak-memory test,
stays its own binary in `tests/`, as `sec/tests/series_plan_peak_memory.rs` does.

### External dependencies documentation

Every integration test file must include a module-level `//!` docstring that lists its external
dependencies — endpoints, live APIs, or real-world conditions it relies on. This makes it
immediately clear what can cause failures unrelated to code changes.

```rust
//! # Reqwest Client Integration Tests
//!
//! Validates that the [`InnerClient`] impl for `reqwest::Client` correctly propagates
//! HTTP status codes from real endpoints.
//!
//! ## External Dependencies
//!
//! - `mock.codes` — Canned HTTP status code responses
```

**Proactive propagation:** When migrating an endpoint (e.g., replacing `httpbin.org`), search
ALL integration test files for that endpoint and migrate them in the same pass. Do not leave
stale endpoints in other files to be caught later.

### Preferred external test endpoints

When integration tests need a live HTTP endpoint, prefer these (in order of reliability):

- **`mock.codes/{status}`** — status code responses (`text/plain`). Lightweight, reliable.
- **`jsonplaceholder.typicode.com`** — JSON responses with proper `application/json` content type.
- **`example.com`** — HTML responses with `text/html` content type. IANA-maintained, stable.

Avoid `httpbin.org` — it frequently returns 502/503 in CI environments.

### Tests that call a service: use `#[ignore]`

Tests that call a service, such as a rate-limited live API, must be marked `#[ignore]` with a reason:

```rust
#[tokio::test(flavor = "multi_thread")]
#[ignore = "Hits the live SEC API for all S&P 500 CIKs (~3 minutes)"]
async fn should_store_company_facts_for_sp500_companies() {
    // ...
}
```

Add a module-level docstring explaining how to run ignored tests:

```rust
//! # Pipeline Coverage Integration Test
//!
//! ## Running
//! ```sh
//! cargo test -p sec --test it -- pipeline_coverage:: --ignored --nocapture --test-threads=1
//! ```
```

### When NOT to use `#[ignore]`

- Tests that need no service, such as a test that reads the fixture corpus. The local run must
  cover them (see [Test Tiers](#test-tiers))
- Tests that validate logic without I/O

### Integration test example — rate limiter timing

```rust
#[tokio::test]
async fn should_pace_requests_to_configured_rate_when_acquiring_permits() {
    let limiter = Arc::new(GovernorRateLimiter::new(10));
    let num_requests = 5;

    let start = Instant::now();
    for _ in 0..num_requests {
        limiter.acquire().await;
    }
    let elapsed = start.elapsed();

    let expected_minimum_ms = 400;

    let result = elapsed.as_millis() >= expected_minimum_ms;

    assert!(
        result,
        "Expected at least {expected_minimum_ms}ms for {num_requests} requests at 10 req/s, got {}ms",
        elapsed.as_millis()
    );
}
```

### Integration test example — real HTTP client

```rust
#[tokio::test]
#[ignore = "Calls the live service mock.codes"]
async fn should_return_ok_status_code_when_request_is_valid() {
    let client = test_client();
    let url = "https://mock.codes/200";
    let request_url = reqwest::Url::parse(url)
        .expect(&format!("The hardcoded URL `{url}` should always be valid"));
    let request = Request::new(reqwest::Method::GET, request_url);

    let expected_result = reqwest::StatusCode::OK;

    let result = client
        .execute_request(request)
        .await
        .expect(&format!("A request to the URL `{url}` should always succeed"))
        .status();

    assert_eq!(result, expected_result);
}
```

### Integration test example — pipeline coverage with threshold

```rust
#[tokio::test(flavor = "multi_thread")]
#[ignore = "Hits the live SEC API for must-pass companies (~10 seconds)"]
async fn should_succeed_for_must_pass_companies() {
    let sec_client = SecClient::default();
    let ciks: Vec<&str> = MUST_PASS_CIKS.iter().map(|(cik, _)| *cik).collect();
    let stream_results: Vec<_> = futures_util::stream::iter(ciks.iter())
        .map(|cik| {
            let client = sec_client.clone();
            async move {
                (*cik, Pipeline::builder().cik(*cik).sec_client(client).build().run().await)
            }
        })
        .buffer_unordered(10)
        .collect()
        .await;

    let expected_result: Vec<String> = vec![];

    let result: Vec<String> = stream_results
        .iter()
        .filter_map(|(cik, r)| {
            r.as_ref().err().map(|e| {
                let name = lookup_must_pass_name(cik);
                format!("{name} (CIK {cik}): {e}")
            })
        })
        .collect();

    assert_eq!(result, expected_result);
}
```

## Regression Tests

If you fix a bug in code, add a regression test in the same change as the fix. This rule covers a
bug that a reviewer finds, a bug that a user reports, and a bug that you find yourself. If this
skill loads for a bug fix, apply only this section and Conventions. Skip the rest of the skill.

1. Write a test that fails on the code before the fix.
2. Prove that the test fails. Undo the code change and keep the test. Run the test and confirm that
   it fails. Then restore the code change.
3. Name the test after the behavior that the fix restores, not after the bug.
4. If a review found the bug, name the test in your reply to that review.

A fix without a test that fails on the old code is not done. Example: in a review round of #246,
the skip rule of `FilesystemRepository::persist` compared only `sha256`, so stale metadata stayed on
disk. The fix added `should_replace_the_metadata_when_the_stored_metadata_holds_another_document_type_version`,
and that test fails if the skip compares only `sha256`.

## Proactive Behavior

When reviewing or writing tests:

1. **Apply boilerplate tests everywhere** — if a struct exists without auto-trait tests, add them without asking
2. **Suggest meaningful behavioral tests** — based on the component's public API:
   - Happy path for each public method
   - Error path for each fallible method
   - Edge cases (empty input, max values, unicode, whitespace)
   - Display formatting verification
3. **Suggest integration tests** when a component:
   - Wraps an external dependency
   - Is part of a pipeline
   - Has timing/ordering semantics
4. **Inquire with the user** about:
   - What inputs/outputs are most critical to verify
   - Which edge cases are most likely in production
   - What failure scenarios have been observed before
5. **Proactively propagate** — when fixing a test pattern in one file, search for all similar
   files with the same gap and fix them all in one pass

## Self-Improvement

After completing a testing session where the user corrected or refined a pattern:

1. Ask: "Should I update the testing skill with this pattern?"
2. If yes, update the relevant section (examples, conventions, checklist) in this SKILL.md.
3. Apply after user approval.

Examples of things worth capturing:
- New test patterns that emerged (e.g., a better way to test async streams)
- Corrections to the boilerplate (e.g., "we stopped testing PartialOrd for this type")
- Integration test patterns that proved valuable
- Few-shot examples that drifted from actual code — update them
- New tests that make good few-shot examples — add them
- Tests where the user had to correct the agent — add as examples to prevent repeating mistakes

Also periodically review: do the existing few-shot examples still match the codebase?
If not, update them. If a new test is a better or complementary example, add it.
The examples are authoritative guidance — they must reflect reality.

**AGENTS.md takes priority.** If this skill diverges from AGENTS.md, AGENTS.md wins. When
updating this skill, check AGENTS.md for conflicts and resolve in favor of AGENTS.md.

**Proactive divergence detection.** When working on tests, if you suspect existing tests in the
codebase diverge from the guidelines, fix them proactively without waiting to be asked.

This keeps the skill growing from real usage rather than speculation.
