---
name: state-create
description: >
  This skill should be used when the user asks to "create a full state", "design and implement a state",
  "end-to-end state creation", or wants to go through the complete state creation workflow
  (design → scaffold → implement) in a single session.
version: 0.1.0
argument-hint: "[state-name]"
allowed-tools: [Read, Write, Edit, Bash, AskUserQuestion]
---

# State Create — Full Workflow

## Purpose

Orchestrate the complete state creation workflow in a single session. Runs through design,
scaffold, and implementation sequentially, showing the user the result of each phase before
moving to the next.

## Workflow

### Phase 1: Design

Follow the full process from `.claude/skills/state-design/SKILL.md`:

1. Run the questionnaire (Steps 1–7)
2. Produce the design document
3. **Show the design to the user.** If the session runs from a brief, continue at once

### Phase 2: Scaffold

Follow the full process from `.claude/skills/state-scaffold/SKILL.md`:

1. Read the design document produced in Phase 1
2. Generate all boilerplate (directory structure, structs, traits, tests)
3. Verify it compiles (`cargo check`)
4. **Show the scaffold to the user.** If the session runs from a brief, continue at once

### Phase 3: Implementation

Follow the full process from `.claude/skills/state-implementation/SKILL.md`:

1. Read the design document from Phase 1
2. Implement domain concepts, compute logic, error handling
3. Run the quick check (`testing` skill, "Run the Tests of a Change")
4. **Present the result to the user**

### Phase 4: Transition (optional)

If the user wants to continue:

1. Follow `.claude/skills/transition-design/SKILL.md` for the transition from the previous state
2. Follow `.claude/skills/transition-implementation/SKILL.md` to implement it

## Key Rules

- **Never skip a phase** — always design before scaffolding, scaffold before implementing
- **Show the result of each phase** — if the user is in the chat and did not hand off the task, wait for the answer. Otherwise continue (`AGENTS.md`, "Working on Your Own")
- **Each phase reads from the previous** — the design doc is the single source of truth
- **If anything is unclear, decide** — state the choice and the reason in the design document
