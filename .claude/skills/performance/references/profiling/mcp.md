---
last-verified: 2026-12-28
update-frequency: on-new-measurement
source: runs of `scripts/mcp_experiment.py` against the MCP server in development on 2026-12-27 and 2026-12-28
---

# MCP Profiling: What a Question Costs Through the MCP Server

An AI client pays for a tool in tokens, in seconds, and in calls. The time of our server is a small
part of it. So measure the whole question first, then the server.

## Metrics

Read them in this order. A change that improves a lower row and makes a higher row worse is no
improvement.

| Metric | What it is | Why it counts | Mode |
| ------ | ---------- | ------------- | ---- |
| Correct answers | Answers that hold each expected figure, of all answers | A cheap wrong answer has no value | `client` |
| Tool calls per question | The calls until the answer, next to the fewest calls that can answer it | Each round of calls starts the model again, and each call counts toward the daily limit | `client` |
| Failed calls | Calls with `isError` | Each one costs a second call. It shows a tool whose inputs a client reads wrong | `client` |
| Tokens per question | All input tokens, also cached ones, and all output tokens of the model | The user pays for them, and they fill the context | `client` |
| Seconds per question | From the question to the answer | What the user waits | `client` |
| Bytes per answer | The body of one tool answer | It becomes input tokens in each later round | `server` |
| Bytes of `tools/list` | Names, descriptions, and schemas of all tools | A client can load them into each session, also without a call | `server` |
| Seconds per call | One HTTP request, first and median | It shows our own code, the network, and a cold start | `server` |

One more metric needs a person: whether the client uses our tools without the name Arkadic in the
question. Ask a new session with web search and our tools both on. The script does not measure it.

## Measured Values

Medians of `client --rounds 2 --web` in development on 2026-12-28, with the model `opus` and six
questions. "Before" is the server whose tools for figures took only a CIK. "After" is the server
that also takes a ticker.

| Metric | Before | After | Web search, second run |
| ------ | ------ | ----- | ---------------------- |
| Correct answers | 12 of 12 | 12 of 12 | 12 of 12 |
| Tool calls per question | 2 | 1 | 2 |
| Tokens per question | 15,763 | 10,760 | 41,827 |
| Seconds per question | 4.8 | 3.5 | 10.0 |

## Method

1. Write down the goal and the metric that must change.
2. Run `server`. It takes seconds and uses no model.

   ```sh
   python3 .claude/skills/performance/scripts/mcp_experiment.py server --rounds 5
   ```

3. Run `client`. Six questions with three rounds take about one minute.

   ```sh
   python3 .claude/skills/performance/scripts/mcp_experiment.py client --rounds 3
   ```

4. Change one thing, such as one description or one input. Deploy it to development.
5. Run the same command again, with the same model and the same questions. Compare the medians.
6. Report as `SKILL.md`, "Reporting", says. Name the model and the number of rounds too.

`--web` answers the same questions with web search, for a comparison. `--out` names the file with each
run, its calls, and its answer. If a run is wrong or needs many calls, read it there.

## How to Read the Results

- **More calls than the fewest:** the client needs a call only to find an input. Accept the value that
  the client knows, such as a ticker in place of a CIK.
- **Failed calls:** read the inputs in the file of the runs. Fix the name of the input or its
  description, or let the error name the next step.
- **Many tokens with few calls:** look at the bytes per answer. Return fewer periods and lines by
  default, and let the client ask for more.
- **Many tokens without a call:** look at the bytes of `tools/list`. Shorten the descriptions.
- **Many seconds with few tokens:** compare the seconds per call. If the first call is much slower
  than the median, the server had a cold start. If all are slow, profile the server with `cpu.md`.
- **A wrong answer:** compare its figures with the tool answer. If the tool answer is wrong, stop
  here and use the `data-quality` skill.

## Traps

- **A model does not answer the same way twice.** Use at least three rounds and the median. A
  difference of one call in one run shows nothing.
- **Other tools and settings change the result.** The script starts each session without them, so the
  model sees only the tools under test.
- **A cached token is still a token.** The script counts it. A count without cached tokens hides the
  cost of `tools/list` and of long answers.
- **The expected figures get old.** A restatement or a new fiscal year makes a correct answer look
  wrong. Check the list `QUESTIONS` before a run.
- **Fewer calls can cost more.** One tool that returns everything needs one call and fills the context.
  Read the calls and the tokens together.
- **A limit stops the run.** Each call counts toward the daily and the per-minute limit of the key.
  Four sessions run at the same time.
- **Never trade a rule for a call.** One call never returns more than one company, and an unclear name
  returns candidates and no figures ([ADR 0209](../../../../../docs/adr/0209-mcp-tools-take-a-company-by-its-exact-name.md)).

## What Can Become a Test

Only a number that is the same on each run can become a test in CI. The bytes of `tools/list` and the
bytes of an answer for a fixture company fit. Calls, tokens, and seconds of a model do not. The team
has adopted no such test ([`benchmarking/overview.md`](../benchmarking/overview.md)).
