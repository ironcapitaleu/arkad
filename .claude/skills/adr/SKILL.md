---
name: adr
description: >
  Use when the user asks to "write an ADR", "record this decision", "amend the ADR", "supersede
  the ADR", or asks "does this need an ADR" or "why is the code like this". Also use when a task
  makes you choose between options and the test in AGENTS.md, "Architecture Decision Records",
  says to write an ADR. Also use for an architecture decision that is hard to reverse or has
  long-term trade-offs for the system or the team. Also use for one that a later engineer will
  question. Also use when you remove history or a past decision from a document, to check whether
  the decision needs an ADR first.
version: 0.9.0
---

# ADR Skill

## Purpose

An Architecture Decision Record (ADR) keeps one decision, the options, the facts, and the
assumptions behind it in the repository. It records the direction the project took at its date,
and why that option looked best then. A later agent or person searches `docs/adr/` and learns why
the code is as it is, without the ticket or the chat. The current documents say what the code
does, and the ADRs say why. An ADR has no approval step. The agent or person who makes the
decision writes the ADR and ships it with the PR. This skill holds the template and the
procedure. `AGENTS.md`, "Architecture Decision Records", holds the test
for when a decision needs an ADR.

## Procedure

- **To answer "why is the code like this"**, search `docs/adr/` and the design docs that describe
  the code. Cite the ADR that holds the decision. If none holds it, say so, and name the commit or
  PR that `git log` shows for the change. Write no ADR unless the user asks for one.
- **Before you remove a past decision from a document**, run the test below on that decision. If
  it passes and no ADR holds it, write the ADR in the same PR. Set `Date` to the date of the
  decision, and name the source of that date. The source is a command, such as
  `git log -S '<text>' -- <file>`, or a ticket comment, never the document itself.

To write an ADR:

1. **Run the test** of `AGENTS.md`, "Architecture Decision Records". If the test is unclear,
   write the ADR.
2. **Search `docs/adr/`** for an ADR on the same subject.
   - If an ADR covers the subject and the decision stays, link to it and stop.
   - If the decision changes in part, add an amendment (see "Amend or Supersede").
   - If the decision changes as a whole, write a new ADR that supersedes the old one.
3. **Collect the facts before you write.** Measure each option that you can measure. Write down
   the command or the source, the date, and the result. A reason without a number, a source, or a
   mechanism is an opinion. Leave it out, or list it under "Open Questions". An assumption names
   what would show it to be false.
4. **Pick the number.** Find the highest number in `docs/adr/` on `main`. Check each open PR that
   adds a file to `docs/adr/` for a higher number, because `main` does not show it yet. Add 1,
   and use four digits. Name the file `NNNN-<short-description>.md`, with a few kebab-case
   words that name the subject.
5. **Write the ADR** from the template. Follow the `plain-english` skill.
6. **Link it.** Each design doc that describes the affected code links to the ADR. No `.rs` file
   links or names it. If the code looks wrong without the reason, its doc states the reason in its
   own words. If the decision adds a rule for all code, add the rule to `AGENTS.md` with a link to
   the ADR.
7. **Ship it** in the PR that first acts on the decision. A decision from a ticket without a PR,
   such as a SPIKE, ships in the first PR that changes the code. A past decision that leaves a
   document ships in the PR that removes it. Name the ADR in the PR description.
8. **Name who decided** in the `Decided by` row: the person who chose in the chat, or the agent
   that chose within its task, such as "the agent of STA-859". Do not ask anyone to confirm the
   ADR. If a person chose an option in the chat, quote the question and the answer in the PR
   description.

The same steps hold for an amendment.

## Template

