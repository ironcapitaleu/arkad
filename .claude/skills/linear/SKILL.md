---
name: linear
description: >
  This skill should be used when the user asks to "create a linear issue", "add a ticket",
  "make a linear ticket", "create a SPIKE", "create a FEATURE ticket", "list my issues",
  "search linear", "update a ticket", "comment on a ticket", or needs to interact with Linear in
  any way (creating, reading, updating, searching, or commenting on issues).
version: 0.5.1
argument-hint: "[create|list|search|get|update|comment] [details]"
allowed-tools: [Read, Write, Edit, Bash, AskUserQuestion, mcp__Linear__save_issue, mcp__Linear__get_issue, mcp__Linear__list_issues, mcp__Linear__list_teams, mcp__Linear__list_projects, mcp__Linear__list_issue_labels, mcp__Linear__list_comments, mcp__Linear__save_comment]
---

# Linear Issue Management Skill

## Purpose

Create, read, update, and search Linear issues for the State-machine team. All issues follow
a consistent template structure with typed labels, user stories, and definition-of-done checklists.

All ticket text this skill writes — titles, user stories, and Definition of Done items — follows
the `plain-english` skill.

## Team & Workspace

- **Team:** State-machine
- **Team ID:** `2f641ff7-6c29-4aa7-9bc5-659ff838e4ad`
- **Team Key:** STA

## Issue Type Philosophy

Each issue type exists for a specific reason in the development workflow:

| Type | Purpose | Preconditions | Outputs |
| --- | --- | --- | --- |
| **SPIKE** | Reduce ambiguity. Research a topic so that a later implementation ticket can be written with clear, concrete requirements. | Unclear requirements, multiple possible approaches, or unfamiliar technology. | A findings document linked in the ticket. A recommendation for how to proceed. |
| **FEATURE** | Implement new functionality. Requirements should already be reasonably clear (often from a preceding SPIKE). | Clear acceptance criteria. Design docs or SPIKE findings available. | Working code, tests, PR merged. |
| **REFACTOR** | Restructure existing code without changing external behavior. | Code works but is hard to maintain, extend, or understand. | Same behavior, better structure. |
| **IMPLEMENTATION** | General implementation that doesn't fit FEATURE (e.g., wiring, integration, infra). | Requirements known. | Working code, tests, PR merged. |
| **ONBOARDING** | Structured learning path for team members to get productive. | New team member or new technology area. | Completed reading/exercises. |
| **DOCS** | Improve documentation quality and consistency. | Docs are missing, outdated, or inconsistent. | Updated documentation. |
| **TEST** | Add or review test coverage. | Code exists but tests are missing or inadequate. | Test suite improvements. |
| **FRONTEND** | UI/frontend implementation or changes. | Design or requirements available. | Working UI, tests, PR merged. |
| **DATABASE** | Data layer work: schemas, migrations, queries, storage design, database infrastructure. | Data model or storage requirements known. | Schema/migration/query changes, tests, PR merged. |
| **DESIGN** | Architectural/design work producing diagrams or specs. | System needs to be designed before implementation. | Design documents, diagrams. |

### The SPIKE → FEATURE Pipeline

SPIKEs exist to **de-risk** implementation. The pattern is:

1. **SPIKE** — research, compare approaches, write findings, make a recommendation
2. **FEATURE** — implement the recommendation with clear acceptance criteria

SPIKEs always link to their related implementation ticket. FEATURE tickets that were preceded
by a SPIKE link back to it for context.

## Issue Types (Labels)

| Label | Title Prefix | Priority (typical) |
| --- | --- | --- |
| FEATURE | `[FEATURE]` | High (2) |
| SPIKE | `[SPIKE]` | High (2) |
| REFACTOR | `[REFACTOR]` | Medium (3) |
| IMPLEMENTATION | `[IMPLEMENTATION]` | High (2) |
| ONBOARDING | `[ONBOARDING]` | High (2) |
| DOCS | `[DOCS]` | High (2) or Medium (3) |
| TEST | `[TEST]` | Medium (3) |
| FRONTEND | `[FRONTEND]` | Medium (3) |
| DATABASE | `[DATABASE]` | High (2) |
| DESIGN | `[DESIGN]` | High (2) |
| (none) | (no prefix) | Varies |

`IMPLEMENTATION` is a title prefix and a label group. Linear refuses the group as a label. See
"Label IDs" for the label an `[IMPLEMENTATION]` ticket takes.

### Priority Scale

| Value | Label | Meaning |
| --- | --- | --- |
| 1 | Urgent | Blocking other work, needs immediate attention |
| 2 | High | Important, on the critical path, default for most tickets |
| 3 | Medium | Should be done but not blocking, backlog-worthy |
| 4 | Low | Nice to have, do when time permits |

