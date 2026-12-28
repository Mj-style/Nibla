"""Makes the step sets in steps/. Usage: python tools/make_steps.py [SET ...] [--seed N] [--out DIR]

Every step is judged by prover.py before it is kept. A step written as correct that
the prover can fault stops the run, because that is a bug in a template. A slip the
prover can't prove is thrown away, because it may have come out right by accident.

A new seed gives fresh steps of the same kinds. Use one to check that the step checker
hasn't been tuned to the saved set.
"""
import argparse
import json
import pathlib
import random
import re
import uuid

import steps_algebra as alg
import steps_courses as crs
import sympy as sp

from prover import Undecided, judge, reversible, worked
from reader import symbol
from writing import exact, tidy

ROOT = pathlib.Path(__file__).parent.parent

# file name, version it is for, templates, correct steps, slips
SETS = [
    ("algebra-signs", 16, alg.SIGNS, 500, 300),
    ("algebra-equations", 25, alg.EQUATIONS, 500, 300),
    ("derivatives", 33, crs.DERIVATIVES, 300, 200),
    ("integrals", 34, crs.INTEGRALS, 300, 200),
    ("row-operations", 35, crs.MATRICES, 300, 200),
    ("odes", 36, crs.ODES, 200, 150),
    ("units", 37, crs.UNITS, 60, 60),
]


# Our names for mistakes, and the reason codes in the shared hint format. A new kind must be added here.
REASONS = dict.fromkeys((
    "added-denominators", "added-different-units", "added-instead", "added-the-limits", "cancelled-one-term",
    "changed-one-side", "constant-in-the-wrong-place", "converted-the-wrong-way", "differentiated-instead",
    "divided-one-term", "dropped-log", "forgot-to-divide", "ignored-units", "kept-the-constant", "kept-the-old-limits",
    "lost-absolute-value", "lost-the-half", "lost-the-square", "missed-chain-rule", "missed-du", "missed-last-column",
    "missing-constant", "multiplied-instead-of-divided", "multiplied-one-side", "power-missed-the-number",
    "power-not-lowered", "power-raised", "product-of-derivatives", "quotient-of-derivatives", "rearranged-wrongly",
    "repeated-root", "root-left-inside", "separated-wrongly", "subtracted-instead-of-dividing", "subtracted-one-side",
    "swapped-numbers", "treated-as-a-power", "wrong-constant", "wrong-kind-of-solution", "wrong-log-rule",
    "wrong-power-rule", "wrong-unit"), "other") | {
    "flipped-sign": "sign", "distributed-once": "expansion", "missing-middle-term": "expansion",
    "squared-each-term": "expansion", "multiplied-one-term": "expansion", "moved-without-flipping": "moved-term",
    "lost-solution": "lost-solution", "inequality-not-flipped": "inequality-direction", "wrong-arithmetic": "arithmetic",
}
# Rules whose second line carries on from the first, so it starts with an equals sign.
CONTINUES = ("same-value", "antiderivative", "units")
# Slips in these can be shown by putting numbers into both lines.
BY_NUMBERS = ("same-value", "follows")


def quote(name, k, latex):
    """A line of math with an id, as the shared step format wants."""
    return {"line": str(uuid.uuid5(uuid.NAMESPACE_URL, f"nibla-testset/{name}/{k}")), "latex": latex}


def step_of(name, before, after, extra=(), **more):
    lines = {"from": [before, *extra], "to": [after], **more}
    k, out = 0, {}
    for part, texts in lines.items():
        out[part] = []
        for t in texts:
            out[part].append(quote(name, k, t))
            k += 1
    out["to"] = out["to"][0]
    return out


def proof_of(step, point):
    """The proof in the shared hint format: numbers, and what every line comes to."""
    point = {symbol(k): sp.sympify(v, locals={k: symbol(k)}) for k, v in point.items()}
    out = {"values": {str(k): exact(v) for k, v in point.items()}}
    out["from"] = [worked(q["latex"], point) for q in step["from"]]
    for part in ("earlier", "beside"):
        if part in step:
            out[part] = [worked(q["latex"], point) for q in step[part]]
    out["to"] = worked(step["to"]["latex"], point, borrowed=out["from"][0][-1][-1])

    def spell(rows):
        return [[tidy(exact(v)) for v in row] for row in rows]

    out["values"] = {k: tidy(v) for k, v in out["values"].items()}
    return {k: v if k == "values" else spell(v) if k == "to" else [spell(line) for line in v] for k, v in out.items()}


