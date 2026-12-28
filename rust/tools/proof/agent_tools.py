import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

parser = argparse.ArgumentParser(description="Compare `loomc tool loom_tree|loom_why|loom_query|loom_budget` of the Rust build with the Rust commands `tree`, `query` and `budget` (already proven against Swift by proof/tree.py, query.py and budget.py) on the screens of the repository: stdout, stderr and the exit status. The Swift loomc of Linux has none of these four tools and none of these commands (they are macOS-only), so the macOS commands are the reference behind them.")
parser.add_argument("out", type=Path, help="directory for the screens of the run and the two answers")
parser.add_argument("--swift", type=Path, help="the Swift loomc: its answers to the other tools are not compared, it is only checked that it still refuses these four on this host")
parser.add_argument("--rust", type=Path, required=True, help="the Rust loomc (loom-tools)")
parser.add_argument("--sources", nargs="*", default=["Tests/Fixtures", "Devkit/desktop/demo", "Devkit/desktop/fixtures"], help="folders of the repository whose .loom files become screens")
parser.add_argument("--limit", type=int, default=0, help="use only the first N screens")
parser.add_argument("--show", type=int, default=6, help="differences to print")
args = parser.parse_args()
repo = Path(__file__).resolve().parents[3]
out = args.out.resolve()
root = out / "repo"
folder = root / "packages/Proof/Sources/Proof/Loom"
overrides = out / "overrides"
if root.exists():
    shutil.rmtree(root)
folder.mkdir(parents=True)
overrides.mkdir(exist_ok=True)
for source in args.sources:
    for path in sorted((repo / source).glob("*.loom")):
        if re.fullmatch(r"[A-Za-z0-9_.-]+", path.stem) and not path.stem.endswith((".test", ".mock")):
            for sibling in path.parent.glob(path.stem + ".*"):
                if sibling.suffix in (".loom", ".json", ".loomb"):
                    shutil.copy(sibling, folder / sibling.name)
# the screens the host lists: library modules are not screens of a tool
listed = subprocess.run([args.rust, "tool", "loom_list_screens", "{}", "--repo", str(root), "--overrides", str(overrides)], capture_output=True, check=True)
screens = sorted(item["id"] for item in json.loads(listed.stdout)["screens"])
if args.limit:
    screens = screens[: args.limit]

CALLS = []
for id in screens:
    CALLS += [
        ("loom_tree", {"screen": id}),
        ("loom_tree", {"screen": id, "tokens": 300}),
        ("loom_tree", {"screen": id, "element": "@0"}),
        ("loom_tree", {"screen": id, "element": "nothing"}),
        ("loom_why", {"screen": id, "element": "@0", "question": "why this position"}),
        ("loom_why", {"screen": id, "element": "@1", "question": "is the text truncated"}),
        ("loom_why", {"screen": id, "element": "@1", "question": "what color"}),
        ("loom_why", {"screen": id, "element": "@1", "question": "why"}),
        ("loom_query", {"screen": id, "selector": "kind=text"}),
        ("loom_query", {"screen": id, "selector": "kind=text and truncated"}),
        ("loom_query", {"screen": id, "selector": "kind=button", "tokens": 400}),
        ("loom_budget", {"screen": id}),
    ]
CALLS += [
    ("loom_tree", {}),
    ("loom_tree", {"screen": "nope"}),
    ("loom_query", {"screen": screens[0]}),
    ("loom_why", {"screen": screens[0], "element": "@0"}),
]


def command(name, call):
    """The equivalent `loomc` command line, and a function that turns its answer into the tool answer."""
    if name == "loom_budget":
        return ["budget", call["screen"]]
    if name == "loom_query":
        return ["query", call["screen"], call["selector"]] + (["--tokens", str(call["tokens"])] if "tokens" in call else [])
    line = ["tree", call["screen"]]
    for key in ("element", "question", "tokens"):
        if key in call:
            line += [f"--{key}", str(call[key])]
    return line


def run(argv, extra=()):
    done = subprocess.run([args.rust, *argv, "--repo", str(root), *extra], capture_output=True, timeout=300)
    return done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace"), done.returncode


def tool(name, call):
    return run(["tool", name, json.dumps(call)], ["--overrides", str(overrides)])


def reference(name, call):
    if "screen" not in call or call["screen"] not in screens or (name == "loom_query" and "selector" not in call) or (name == "loom_why" and not {"element", "question"} <= call.keys()):
        # argument errors are the tool's own: the commands have no such words
        return None
    out, err, code = run([*command(name, call), "--json"])
    try:
        value = json.loads(out)
    except ValueError:
        return out, err, code
    if code == 0 or "error" in value:
        # The tool reports ok for a measured screen even when it is over budget, as the Swift tool does; the command says ok = passed.
        value["ok"] = "error" not in value
    return json.dumps(value, indent=2), err, 0 if value["ok"] else 1


def normal(name, text):
    # loom_budget reports wall-clock samples: the measured values and the samples are compared for presence only.
    try:
        value = json.loads(text)
    except ValueError:
        return text
    if name == "loom_budget" and isinstance(value.get("measured"), dict):
        value["measured"] = {k: 0 for k in value["measured"]}
    return json.dumps(value, indent=2)


def canonical(text):
    try:
        return json.dumps(json.loads(text), indent=2)
    except ValueError:
        return text


differ = []
checked = 0
for name, call in CALLS:
    a = tool(name, call)
    b = reference(name, call)
    if b is None:
        # argument errors: only that the tool refuses with a one-line error and exit status 1
        ok = a[2] == 1 and json.loads(a[0]).get("ok") is False and a[1] == ""
        b = a
    else:
        checked += 1
        ok = (normal(name, canonical(a[0])), a[1], a[2]) == (normal(name, canonical(b[0])), b[1], b[2])
    if not ok:
        differ.append((name, call, a, b))
print(f"{len(screens)} screens, {len(CALLS)} calls ({checked} against a command): {len(differ)} differ")
kinds = {}
for name, *_ in differ:
    kinds[name] = kinds.get(name, 0) + 1
print("differing by tool:", kinds)
for name, call, a, b in differ[: args.show]:
    print("call   ", name, json.dumps(call))
    print("tool   ", a[2], a[0][:300].replace("\n", " "), a[1][:200])
    print("command", b[2], b[0][:300].replace("\n", " "), b[1][:200])
if args.swift:
    refused = 0
    for name in ("loom_tree", "loom_why", "loom_query", "loom_budget"):
        done = subprocess.run([args.swift, "tool", name, json.dumps({"screen": screens[0]}), "--repo", str(root)], capture_output=True)
        refused += "unknown tool" in done.stdout.decode() and done.returncode == 1
    print(f"Swift loomc of this host refuses {refused} of the 4 tools")
sys.exit(1 if differ else 0)