## Title Format

Titles follow: `[PREFIX] Descriptive Title`

Use backtick-quoted code names where appropriate:

    [FEATURE] `ExecuteSecRequest` as Third Sub-`State` of `Extract`
    [SPIKE] Design a Rate Limiter for `Extract` `SuperState`
    [DOCS] Documentation Consistency
    [ONBOARDING] Rust Programming Concepts - Async Rust
    [FEATURE] `Transition` from `Extract<ValidateCikFormat>` to `Extract<PrepareSecRequest>`

**Exception:** Basic user tickets have NO prefix — just the descriptive title.

## Ticket Sizing — One Ticket, One Reviewable PR

A ticket is where work is **committed to a size**. Slice here, before code exists — splitting
later, at PR time, is when it costs the most.

**The rule: one ticket → one branch → one PR that fits the review budget** (~200 reviewable LoC,
400 ceiling; branch lives 2 days, 5 at most — see AGENTS.md "Branching & PR Size"). A ticket that
cannot merge inside that window is too big, regardless of how coherent it feels.

### Sizing Test — apply before creating the ticket

- Can this merge to `main` within ~2 days of starting?
- Does it yield a single coherent PR a reviewer can hold in their head?
- Is it independently valuable, or at minimum independently *safe*, to merge?
- Does its Definition of Done fit in a handful of checkable items?

Any "no" → split it.

### How to Split

Split so each piece is complete on its own and the next one builds on it — every ticket can
merge independently. Common orderings:

| Split | Example |
| --- | --- |
| The type, then its users | the `Lei` / `CompanyId` newtype, then the code that consumes it |
| The contract, then the implementation | freeze the traits (DESIGN), then scaffold them (FEATURE) |
| The port, then the adapter | the `ApiKeyRepository` port, then its Postgres adapter |
| The scaffold, then the logic | the generated `State` skeleton, then `compute_output_data` |
| The happy path, then the edge cases | the core flow, then error / retry / edge-case handling |

Prefer **sequenced sub-tickets with explicit blocking links** over one ticket carrying a long
checklist. Group them as sub-issues under a parent when they share a single goal.

> A checklist with fifteen items is a roadmap wearing a ticket's clothes. Put the roadmap in the
> parent (or a comment on the SPIKE) and cut the pieces as their own tickets.

## Cognitive Load — Write for the Two Readers

Every ticket is read by two people who do not have your current context. Write for both:

1. **The outsider** — generally familiar with the project, has never seen this ticket. They must
   grasp *what* and *why* from the ticket body alone, without reading code or asking you.
2. **The returning developer** — you, back after two weeks away, resuming an "In Progress"
   ticket. They must pick up without re-deriving where things stood.

### For the outsider — the ticket body

- **State the why, not only the what.** What triggered this? What stays broken without it?
- **Link, don't recap.** Point at design docs and predecessor tickets under "Related Design
  Documents" instead of restating their content.
- **Define terms on first use,** or link the doc that does. No unexplained internal shorthand.
- **Keep it scannable** — the point should land in under a minute.

### For the returning developer — the state-of-play comment

**When a ticket is "In Progress" and work pauses — end of day, end of week, before time off —
leave a state-of-play comment.** The body states the goal; this comment states the *position*:

- What is done, and where — branch, PR number, commit
- What is next, concretely — the immediate next action, not the remaining epic
- What is blocked or undecided, and what would unblock it
- Anything surprising discovered so far

This is the single artifact that makes an "In Progress" ticket resumable cold. Keep one current
comment rather than appending a new one each time, so the latest position is easy to find.

## Issue Templates

### FEATURE Template

```markdown
## **User Story:**

As a …,

I want to …,

so that … .

## **Description:**

/

## Definition of Done:

- [ ] …
- [ ] …
- [ ] The Software Development Guidelines outlined [here](<https://www.notion.so/Arkad-Software-Development-Guidelines-214cfe3cc9fb809082a0d15d3e6036cc>) are followed

## **Related Design Documents:**

/

## **Additional Notes:**

/

---
```

### REFACTOR Template

```markdown
## **User Story:**

As a …,

I want to …,

so that … .

## **Description:**

/

## Definition of Done:

- [ ] …
- [ ] …
- [ ] Make sure the Software Development Guidelines outlined [here](<https://www.notion.so/Arkad-Software-Development-Guidelines-214cfe3cc9fb809082a0d15d3e6036cc>) are followed

## **Related Design Documents:**

/

## **Additional Notes:**

/

---
```

### IMPLEMENTATION Template (General)

