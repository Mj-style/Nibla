"""Makes steps/stay-quiet.jsonl: pairs of lines where Nibla must not say "wrong".

- new-problem: the second line starts another problem, so it isn't a step.
- half-written: the writer is still in the middle of the second line.
- misread: the writer was right, but one symbol was read as a lookalike. Nibla should
  ask about the symbol (version 19).

Run make_steps.py first; this reads the correct algebra steps it saved.
"""
import json
import random

from make_steps import ROOT, write
from prover import Undecided, judge
from reader import TOKEN, ReadError

# written, read as
LOOKALIKES = [("1", "7"), ("7", "1"), ("5", "s"), ("2", "z"), ("z", "2"), ("6", "b"), ("9", "g"), ("0", "6"),
              ("4", "9"), ("9", "4"), ("3", "8"), ("8", "3"), ("+", "t"), ("t", "+"), ("x", "y"), ("5", "6"),
              ("-", "="), ("a", "9"), ("n", "m"), ("1", "l"), ("+", "-")]


def load(name):
    lines = (ROOT / "steps" / f"{name}.jsonl").read_text(encoding="utf-8").splitlines()
    return [s for s in map(json.loads, lines) if s["expect"] == "correct"]


def verdict(step, after):
    """What a checker that trusts the text alone would say: slip, correct or unreadable."""
    try:
        return "slip" if judge(step["relation"], step["before"], after, step.get("given", ())) else "correct"
    except (Undecided, ReadError, ValueError, TypeError, NotImplementedError, IndexError):
        return "unreadable"


def new_problems(rng, steps, wanted):
    """Half reuse the same letter. Those look exactly like slips, so only the page layout can tell."""
    finished = [s for s in steps if s["topic"] == "divide"]
    starts = [s for s in steps if s["topic"] in ("move-term", "move-variable", "expand-equation", "multiply-out")]
    out, seen = [], set()
    while len(out) < wanted:
        a, b = rng.choice(finished), rng.choice(starts)
        same = a["after"][0] in b["before"]
        key = (a["after"], b["before"])
        if same != (len(out) % 2 == 0) or key in seen:
            continue
        if same and verdict({"relation": "follows", "before": a["after"]}, b["before"]) != "slip":
            continue
        seen.add(key)
        out.append({"topic": "new-problem", "expect": "quiet", "before": a["after"], "after": b["before"],
                    "looks_like": "slip" if same else "unreadable"})
    return out


def pieces(latex):
    """The line cut at every point where the pen could pause and leave readable LaTeX."""
    cuts, depth = [], 0
    for m in TOKEN.finditer(latex):
        t = m.group()
        depth += (t in "{([") - (t in "})]") if len(t) == 1 else 0
        if depth == 0 and not t.startswith("\\"):
            digits = range(m.start() + 1, m.end() + 1) if t[0].isdigit() else [m.end()]
            cuts += digits
    return [latex[:c] for c in cuts if c < len(latex)]


def half_written(rng, steps, wanted):
    out, seen = [], set()
    while len(out) < wanted:
        s = rng.choice(steps)
        start = rng.choice(pieces(s["after"]) or [""])
        key = (s["before"], start)
        if len(start) < 2 or key in seen:
            continue
        looks = verdict(s, start)
        # Two in three should fool a checker that doesn't know the line is unfinished.
        if (looks == "slip") != (len(out) % 3 != 2):
            continue
        seen.add(key)
        out.append({"topic": "half-written", "expect": "quiet", "relation": s["relation"], "before": s["before"],
                    "after": start, "finished": s["after"], "looks_like": looks})
    return out


def misread(rng, steps, wanted):
    out, seen = [], set()
    while len(out) < wanted:
        s = rng.choice(steps)
        written, read_as = LOOKALIKES[len(out) % len(LOOKALIKES)]
        spots = [m.start() + k for m in TOKEN.finditer(s["after"]) if not m.group().startswith("\\")
                 for k, ch in enumerate(m.group()) if ch == written]
        if not spots:
            continue
        i = rng.choice(spots)
        after = s["after"][:i] + read_as + s["after"][i + 1:]
        key = (s["before"], after)
        looks = verdict(s, after)
        if key in seen or looks == "correct":
            continue
        seen.add(key)
        out.append({"topic": "misread", "expect": "ask", "relation": s["relation"], "before": s["before"],
                    "after": after, "written": s["after"], "symbol": {"at": i, "written": written, "read_as": read_as},
                    "looks_like": looks})
    return out


def main():
    rng = random.Random("1-stay-quiet")
    steps = load("algebra-signs") + load("algebra-equations")
    simple = [s for s in steps if r"\begin" not in s["before"] + s["after"]]
    groups = [(17, new_problems(rng, simple, 100)), (17, half_written(rng, simple, 150)), (19, misread(rng, simple, 210))]
    out = []
    for version, group in groups:
        for k, s in enumerate(group, 1):
            out.append({"id": f"{s['topic']}-{k:03}", "version": version, **s})
    write(ROOT / "steps" / "stay-quiet.jsonl", out)
    print("stay-quiet", len(out))


if __name__ == "__main__":
    main()