```markdown
# ADR NNNN: <The Decision in a Few Words>

| Field | Value |
| ----- | ----- |
| Date | YYYY-MM-DD |
| Decided by | <the person who chose in the chat, or the agent that chose within its task> |
| Ticket | <[STA-123](link): the ticket that needs the decision, with its ID as the link text, or "None"> |

## Context

<The problem and the facts that force a choice. Say which code, tickets, or runs the choice binds.
Define each term that the document uses in a narrow sense.>

## Assumptions

<What the decision takes as true at its date: a load, a price, a size, the behavior of a service,
a plan of the project. One bullet each. If one stops holding, the decision is open again.>

## Decision

1. **<The decision as one sentence.>** <What follows from it.>
2. **<Each further part of the decision.>**

## Options Considered

Measured on YYYY-MM-DD <where, and on which commit or data>.

| Option | <Fact 1> | <Fact 2> |
| ------ | -------- | -------- |
| **A (chosen)** | | |
| B | | |

<One short list: why the chosen option won, and what each other option lacks.>

## Consequences

<What changes because of the decision: the gains, the costs, and each case that the decision does
not cover. One bullet each.>

## Open Questions

<What the decision leaves open, and who or what answers it. Name each event that reopens the
decision.>

## Sources

<Each source of a fact above, with its date: a code or data file at a fixed commit, another ADR,
a URL to a page that does not change, a ticket comment, or a command. A link to a
page or an item outside the repository names the date you read it, as
`([Title](https://…), accessed YYYY-MM-DD)`. Never a
design document, a guideline, or a skill, even at a fixed commit. Never a link to a
file on a branch.>
```

Keep the order of the seven sections. Leave out a section only if it has no content. A long ADR can
add sections, as `docs/adr/0001-mvp-database.md` does.

## Amend or Supersede

- **Amend** when a part of the decision changes and the rest stays. Add a section
  `## Amendment N: <Title>` after "Decision", with its own date, reason, decision, and
  consequences. Leave the original text as it is. A corrected fact, such as a new measurement,
  is an amendment too.
- **Supersede** when the decision changes as a whole. Write a new ADR, and name the old ADR in its
  "Context". Add the row `| Superseded by | ADR NNNN |` to the table of the old ADR, and change
  nothing else in it. ADRs up to 0134 mark it in the `Status` row, as ADR 0005 does, so search for
  both forms.

## Critical Invariants

- One ADR holds one decision. Two decisions that can change apart from each other get two ADRs.
- An ADR records the thinking at its date. Never rewrite an ADR on `main`. Amend it or supersede
  it. Before the merge, fix the ADR in its own PR.
- An ADR has no approval step. Never ask a person to accept an ADR.
- ADRs up to 0134 have a `Status` row with "Proposed" or "Accepted". Read the row as history. Each
  of them binds later work, as an ADR with a `Decided by` row does, unless it is superseded. Do
  not change the row, and do not add one to a new ADR.
- Every count, size, and time has a date and a source. Every link to a page or an item outside the
  repository names the date you read it (`DOCUMENTATION.md`, "External Links and References").
- If an ADR links a Linear item, the link text names the item: a ticket by its ID, a comment by its
  ticket ID and comment ID, and a document by "Linear document" and its title. If the link breaks,
  the text still names the item.
- A link never replaces a fact. Copy each fact the decision rests on into the ADR, because a person
  can delete a ticket or a document.
- An ADR links no design document, guideline, or skill. These can change or be deleted. An ADR
  stays as written, so such a link makes it say something else later. Copy the fact instead. An
  ADR can link another ADR, because no ADR changes its existing text. An amendment only adds a
  section.
- State what the decision does not cover. A reader must not take a gap for a covered case.
- The reasons and the options live in the ADR only. `AGENTS.md` can state the rule that the
  decision adds, with a link to the ADR. A design doc links to the ADR and does not repeat the
  decision.

## Authoritative Sources

- `docs/adr/`: the ADRs of this project. `0002-static-binaries.md` is a short example.
- `AGENTS.md`, "Architecture Decision Records": the test for when to write an ADR.

## Self-Improvement

After a person corrects the shape or the content of an ADR:

1. Ask whether the correction belongs in this skill.
2. Add the confirmed pattern to the template, the procedure, or the invariants.