```markdown
## **User Story:**

As a …,

I want to …,

so that … .

## **Description:**

/

## Definition of Done:

- [ ] …
- [ ] …
- [ ] Follow the Software Development Guidelines outlined [here](<https://www.notion.so/Arkad-Software-Development-Guidelines-214cfe3cc9fb809082a0d15d3e6036cc>)

## **Related Design Documents:**

/

## **Additional Notes:**

/

---
```

### SPIKE Template

```markdown
## **User Story:**

As a developer,

I want to …

so that I can implement … .

## **Description:**

This SPIKE ticket is related to the implementation ticket [STA-XXX](url).

## Definition of Done:

- [ ] Review …
  - [ ] …
  - [ ] …
- [ ] Write a document (e.g., Linear document) containing the findings of this research.
  - [ ] Summarize these review findings and discuss potential alternatives (if they exist) on a very high level. Discuss pros and cons for each approach.
  - [ ] Based on the summary, make a recommendation as to how … should be ideally implemented.
  - [ ] Link the created written document in the "Link to Findings" section in this ticket

## **Additional Notes:**

/

## **Link to Findings:**

/
```

### ONBOARDING Template

```markdown
## **User Story:**

As a developer,

I want to …

so that I can be efficiently onboarded and start working productively.

## **Description:**

This ticket is the direct continuation of [STA-XXX](url).

## Definition of Done:

- [ ] Read certain chapters in Rust by Example
  - [ ] …
- [ ] Read chapter X
  - [ ] …
- [ ] Finish the Rustlings Exercises
  - [ ] XX …
- [ ] Read Chapter XX of Rust Notes
  - [ ] …

## **Additional Notes:**

/

---
```

### DOCS / TEST / FRONTEND / DATABASE / DESIGN Templates

These types do not have a dedicated description template. Use the **BASIC USER TICKET**
description structure below and adapt it to the specific needs of the issue.
The title prefix still applies (e.g., `[DOCS] ...`, `[TEST] ...`).

### BASIC USER TICKET Template (no prefix)

```markdown
## **User Story:**

As a …,

I want to …,

so that … .

## **Description:**

/

## Definition of Done:

- [ ] …
- [ ] …

## **Additional Notes:**

/

---
```

## Few-Shot Examples

### Example 1: SPIKE (STA-124)

**Title:** ``[SPIKE] Design a Rate Limiter for `Extract` `SuperState` ``
**Priority:** High (2)
**Label:** SPIKE

```markdown
## **User Story:**

As a developer,

I want to make sure that I have configurable global rate limiting across `StateMachine` runs

so that I can run ingestion pipelines at maximum throughput.

## **Description:**

This SPIKE ticket is related to the implementation ticket [STA-125](https://linear.app/state-machine/issue/STA-125/feature-implement-controllable-rate-limiting-for-extract-superstate).

## Definition of Done:

- [ ] Review how to best implement a Rate Limiter for our State Machine Executions
  - [ ] Review if and what libraries are needed for this
    - [ ] Is there a built-in `tokio` rate limiter, is it usable for us?
    - [ ] governor - not sure if this will do it instead?
  - [ ] how would they be best integrated into our existing async stream pipeline?
    - [ ] minimal disruptions to the async stream would be ideal
  - [ ] how and where would the rate limiter be initialized?
  - [ ] How about a Queue-based rate limiter, like the token bucket vs leaky bucket?
    - [ ] Compare the two and when each is preferred, and what you would suggest for our use case
- [ ] Review also how to best test the rate limiter
  - [ ] e.g., via timed integration tests or whatnot
- [ ] Also note or review limitations of this rate limiting strategy and how it could be implemented in a distributed fashion
- [ ] Does it make sense to remove `buffer_unordered(3)` once we have the rate limiter?
- [ ] Write a document (e.g., Linear document) containing the findings of this research.
  - [ ] Summarize these review findings and discuss potential alternatives (if they exist) on a very high level. Discuss pros and cons for each approach.
  - [ ] Based on the summary, make a recommendation as to how rate limiting should ideally be implemented with minimal disruptions to our async stream implementations for the ETL pipeline
  - [ ] Link the created written document in the "Link to Findings" section in this ticket

## **Additional Notes:**

/

## **Link to Findings:**

/
```

### Example 2: FEATURE (STA-74)

**Title:** ``[FEATURE] `ExecuteSecRequest` as Third Sub-`State` of `Extract` ``
**Priority:** High (2)
**Label:** FEATURE

