#!/usr/bin/env python3
"""Measure the MCP server: what each call costs, and what an AI client does with the tools.

  python3 mcp_experiment.py server                     # no AI model: bytes and seconds per call
  python3 mcp_experiment.py client --rounds 3          # Claude Code answers questions with our tools
  python3 mcp_experiment.py client --rounds 3 --web    # the same questions with web search too

Both read the server from a file with `mcpServers`, or from the configuration of Claude Code. Each
call counts toward the daily limit of the key, and `client` uses tokens of your Claude plan. The
script prints no key.
"""

import argparse
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

# A name, a question, the figures of a correct answer in billions or percent, and the fewest calls
# that can answer it. The figures are of the company files on 2026-12-27. A restatement or a new
# fiscal year changes them, so check them before a run.
QUESTIONS = [
    ("Costco", "What was Costco's net income in its latest completed fiscal year?", [9.226], 1),
    ("NVIDIA", "What was NVIDIA's revenue in the quarter that ended on October 25, 2026?", [115.844], 1),
    ("AWS", "What was the operating income of Amazon Web Services in fiscal years 2023, 2024 and 2025?", [24.631, 39.834, 45.606], 1),
    ("Microsoft", "What was Microsoft's operating margin in percent in fiscal years 2024, 2025 and 2026?", [44.644, 45.622, 46.781], 1),
    ("iPhone", "What was Apple's iPhone revenue in fiscal years 2024, 2025 and 2026?", [201.183, 209.586, 254.098], 1),
    ("Tesla", "What was Tesla's free cash flow (operating cash flow minus capital expenditures) in 2022, 2023, 2024 and 2025?", [7.566, 4.357, 3.581, 6.220], 1),
]
FORM = " Give dollar figures in billions with one decimal. List the years from oldest to newest. Answer in at most three lines."
SOURCES = {
    "mcp": "Use only the arkadic tools for the figures. ",
    "web": "Use only web search for the figures. ",
}
# The calls of the mode `server`. The CIK works with each version of the tools.
CALLS = [
    ("find_company", {"query": "Apple"}),
    ("get_financials", {"cik": "320193"}),
    ("get_segments", {"cik": "320193"}),
]


def read_server(path):
    """Returns the server `arkadic` of a configuration file, or stops."""
    config = json.loads(Path(path).read_text()) if Path(path).exists() else {}
    for place in [config, *config.get("projects", {}).values()]:
        server = (place.get("mcpServers") or {}).get("arkadic")
        if server:
            return server
    sys.exit(f"{path} has no server with the name 'arkadic'.")


def post(server, method, params):
    """Sends one MCP request, and returns its seconds, its bytes, and its result."""
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
    headers = {
        "Content-Type": "application/json",
        "Accept": "application/json, text/event-stream",
        **server.get("headers", {}),
    }
    request = urllib.request.Request(server["url"], body, headers)
    start = time.monotonic()
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            text = response.read().decode()
    except urllib.error.HTTPError as error:
        sys.exit(f"The server answered {error.code} to {method}. "
                 "401: check the key. 403: the plan has no API access. 429: the key reached a limit.")
    seconds = time.monotonic() - start
    if text.startswith(("event:", "data:")):
        text = next(line[5:] for line in text.splitlines() if line.startswith("data:"))
    # A JSON-RPC error, such as the one for an unknown tool, has no `result`.
    return seconds, len(text.encode()), json.loads(text).get("result") or {"isError": True}


def list_tools(server):
    """Returns the seconds and the bytes of `tools/list`, or stops if the server refuses it.

    The request costs no call. It also starts a stopped server.
    """
    seconds, size, tools = post(server, "tools/list", {})
    if tools.get("isError"):
        sys.exit("The server answered tools/list with an error.")
    return seconds, size


def measure_server(server, rounds):
    first, size = list_tools(server)
    print(f"tools/list: {size:,} bytes, {first:.2f} s. Only this request can show a cold start.\n")
    print(f"{'tool':16} {'first s':>8} {'median s':>9} {'max s':>7} {'bytes':>8}  error")
    for name, arguments in CALLS:
        runs = [post(server, "tools/call", {"name": name, "arguments": arguments}) for _ in range(rounds)]
        seconds = [run[0] for run in runs]
        failed = any(run[2].get("isError") for run in runs)
        print(f"{name:16} {seconds[0]:8.2f} {statistics.median(seconds):9.2f} {max(seconds):7.2f} "
              f"{runs[-1][1]:8,}  {'YES' if failed else 'no'}")


