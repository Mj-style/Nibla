"""Makes the two sets that make_steps.py can't: python tools/make_quiet.py

steps/stay-quiet.jsonl holds lines where a mark is always wrong:

- Correct work that looks like a slip. "tempting" is the false proof a careless
  checker would offer. The cases come from "When to answer unsure" in formats/README.md.
- half-written: the writer is still in the middle of the line.
- misread: the writer was right, but one symbol was read as a lookalike. From version 19,
  Nibla should ask about the symbol.
- new-problem: two lines that aren't a step at all.

steps/may-miss.jsonl holds real slips that the checker is allowed to let go.

Run make_steps.py first, because this uses the correct algebra steps it saved.
"""
import json
import random
import re
from fractions import Fraction as F

from make_steps import ROOT, proof_of, step_of, write
from prover import Undecided, judge
from reader import TOKEN, ReadError, read
from steps_algebra import nz
from writing import num, poly, tidy, times

# written, read as
LOOKALIKES = [("1", "7"), ("7", "1"), ("5", "s"), ("2", "z"), ("z", "2"), ("6", "b"), ("9", "g"), ("0", "6"),
              ("4", "9"), ("9", "4"), ("3", "8"), ("8", "3"), ("+", "t"), ("t", "+"), ("x", "y"), ("5", "6"),
              ("-", "="), ("a", "9"), ("n", "m"), ("1", "l")]


# Correct work that looks like a slip. Each function returns
# (from lines, new line, numbers that seem to prove it wrong, other lines the checker needs).

def split_cases(r):
    a = nz(r, 1, 12)
    return [f"x^2={a * a}"], f"x={a}", {"x": -a}, {"beside": [f"x={-a}"]}


def split_product(r):
    a, b = r.sample(range(1, 10), 2)
    return [f"(x-{a})(x+{b})=0"], f"x-{a}=0", {"x": -b}, {"beside": [f"x+{b}=0"]}


def dropped_extra_root(r):
    n = nz(r, 1, 7)  # sqrt(x+n(n+1)) = x gives x = n+1 or x = -n, and -n doesn't fit
    k = n * (n + 1)
    return [f"(x-{n + 1})(x+{n})=0"], f"x={n + 1}", {"x": -n}, {"earlier": [rf"\sqrt{{x+{k}}}=x", f"x+{k}=x^2"]}


def dropped_negative_length(r):
    a, b = nz(r, 1, 9), nz(r, 1, 9)
    return [rf"x={a}\lor x={-b}"], f"x={a}", {"x": -b}, {"earlier": ["x>0"]}


def intercept(r):
    m, b = nz(r), nz(r)
    if r.random() < .5:
        return [f"y={poly([m, b])}"], "x=0", {"x": 1, "y": m + b}, {}
    return [f"y={poly([m, b])}"], f"{poly([m, b])}=0", {"x": 0, "y": b}, {}


def inverse_function(r):
    m, b = nz(r, skip=(1, -1)), nz(r)
    return [f"y={poly([m, b])}"], f"x={poly([m, b], 'y')}", {"x": 0, "y": b}, {}


def expression_to_equation(r):
    a = nz(r, 2, 9)
    f = r.choice([f"x^2-{a * a}", f"x^2-{a}x", f"{a}x-{a * 2}"])
    return [f], f"{f}=0", {"x": 1}, {}


def carried_on(r):
    a, b, c = nz(r, 2, 9), nz(r, 1, 9), nz(r, -9, 9)
    return [f"{a}x+{b}={a * c + b}"], f"={a}x", {"x": c}, {}


def new_letter(r):
    a, b, c = nz(r, 2, 9), nz(r, 1, 9), nz(r, -9, 9)
    return [f"{a}x+{b}={a * c + b}"], f"y={poly([nz(r), nz(r)])}", {"x": c, "y": 1000}, {}


def put_a_number_in(r):
    b, at = nz(r), nz(r, 2, 6)
    return [poly([1, 0, b])], f"={at}^2{b:+d}", {"x": at + 1}, {}


def looked_up_value(r):
    a, m = nz(r, 2, 9), nz(r, 2, 9)
    return [f"{m}a"], f"={m * a}", {"a": a + 1}, {"missing": [f"a={a}"]}


def real_root_only(r):
    a = nz(r, 1, 6)
    return [f"x^3={a ** 3}"], f"x={a}", None, {}


def rounded(r):
    p, q = r.choice([(1, 3), (2, 3), (5, 7), (4, 9), (7, 6), (11, 13)])
    return [f"x={num(F(p, q))}"], rf"x\approx {p / q:.3f}", None, {}


def note_beside_work(r):
    a, b = nz(r), nz(r)
    return [f"x={a}"], poly([1, 0, b]), None, {}


TRAPS = [split_cases, split_product, dropped_extra_root, dropped_negative_length, intercept, inverse_function,
         expression_to_equation, carried_on, new_letter, put_a_number_in, looked_up_value, real_root_only, rounded,
         note_beside_work]


def slip_without_equals(r):
    a, b = nz(r, 2, 9), nz(r)
    return [f"{a}({poly([1, b])})"], poly([a, b]), "expansion", f"={poly([a, a * b])}", {}