```markdown
## **User Story:**

As a developer,

I want to implement the `ExecuteSecRequest` `State` of the `Extract` `SuperState`

so that I can continue working on the other Sub-`States` of the `Extract` `SuperState` in the ETL pipeline.

## **Description:**

This is the implementation of the Sub-`State` in the `Extract` `SuperState` that sends the actual request with the `Cik` to the SEC server and gets the company information returned.

Validation of only that the request has been successful will be made at this point. No validation about the structure of the data (?).

## Definition of Done:

- [ ] `ExecuteSecRequest` Sub-`State` implemented
  - [ ] Implement the third Sub-`State` of the `Extract` `SuperState`
  - [ ] Design an `ExecuteSecRequest` as a `State` for the `Extract` `StateMachine`
  - [ ] Implement the `ExecuteSecRequest` `State` according to the Retrieval State design doc
  - [ ] Implement the necessary domain concepts (if needed) inside the `arkad/sec/src/lib/shared/` directory
  - [ ] Implement Error Handling for the `ExecuteSecRequest` `State` according to the existing hybrid error handling model
  - [ ] (If applicable) Adapt the `Extract` `SuperState` and the `main()` function
- [ ] Follow the Software Development Guidelines outlined [here](<https://www.notion.so/Arkad-Software-Development-Guidelines-214cfe3cc9fb809082a0d15d3e6036cc>)

## **Related Design Documents:**

Error Handling: `arkad/sec/design/uml_class_diagram/sec_error_handling.md`

Class diagram (update `StateError` here): `arkad/sec/design/uml_class_diagram/sec_sample_state.md`

State diagram: `arkad/sec/design/state_diagram/sec_state_machine.md`

## **Additional Notes:**

Once this is done, a `Transition` from `Extract<PrepareSecRequest>` to `Extract<ProcessSecRequest>` can be implemented.

---
```

### Example 3: FEATURE — Transition (STA-73)

**Title:** ``[FEATURE] `Transition` from `Extract<ValidateCikFormat>` to `Extract<PrepareSecRequest>` ``
**Priority:** High (2)
**Label:** FEATURE

```markdown
## **User Story:**

As a developer

I want to implement the `Transition` from `ValidateCikFormat` to the `PrepareSecRequest` `State` of the `Extract` `SuperState`

so that I can continue working on the other Sub-`States` of the `Extract` `SuperState` in the ETL pipeline and have a first `Transition` implementation as a baseline for future implementations.

## **Description:**

Implement the `Transition` from `ValidateCikFormat` to `PrepareSecRequest`.

Implement any fixtures if needed.

Implement a first `TransitionError`.

This ticket is a direct continuation of [STA-72](https://linear.app/state-machine/issue/STA-72/feature-preparesecrequestas-second-sub-state-of-extract).

## Definition of Done:

- [ ] `Transition` from the `ValidateCikFormat` to the `PrepareSecRequest` is implemented
  - [ ] `Transition` trait with its methods has been implemented from `ValidateCikFormat` to `PrepareSecRequest`
  - [ ] Implement the necessary domain concepts (if needed) inside the `arkad/sec/src/lib/shared/` directory
  - [ ] Implement Error Handling for the `Transition` according to the existing hybrid error handling model (add/use a `Transition` error)
  - [ ] the main method inside the binary now initializes a `StateMachine` in the `Extract<ValidateCikFormat>` `State` and transfers to `Extract<PrepareSecRequest>` `State` - the logging statements have been adapted
- [ ] Follow the Software Development Guidelines outlined [here](<https://www.notion.so/Arkad-Software-Development-Guidelines-214cfe3cc9fb809082a0d15d3e6036cc>)

## **Related Design Documents:**

Error Handling: `arkad/sec/design/uml_class_diagram/sec_error_handling.md`

State diagram: `arkad/sec/design/state_diagram/sec_state_machine.md`

## **Additional Notes:**

Once this is done, a `Transition` from `Extract<PrepareSecRequest>` to `Extract<ExecuteSecRequest>` can be implemented.

---
```

### Example 4: REFACTOR (STA-90)

**Title:** ``[REFACTOR] `Extract` with Sub-`States` ``
**Priority:** Medium (3)
**Label:** REFACTOR

```markdown
## **User Story:**

As a developer,

I want to be able to ergonomically use `Extract` with all its Sub-`State`s

so that I can use and modify the `Extract` `State` easily.

## **Description:**

This is a refactoring ticket to finalize the implementation work of working on the `Extract` `SuperState` with all its Sub-States.

## Definition of Done:

- [ ] Review the code with respect to (but not limited to) the following aspects. Refactor them if any of these things apply.
  - [ ] Folder Structure and Naming
  - [ ] Idiomatic use of the `builder` pattern as a constructor
  - [ ] Renaming of some redundantly named concepts
  - [ ] Error Types and Error Structure
  - [ ] Check (and refactor) all `.expect(…)` messages
  - [ ] Use dependency injection for new added dependencies
  - [ ] Re-implement and simplify main function for `Extraction` with new implementation
- [ ] Make sure the Software Development Guidelines outlined [here](<https://www.notion.so/Arkad-Software-Development-Guidelines-214cfe3cc9fb809082a0d15d3e6036cc>) are followed

## **Related Design Documents:**

/

## **Additional Notes:**

/

---
```