def letters(latex):
    return set(re.sub(r"\\[a-zA-Z]+|[^a-zA-Z]", "", latex)) - {"e"}


def draw(template, rng):
    relation, before, after, slips, *given = template(rng)
    ode = relation in ("ode", "characteristic")

    def spelled(latex):
        return tidy(latex, ode)

    slips = [tuple(spelled(t) if k else t for k, t in enumerate(slip)) for slip in slips]
    return relation, spelled(before), spelled(after), slips, [spelled(g) for g in given[0]] if given else []


def make(name, version, templates, correct, slips, seed):
    rng = random.Random(f"{seed}-{name}")
    algebra = version in (16, 25)
    seen, out = set(), []
    for verdict, wanted in (("holds", correct), ("slip", slips)):
        kept = tried = turn = 0
        while kept < wanted:
            # Each template gets 10 tries at its turn, so a fussy one still gets its share.
            template = templates[turn // 10 % len(templates)]
            turn += 1
            tried += 1
            if tried > 60 * wanted:
                raise SystemExit(f"{name}: templates ran out at {kept} {verdict} steps")
            rule, before, right, wrong, given = draw(template, rng)
            topic = template.__name__ if algebra else template.__name__.split("_", 1)[1]
            fault = judge(rule, before, right, given)
            if fault:
                raise SystemExit(f"{template.__name__} wrote a wrong step: {before} -> {right}: {fault}")
            first, second, mistake = before, right, None
            if verdict == "slip":
                mistake, second, *changed = rng.choice(wrong)
                first = changed[0] if changed else before
                # Two mistakes can end in the same line. Then nobody can say which one was made.
                if len({REASONS[m] for m, line, *_ in wrong if line == second}) > 1:
                    continue
            if (first, second, *given) in seen or first == second:
                continue
            if mistake:
                try:
                    evidence = judge(rule, first, second, given)
                except Undecided:
                    continue
                if not evidence:
                    continue
                # A slip that makes a letter vanish must be "unsure", so it can't be in this set.
                if algebra and r"\begin" not in first and not (
                        letters(first) == letters(second) == set(evidence["at"])):
                    continue
            seen.add((first, second, *given))
            kept += 1
            turn += -turn % 10
            sign = "=" if rule in CONTINUES else ""
            record = {"id": f"{name}-{'c' if verdict == 'holds' else 's'}{kept:03}", "version": version,
                      "topic": topic.replace("_", "-"), "rule": rule}
            is_note = rule == "row-equivalent"  # a label such as R_1 -> R_1 + 2R_2, not a line of math
            record["step"] = step_of(record["id"], first, sign + second, () if is_note else given)
            if is_note:
                record["note"] = given[0]
            record["verdict"] = verdict
            if mistake:
                record["reason"] = REASONS[mistake]
                record["mistake"] = mistake
                if rule in BY_NUMBERS:
                    record["proof"] = proof_of(record["step"], evidence["at"])
                else:
                    record["evidence"] = evidence
                if first == before:
                    record["fix"] = sign + right
            elif rule == "follows" and not reversible(before, right):
                record["adds_solutions"] = True
            out.append(record)
    return out


def write(path, records):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in records), encoding="utf-8", newline="\n")


def main():
    args = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    args.add_argument("sets", nargs="*", help="which sets to make; all of them if left out")
    args.add_argument("--seed", type=int, default=1)
    args.add_argument("--out", type=pathlib.Path, default=ROOT / "steps")
    args = args.parse_args()
    unknown = set(args.sets) - {s[0] for s in SETS}
    if unknown:
        raise SystemExit(f"no such set: {', '.join(sorted(unknown))}")
    for name, *rest in SETS:
        if args.sets and name not in args.sets:
            continue
        records = make(name, *rest, args.seed)
        write(args.out / f"{name}.jsonl", records)
        print(name, len(records))


if __name__ == "__main__":
    main()