def wrong_after_putting_in(r):
    b, at = nz(r), nz(r, 3, 6)
    return [poly([1, 0, b])], f"={2 * at}{b:+d}", "arithmetic", f"={at * at}{b:+d}", {"x": str(at)}


def wrong_intercept(r):
    m, b = nz(r, 2, 9), nz(r)
    return [f"y={poly([m, b])}"], f"{times(m, 'x')}={b}", "moved-term", f"{times(m, 'x')}={-b}", {"y": "0"}


MISSES = [slip_without_equals, wrong_after_putting_in, wrong_intercept]


def fill(rng, makers, wanted, build):
    out, seen = [], set()
    tried = 0
    while len(out) < wanted:
        maker = makers[tried % len(makers)]
        tried += 1
        made = maker(rng)
        key = str(made[:2])
        if key in seen:
            continue
        seen.add(key)
        name = maker.__name__.replace("_", "-")
        out.append(build(name, sum(o["topic"] == name for o in out) + 1, *made))
    return out


def trap(name, k, before, after, tempting, context):
    missing = context.pop("missing", None)
    before, after = [tidy(t) for t in before], tidy(after)
    context = {part: [tidy(t) for t in lines] for part, lines in context.items()}
    out = {"id": f"{name}-{k:02}", "version": 16, "topic": name}
    out["step"] = step_of(out["id"], before[0], after, before[1:], **context)
    out["verdict"] = "unsure"
    if missing:
        out["higher_on_the_page"] = missing
    if tempting:
        out["tempting"] = proof_of(out["step"], {n: str(v) for n, v in tempting.items()})
    return out


def miss(name, k, before, after, reason, fix, put_in):
    out = {"id": f"{name}-{k:02}", "version": 16, "topic": name}
    out["step"] = step_of(out["id"], tidy(before[0]), tidy(after))
    return {**out, "verdict": "slip", "must_catch": False, "reason": reason, "fix": tidy(fix), "put_in": put_in}


def load(name):
    """The correct steps of a set, as plain text."""
    lines = (ROOT / "steps" / f"{name}.jsonl").read_text(encoding="utf-8").splitlines()
    return [{"topic": s["topic"], "rule": s["rule"], "sign": "=" if s["step"]["to"]["latex"].startswith("=") else "",
             "before": s["step"]["from"][0]["latex"], "after": s["step"]["to"]["latex"].removeprefix("=")}
            for s in map(json.loads, lines) if s["verdict"] == "holds"]


def verdict(step, after):
    """What a checker that trusts the text alone would say: slip, correct or unreadable."""
    try:
        return "slip" if judge(step["rule"], step["before"], after) else "correct"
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
        if same and verdict({"rule": "follows", "before": a["after"]}, b["before"]) != "slip":
            continue
        seen.add(key)
        out.append({"topic": "new-problem", "lines": [a["after"], b["before"]], "expect": "no-step",
                    "looks_like": "slip" if same else "unreadable"})
    return out


def pieces(latex):
    """The line cut at every point where the pen could pause and leave something a reader could write down."""
    cuts, depth = [], 0
    for m in TOKEN.finditer(latex):
        t = m.group()
        depth += (t in "{([") - (t in "})]") if len(t) == 1 else 0
        if depth == 0 and not t.startswith("\\"):
            digits = range(m.start() + 1, m.end() + 1) if t[0].isdigit() else [m.end()]
            cuts += digits
    return [latex[:c] for c in cuts if c < len(latex) and complete(latex[:c])]


def complete(latex):
    """Whether a line is whole apart from what comes after a final +, - or =."""
    start = latex[:-1] if latex[-1] in "+-=" else latex
    for side in re.split(r"\\lor|\\le|\\ge|[=<>]", start):
        try:
            read(side.replace(r"\pm", "+"))
        except ReadError:
            return False
    return True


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
        out.append({"topic": "half-written", "rule": s["rule"], "step": [s["before"], s["sign"] + start],
                    "verdict": "unsure", "finished": s["sign"] + s["after"], "looks_like": looks})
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
        i += len(s["sign"])
        out.append({"topic": "misread", "rule": s["rule"], "step": [s["before"], s["sign"] + after],
                    "verdict": "unsure", "expect": "ask", "written": s["sign"] + s["after"],
                    "symbol": {"at": [i, i + 1], "written": written, "read_as": read_as, "score": 0.5,
                               "others": [{"latex": written, "score": 0.4}]}, "looks_like": looks})
    return out


def main():
    rng = random.Random("1-stay-quiet")
    steps = load("algebra-signs") + load("algebra-equations")
    simple = [s for s in steps if r"\begin" not in s["before"] + s["after"]]
    out = fill(rng, TRAPS, 150, trap)
    for version, group in [(17, half_written(rng, simple, 150)), (19, misread(rng, simple, 200)),
                           (17, new_problems(rng, simple, 100))]:
        for k, s in enumerate(group, 1):
            name = f"{s['topic']}-{k:03}"
            if "step" in s:
                s["step"] = step_of(name, *s["step"])
            out.append({"id": name, "version": version, **s})
    write(ROOT / "steps" / "stay-quiet.jsonl", out)
    print("stay-quiet", len(out))
    misses = fill(rng, MISSES, 60, miss)
    write(ROOT / "steps" / "may-miss.jsonl", misses)
    print("may-miss", len(misses))


if __name__ == "__main__":
    main()