### Example 5: ONBOARDING (STA-116)

**Title:** `[ONBOARDING] Rust Programming Concepts - Async Rust`
**Priority:** High (2)
**Label:** ONBOARDING

```markdown
## **User Story:**

As a developer,

I want to learn about parallel programming in Rust

so that I can be efficiently onboarded and start working productively.

## **Description:**

This ticket is the direct continuation of [STA-69](https://linear.app/state-machine/issue/STA-69/onboarding-rust-programming-concepts-threading).

## Definition of Done:

- [ ] Read chapter 17
  - [ ] Futures and the Async Syntax
  - [ ] Applying Concurrency with Async
  - [ ] Working with Any Number of Futures
  - [ ] Streams: Futures in Sequence
  - [ ] A Closer Look at the Traits for Async
  - [ ] Futures, Tasks, and Threads
- [ ] Read Chapter 17 of Rust Notes
  - [ ] Rust Async Overview Cheatsheet
  - [ ] Asynchronous Rust Programming
  - [ ] Working With Multiple Futures (Join, Race)
  - [ ] Message Passing
  - [ ] Streams: Futures in Sequence

## **Additional Notes:**

/

---
```

## Building the Definition of Done

The Definition of Done is the most critical part of every ticket — it defines when work
is complete and prevents scope ambiguity. Every Definition of Done should be constructed deliberately using
the following methodology.

### Structure Rules

1. **Two levels of nesting:** Top-level checkboxes are major deliverables or work areas.
   Nested checkboxes are specific, actionable tasks within that deliverable.
2. **Actionable items only:** Each checkbox should describe a concrete action or artifact,
   not a vague aspiration. "Implement error handling" → good. "Think about errors" → bad.
3. **Ordered by execution flow:** Items should roughly follow the order in which they'd be
   completed. Research before implementation, implementation before testing.
4. **Final item is always the guidelines link** (for FEATURE, REFACTOR, IMPLEMENTATION types).

### Verifiable by the Reviewer, Not Just the Author

The Definition of Done is what the reviewer checks the PR against, so every item must be
**falsifiable by someone other than the author**:

- **Falsifiable by a reviewer:**
  - "`Lei::try_from` rejects a 19-character input with `LeiError::InvalidLength`"
  - "`storage` builds with no `sqlx` anywhere in its dependency tree"
- **Not checkable — avoid:**
  - "LEI validation works properly"
  - "Code is clean and well tested"

Each item must be checkable by reading the diff or running a stated command. The PR's **Test
Plan** section then says *how* to verify each item, and the reviewer confirms them one by one —
the **DoD → Test Plan → per-item verdict** chain that stops approvals from being rubber stamps
(AGENTS.md "Review Budget & Rubber-Stamping").

**Length is a sizing signal.** If the Definition of Done needs more than ~5–7 top-level items,
the ticket is too big — go back to the Sizing Test and split it.

### Per-Type Definition of Done Patterns

| Type | Definition of Done Structure |
| --- | --- |
| **SPIKE** | Research areas (with specific questions as sub-items) → Testing/validation considerations → Write findings doc (with sub-items: summarize, recommend, link) |
| **FEATURE** | Primary implementation (with sub-tasks: design, implement, domain concepts, error handling, integration) → Guidelines link |
| **REFACTOR** | Review aspects as top-level items (with specific checks as sub-items) → Guidelines link |
| **IMPLEMENTATION** | Same as FEATURE |
| **ONBOARDING** | Resources grouped by source (book chapters, exercises, notes) with individual items as sub-checkboxes |
| **DOCS / TEST / FRONTEND / DATABASE / DESIGN** | Deliverables specific to the work, no fixed pattern |

### How to Build the Definition of Done Interactively

Building the Definition of Done is a natural end point of the guided flow: after system area, issue type,
title, and user story are settled, converge on the Definition of Done together with the user.

**Propose-then-refine (default):** When you can think of Definition of Done items — from the problem
description, conversation context, or domain knowledge — draft a full list of proposed
items and present it to the user for refinement *before* creating the ticket. Ask what
to add, remove, or sharpen. Iterate until the user is satisfied, then create the ticket
with the refined Definition of Done.

**Ideate together (fallback):** When you cannot propose meaningful items, don't present
an empty or generic list — ideate with the user directly. Use `AskUserQuestion` to clarify:

