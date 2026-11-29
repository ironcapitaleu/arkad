# ADR 0068: A Receipt Acknowledges the References of a Raw Document Source

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-558 comment `3aeddcb1`](https://linear.app/state-machine/issue/STA-558#comment-3aeddcb1), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | [STA-558](https://linear.app/state-machine/issue/STA-558), accessed 2026-11-29 |

## Context

The transform plan step takes its units through one port, `RawDocumentSource`, in
`sec::jobs::transform`. A plan step runs four steps: take the references, group them by unit key,
carry over failed units, and write the plan, then acknowledge the references. After the
acknowledgement, the plan holds the work.

Three backends are planned:

- **Raw store listing:** it lists the store. It keeps no state, so it has nothing to acknowledge.
- **Raw write log:** it reads the log from a checkpoint. The acknowledgement moves the checkpoint
  to the position that the take reached.
- **Queue:** it pulls messages. The acknowledgement acknowledges the messages that the take pulled,
  by their IDs.

So the acknowledgement of the two stateful backends needs a value that the take produced. The
shape of the port binds every backend, the plan step of STA-634, and the plan step of a later
ticket that adds the queue or the write log. A change of the shape later changes a public trait
that other code implements (`AGENTS.md`, "Open-Closed Principle").

Terms:

- **Receipt:** the value that one take returns beside its references, and that the acknowledgement
  of that take takes back.

## Decision

1. **`take` returns the references and a receipt.** `take(&self)` returns
   `Taken { references, receipt }`.
2. **`acknowledge` takes the receipt back.** `acknowledge(&self, receipt)` acknowledges the
   references of the take that gave the receipt.
3. **Each backend sets the type of its receipt** through the associated type `Receipt`. The
   listing uses `()`. The queue can use the IDs of its messages, and the write log the position it
   reached.

## Options Considered

Compared on 2026-11-29 on the code of
([ironcapitaleu/arkad#727](https://github.com/ironcapitaleu/arkad/pull/727), accessed 2026-11-29).
No option was measured: the choice rests on the mechanism of each backend.

| Option | State of the take | `&self` backend with state | A plan step that acknowledges the wrong take |
| ------ | ----------------- | -------------------------- | -------------------------------------------- |
| **A (chosen): a receipt per take** | In the receipt, held by the plan step | No interior mutability | The receipt names its take |
| B: the source keeps the state of its last take, and `acknowledge(&self)` takes no argument | In the source | A `Mutex` or another cell in each stateful backend, because `take` borrows `&self` | The source acknowledges its last take, whichever it was |
| C: `take(&mut self)` and `acknowledge(&mut self)` keep the state in the source | In the source | No cell, but the source cannot be shared through `&` | As B |

- A keeps each backend free of shared mutable state, and the type system ties an acknowledgement
  to one take.
- B needs a cell in each stateful backend, and a second take before the acknowledgement loses the
  state of the first.
- C forbids a shared source, and has the same gap as B.

## Consequences

- A plan step holds the receipt from the take until it wrote its plan, then passes it to
  `acknowledge`.
- A stateless backend has `Receipt = ()`, and its `acknowledge` does nothing.
- The trait has an associated type, so a trait object names its receipt type, for example
  `dyn RawDocumentSource<Receipt = ()>`.
- The decision does not set the format of the write log, the checkpoint object, or the queue.

## Open Questions

- The first ticket that adds the queue or the write log checks that its receipt fits in memory for
  the largest take. If it does not, the decision reopens.

## Sources

- The four steps of a plan step and the three backends: STA-558, Description, accessed 2026-11-29.
