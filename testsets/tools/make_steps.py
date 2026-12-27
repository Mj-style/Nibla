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

import steps_algebra as alg
import steps_courses as crs
from prover import Undecided, judge, reversible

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


def draw(template, rng):
    relation, before, after, slips, *given = template(rng)
    return relation, before, after, slips, given[0] if given else []


def make(name, version, templates, correct, slips, seed):
    rng = random.Random(f"{seed}-{name}")
    seen, out = set(), []
    for expect, wanted in (("correct", correct), ("slip", slips)):
        kept = tried = 0
        while kept < wanted:
            template = templates[tried % len(templates)]
            tried += 1
            if tried > 60 * wanted:
                raise SystemExit(f"{name}: templates ran out at {kept} {expect} steps")
            relation, before, after, wrong, given = draw(template, rng)
            kind = template.__name__.split("_", 1)[-1] if templates not in (alg.SIGNS, alg.EQUATIONS) else template.__name__
            step = {"id": "", "version": version, "topic": kind.replace("_", "-"), "expect": expect,
                    "relation": relation, "before": before, "after": after}
            if given:
                step["given"] = given
            if expect == "slip":
                if not wrong:
                    continue
                step["slip"], step["after"], *changed = rng.choice(wrong)
                if changed:  # the slip is in the first line, so there is no corrected second line
                    step["before"] = changed[0]
                else:
                    step["corrected"] = after
            key = (step["before"], step["after"])
            if key in seen or key[0] == key[1]:
                continue
            fault = judge(relation, before, after, given)
            if fault:
                raise SystemExit(f"{template.__name__} wrote a wrong step: {before} -> {after}: {fault}")
            if expect == "slip":
                try:
                    step["proof"] = judge(relation, step["before"], step["after"], given)
                except Undecided:
                    continue
                if not step["proof"]:
                    continue
            elif relation == "follows" and not reversible(before, after):
                step["adds_solutions"] = True
            seen.add(key)
            kept += 1
            step["id"] = f"{name}-{'c' if expect == 'correct' else 's'}{kept:03}"
            out.append(step)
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