1. **What are the major deliverables?** — These become top-level checkboxes.
2. **What specific sub-tasks does each deliverable involve?** — These become nested checkboxes.
3. **Are there specific questions to answer or alternatives to compare?** (SPIKEs)
4. **Are there specific files, modules, or components affected?** (FEATURE/REFACTOR)
5. **What does "done" look like — how would you verify this is complete?**

### Definition of Done Quality Checklist (internal, not shown to user)

Before finalizing a Definition of Done, verify:

- [ ] Every top-level item is independently verifiable (someone can check it off without ambiguity)
- [ ] Every item is falsifiable by a *reviewer*, not only by the author (see "Verifiable by the Reviewer")
- [ ] No more than ~5–7 top-level items — a longer list means the ticket needs splitting (see Ticket Sizing)
- [ ] Sub-items are specific enough that two developers would interpret them the same way
- [ ] No item duplicates what's already in the Description section
- [ ] SPIKE Definitions of Done end with the "Write a document" item and its standard sub-items
- [ ] FEATURE/REFACTOR/IMPLEMENTATION Definitions of Done end with the guidelines link (correct phrasing per type)
- [ ] Items reference specific code names in backticks where applicable

## Tool Names

The name of a Linear tool depends on the Linear server of the session. This skill and the `epic`
skill use the names of the first column. The claude.ai Linear connector offers the names of the
second column, as of 2026-12-25. Use the tool that your session has. If neither name exists, use the
tool that does the same job.

| Name in the skills | Name in the claude.ai Linear connector |
| --- | --- |
| `mcp__Linear__save_issue` | `mcp__Linear__CreateIssue`, `mcp__Linear__UpdateIssue` |
| `mcp__Linear__save_comment` | `mcp__Linear__PostComment`, `mcp__Linear__EditComment` |
| `mcp__Linear__save_document` | `mcp__Linear__CreateDocument`, `mcp__Linear__UpdateDocument` |
| `mcp__Linear__save_project` | `mcp__Linear__CreateProject`, `mcp__Linear__UpdateProject` |
| `mcp__Linear__save_milestone` | `mcp__Linear__CreateProjectMilestone`, `mcp__Linear__UpdateProjectMilestone` |
| `mcp__Linear__get_issue`, `mcp__Linear__get_project`, `mcp__Linear__list_comments`, `mcp__Linear__list_milestones` | `mcp__Linear__RetrieveEntities` |
| `mcp__Linear__list_issues` | `mcp__Linear__ListIssues`, or `mcp__Linear__SearchEntities` for keywords |
| `mcp__Linear__list_teams`, `mcp__Linear__list_projects`, `mcp__Linear__list_issue_labels` | `mcp__Linear__ListTeams`, `mcp__Linear__ListProjects`, `mcp__Linear__ListIssueLabels` |
| `mcp__Linear__list_documents` | `mcp__Linear__ListDocuments` |

The parameters differ too. Read the schema of a tool before the first call.

## Workflow: Creating an Issue

### Step 1: Gather Information

Guide the user from high-level to specific. Use `AskUserQuestion` to collect:

1. **System area** (only if not clear from the conversation/prompt) — which part of the
   system is this ticket about? Options: **Backend** (pipeline, state machine, crates),
   **Frontend** (UI, pages, components), **Database** (data layer: schemas, migrations,
   queries, storage), **Cross-cutting** (docs, CI/CD, onboarding, process). Skip this
   question entirely when the area is obvious from context — it exists to orient the
   conversation, not to add friction.
2. **Issue type** — options: FEATURE, SPIKE, REFACTOR, IMPLEMENTATION, ONBOARDING, DOCS, TEST, FRONTEND, DATABASE, DESIGN, Basic (no prefix).
   Use the system area to narrow the options offered:
   - **Frontend** → FRONTEND (or SPIKE/REFACTOR/TEST if the work is research, restructuring, or testing)
   - **Database** → DATABASE (or SPIKE/DESIGN for research and schema-design work)
   - **Backend** → FEATURE, IMPLEMENTATION, REFACTOR, SPIKE, TEST, DESIGN
   - **Cross-cutting** → DOCS, ONBOARDING, IMPLEMENTATION, or Basic. A CI or CD pipeline
     change is an `[IMPLEMENTATION]` ticket with the `CI/CD` label. A Basic ticket for other
     maintenance work (tooling, config, dependency bumps) takes the `CHORE` label.
3. **Title** — what is this issue about? (will be formatted as `[TYPE] Title`, or just `Title` for basic)
4. **User story** — what do you want and why?
5. **Priority** — options: Urgent (1), High (2), Medium (3), Low (4) — default High (2)