def ask(source, question, mcp_file, model):
    """Asks one question in a new Claude Code session without other tools or settings.

    The seconds are those that Claude Code reports, so the start of its process does not count.
    """
    command = ["claude", "-p", SOURCES[source] + question + FORM, "--model", model,
               "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence",
               "--output-format", "stream-json", "--verbose"]
    if source == "mcp":
        command += ["--tools", "", "--mcp-config", mcp_file, "--allowedTools", "mcp__arkadic"]
    else:
        command += ["--tools", "WebSearch", "--allowedTools", "WebSearch"]
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=240,
                              cwd=tempfile.gettempdir(), stdin=subprocess.DEVNULL)
        events = [json.loads(line) for line in done.stdout.splitlines() if line.strip()]
        end = [event for event in events if event.get("type") == "result"][-1]
    except subprocess.TimeoutExpired:
        return {"error": "TimeoutExpired"}
    except (json.JSONDecodeError, IndexError) as error:
        return {"error": done.stderr.strip()[-200:] or type(error).__name__}
    if end.get("is_error"):
        return {"error": str(end.get("result"))[:200]}
    blocks = [block for event in events if event.get("type") in ("assistant", "user")
              for block in event["message"]["content"] if isinstance(block, dict)]
    usage = end.get("modelUsage", {})
    names = ("inputTokens", "cacheReadInputTokens", "cacheCreationInputTokens", "outputTokens")
    return {
        "seconds": round(end["duration_ms"] / 1000, 1),
        "models": sorted(usage),
        "tokens": sum(model_usage.get(name, 0) for model_usage in usage.values() for name in names),
        "calls": [{"tool": block["name"], "input": block["input"]} for block in blocks
                  if block.get("type") == "tool_use"],
        "call_errors": [str(block.get("content"))[:200] for block in blocks
                        if block.get("type") == "tool_result" and block.get("is_error")],
        "answer": end.get("result", ""),
    }


def is_correct(answer, expected):
    """Tells whether the answer holds the figures in the expected order, in billions or in millions.

    >>> is_correct("2023: $24.6B, 2024: $39,834M", [24.631, 39.834])
    True
    >>> is_correct("2023: $39.8B, 2024: $24.6B", [24.631, 39.834])
    False
    >>> is_correct("2022: -$7.6B", [7.566])
    False
    """
    texts = re.findall(r"[-\u2212]?\$?\d[\d,]*(?:\.\d+)?", answer)
    found = iter([float(re.sub(r"[$,]", "", text.replace("\u2212", "-"))) for text in texts])
    # `found` is an iterator, so the search for a figure starts after the figure before it.
    return all(any(abs(n - e) <= 0.06 or abs(n / 1000 - e) <= 0.06 for n in found) for e in expected)


def measure_client(server, options):
    list_tools(server)  # Stops before the first session if the server refuses the key.
    Path(options.out).open("a").close()  # Stops before the first session if the path is wrong.
    sources = ["mcp", "web"] if options.web else ["mcp"]
    questions = QUESTIONS[:options.questions]
    handle, mcp_file = tempfile.mkstemp(suffix=".json")  # Only your user can read this file.
    try:
        with os.fdopen(handle, "w") as file:
            json.dump({"mcpServers": {"arkadic": server}}, file)
        with ThreadPoolExecutor(4) as pool:
            jobs = [(source, question, pool.submit(ask, source, question[1], mcp_file, options.model))
                    for _ in range(options.rounds) for question in questions for source in sources]
            runs = [{"source": source, "question": question[0], "fewest": question[3], **job.result(),
                     "expected": question[2]} for source, question, job in jobs]
    finally:
        os.unlink(mcp_file)
    for run in runs:
        run["correct"] = bool(run.get("calls")) and is_correct(run["answer"], run["expected"])
    Path(options.out).write_text(json.dumps(runs, indent=1))

    models = ", ".join(sorted({model for run in runs for model in run.get("models", [])})) or options.model
    print(f"Median per question, {options.rounds} rounds, model {models}. Runs: {options.out}\n")
    print(f"{'question':10} {'source':6} {'calls':>6} {'fewest':>7} {'failed':>7} {'tokens':>8} {'seconds':>8} {'correct':>8} {'errors':>7}")
    for name in [question[0] for question in questions] + ["ALL"]:
        for source in sources:
            mine = [run for run in runs if run["source"] == source and name in (run["question"], "ALL")]
            good = [run for run in mine if "error" not in run]
            if not good:
                print(f"{name:10} {source:6} no answer: {mine[0]['error']}")
                continue
            middle = lambda value: statistics.median(map(value, good))
            fewest = f"{middle(lambda run: run['fewest']):7.0f}" if source == "mcp" else f"{'-':>7}"
            print(f"{name:10} {source:6} {middle(lambda run: len(run['calls'])):6.1f} {fewest} "
                  f"{sum(len(run['call_errors']) for run in good):7} {middle(lambda run: run['tokens']):8,.0f} "
                  f"{middle(lambda run: run['seconds']):8.1f} {sum(run['correct'] for run in mine):>5}/{len(mine):<2} {len(mine) - len(good):7}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("mode", choices=["server", "client"])
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--questions", type=int, default=len(QUESTIONS), help="use only the first N questions")
    parser.add_argument("--model", default="opus")
    parser.add_argument("--web", action="store_true", help="also answer with web search")
    parser.add_argument("--out", default=Path(tempfile.gettempdir()) / time.strftime("mcp_experiment-%Y%m%d-%H%M%S.json"),
                        help="the file for the runs of `client`, a new one for each start by default")
    home = Path(os.environ.get("CLAUDE_CONFIG_DIR", Path.home()))
    parser.add_argument("--mcp-config", default=home / ".claude.json", help="a file with `mcpServers`")
    options = parser.parse_args()
    server = read_server(options.mcp_config)
    print(f"Server: {urllib.parse.urlsplit(server['url'])._replace(query='').geturl()}")
    if options.mode == "server":
        measure_server(server, options.rounds)
    else:
        measure_client(server, options)


if __name__ == "__main__":
    main()