If the user provided enough context when invoking the skill, skip questions you can already
answer. Infer what you can from conversation context.

### Step 2: Build the Description and Definition of Done

Based on the issue type, fill in the appropriate template. The Definition of Done is the most important
part — follow the "Building the Definition of Done" section above to construct it.

**Gathering Definition of Done input:**

- If the user provided rich context (problem description, specific concerns, components involved),
  draft the full Definition of Done from that context, propose it to the user, and refine it with their
  feedback before creating the ticket (see "How to Build the Definition of Done Interactively" above).
- If context is sparse, ideate with the user via targeted follow-up questions instead of
  proposing a generic list.
- Always err on the side of being specific — a Definition of Done that's too detailed is better than one that's too vague.

**Then apply the Sizing Test (do not skip).** Once the Definition of Done is drafted, check the
ticket against the "Ticket Sizing" section: can it merge within ~2 days as one PR inside the
review budget? If not — or if the Definition of Done ran past ~5–7 top-level items — **say so and
propose a split** before creating anything: name the sub-tickets, their order, and which blocks
which. Creating one oversized ticket is the failure mode this check exists to prevent; a ticket
that cannot be reviewed in one sitting will not be reviewed properly.

**Additional template-specific questions:**

- **FEATURE:** What are the acceptance criteria? Related design docs? Is there a preceding SPIKE?
- **SPIKE:** What is the related implementation ticket? What specific research questions need answering? What alternatives should be compared?
- **ONBOARDING:** What resources should be read? What's the learning path? What's the continuation of?
- **REFACTOR:** What is being refactored and why? What aspects should be reviewed?

### Step 3: Create the Issue

Use `mcp__Linear__save_issue` without an `id`. Pass:
- `team`: `2f641ff7-6c29-4aa7-9bc5-659ff838e4ad`
- `title`: formatted as `[LABEL] Title` (or just `Title` for basic)
- `description`: filled template
- `priority`: user-selected (default 2)
- `labels`: match the label to existing IDs (see Label IDs section). Never pass the `IMPLEMENTATION` or the `AGENT` group. Omit if the label ID is not yet captured.

### Step 4: Confirm

Show the user the created issue URL and summary.

## Workflow: Reading / Searching Issues

- **List issues:** Use `mcp__Linear__list_issues` with `team`
- **Search:** Use `mcp__Linear__list_issues` with the keywords in `query`
- **Get details:** Use `mcp__Linear__get_issue` with the issue ID
- **List teams:** Use `mcp__Linear__list_teams` to discover team IDs when needed
- **List projects:** Use `mcp__Linear__list_projects` to discover project IDs for filtering

When presenting issues to the user, show: identifier, title, status, assignee, and URL.

## Workflow: Updating an Issue

To change the status, assignee, priority, or description, use `mcp__Linear__save_issue` with the
`id` of the issue and `state`, `assignee`, `priority`, or `description`. Change a status, an
assignee, a relation, a link, or the box of a Definition of Done item without a question if a fact
proves the change, such as a merged PR. To check a box, change only `- [ ]` to `- [x]`. Ask the user
before you change the priority, or before you rewrite the description or the title.

## Workflow: Comments

- **Read comments:** Use `mcp__Linear__list_comments` with the issue identifier, for example
  `STA-430`. `get_issue` does not return the comments of an issue.
- **Post a comment:** Use `mcp__Linear__save_comment` with the issue identifier and the body, and
  no `id`.
- **Edit a comment:** Use `mcp__Linear__save_comment` with the `id` of the comment and the new
  body. Use this for the one current state-of-play comment (see "For the returning developer").

A new comment needs no confirmation from the user. It adds to the ticket and changes no text of
another person. Edit a comment without confirmation in two cases. Either this session posted it,
or it starts with a handoff marker line and a handoff wrote all of its text (see the `handoff`
skill). The Linear server posts as the user, so the author of a comment does not show who wrote
it. Before you edit any other comment, ask the user, or post a new comment. A change to the issue
itself follows "Workflow: Updating an Issue".

## Label IDs

`IMPLEMENTATION` and `AGENT` are label groups, not labels. Linear refuses them on an issue. An issue
takes at most one label from each group.

| Label | ID | Group |
| --- | --- | --- |
| FEATURE | `c7fc7896-32b6-4c22-bcce-9f6cda3c935a` | IMPLEMENTATION |
| REFACTOR | `f4ab8267-331c-400a-8b54-4e6424b7f3e7` | IMPLEMENTATION |
| TEST | `6edf3100-c0cf-4f7a-8c41-3342d21f1b6d` | IMPLEMENTATION |
| FIX | `0e1e8146-791e-4ec2-a266-65ef6282db06` | IMPLEMENTATION |
| CI/CD | `f4a7c5c2-347f-4900-9181-f2706c7f0662` | IMPLEMENTATION |
| SPIKE | `12ddfaf0-6644-459a-bd71-1765b2f7b795` | (none) |
| DOCS | `4ae80929-fd9a-4d24-9e05-1c896d374700` | (none) |
| ONBOARDING | `339b3f41-9f48-4574-a958-ff76cf82795e` | (none) |
| DESIGN | `ea9940a6-9ba4-443f-8c78-1f2da9251eeb` | (none) |
| FRONTEND | `f4239270-e616-4f43-9db8-1fa284cbc147` | (none) |
| DATABASE | `434537ba-1774-46cf-9803-a8870aa02a38` | (none) |
| CHORE | `63695939-b849-4402-a293-2d54901e8aa2` | (none) |
| user-feedback | `2968f899-bff7-4863-9192-c2b8d12b995b` | (none) |
| needs-human | `3b16b180-a08b-44d8-9dd8-0a772b4f62e6` | AGENT |
| pr-only | `56dc834a-097c-4a70-adb9-070fd00b9e64` | AGENT |
| agent-ready | `bd61e492-2935-4a16-bae3-52f7fc829e5f` | AGENT |

An `[IMPLEMENTATION]` ticket keeps its title prefix and takes the label from the `IMPLEMENTATION`
group that fits the work, for example `CI/CD` for a pipeline change. If no label in the group fits, give it no label
from the group.

`user-feedback` marks a work ticket that came from user feedback. The raw reports carry the label
`Reported` instead. The `AGENT` labels say how far an agent can take a ticket alone. `AGENTS.md`,
"Agent Labels on Tickets", says what each one allows and who sets it. Set `pr-only` or `agent-ready`
only if the person you work for asks for it, or a routine's file says so.

To change a label of an issue, read its labels first, and pass the full new list, so no other label
is lost.

To check the current labels and groups, call `mcp__Linear__list_issue_labels` with
`includeGroups: true`.

## Conventions

- **SPIKE before FEATURE (when needed):** When requirements are unclear or multiple approaches exist, create a SPIKE before the FEATURE. Not every FEATURE needs a SPIKE — only those with ambiguity that needs resolving. When a SPIKE exists, link it bidirectionally with its FEATURE.
- **Implementation requires clarity:** FEATURE and IMPLEMENTATION tickets should have concise requirements or designs in place before work begins. If requirements are unclear, create a SPIKE first.
- **Comments as progress logs:** Use comments for meeting notes (DONE / NEXT STEPS format) and progress updates.
- **Branch names:** Linear auto-generates branch names from titles — no manual naming needed.
- **Due dates:** Set when known, especially for SPIKEs.
- **Related tickets:** Always cross-reference related issues with `[STA-XXX](url)` format.
- **Continuation chains:** ONBOARDING and sequential FEATURE tickets reference their predecessor as "direct continuation of [STA-XXX]".
- **Empty fields:** Use `/` for sections with no content (Description, Related Design Documents, Additional Notes, Link to Findings).
- **Software Development Guidelines:** FEATURE, REFACTOR, and IMPLEMENTATION tickets always include the guidelines link in Definition of Done. Each uses slightly different phrasing — follow the template exactly:
  - FEATURE: "The Software Development Guidelines outlined [here](...) are followed"
  - REFACTOR: "Make sure the Software Development Guidelines outlined [here](...) are followed"
  - IMPLEMENTATION: "Follow the Software Development Guidelines outlined [here](...)"
- **Definition of Done structure:** See the dedicated "Building the Definition of Done" section above for the full methodology. In short: top-level items are major deliverables, nested items are specific tasks, ordered by execution flow.
- **Next steps in Additional Notes:** When a ticket enables follow-on work, note it (e.g., "Once this is done, a `Transition` from X to Y can be implemented.").

## Self-Improvement

After creating an issue where the user corrected or refined the template, naming, or workflow:

1. Ask: "Should I update the linear skill with this change?"
2. If yes, update the relevant section in this SKILL.md.
3. Apply after user approval.

Examples of things worth capturing:
- New issue types or labels that emerge (add to the tables and create a template if warranted)
- Template adjustments (new sections, reworded headings, different Definition of Done phrasing)
- New label IDs discovered when creating issues of previously-uncaptured types
- Priority conventions that differ from the documented defaults
- Workflow changes (e.g., new linking conventions, new fields to fill)
- Few-shot examples that better represent current practice — replace outdated ones
- Conventions the user establishes through repeated corrections

Nothing in this skill is set in stone — templates, headings, types, and conventions should
evolve as the team's process evolves. The skill is authoritative guidance, not a frozen spec.
