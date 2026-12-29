"""The checks must notice a wrong answer, or they prove nothing."""
import copy
import json
import pathlib

import pytest
from check import check_record

ROOT = pathlib.Path(__file__).parent.parent


def load(name):
    lines = (ROOT / f"{name}.jsonl").read_text(encoding="utf-8").splitlines()
    return {r["id"]: r for r in map(json.loads, lines)}


def first(name, **match):
    return next(r for r in load(name).values() if all(r.get(k) == v for k, v in match.items()))


def complaint(record):
    return check_record(json.dumps(record))


def spoiled(record, change):
    record = copy.deepcopy(record)
    change(record)
    return record


def put(key, value):
    return lambda r: r.__setitem__(key, value)


CASES = {
    "decimal": (("problems/arithmetic-and-systems", {"topic": "arithmetic"}), put("decimal", "123.4")),
    "system": (("problems/arithmetic-and-systems", {"solutions": "one"}), lambda r: r["answer"].__setitem__("x", "99")),
    "no solution": (("problems/arithmetic-and-systems", {"solutions": "none"}), put("solutions", "infinitely-many")),
    "determinant": (("problems/matrices", {"topic": "determinant"}), lambda r: r.update(answer="1234", decimal="1234")),
    "inverse": (("problems/matrices", {"topic": "inverse"}), lambda r: r["matrix"][0].__setitem__(0, "7")),
    "product": (("problems/matrices", {"topic": "product"}), lambda r: r["matrix"][0].__setitem__(0, "777")),
    "row reduce": (("problems/matrices", {"topic": "row-reduce"}), lambda r: r["matrix"][0].__setitem__(0, "0")),
    "derivative": (("problems/derivatives-and-integrals", {"topic": "derivative"}), put("answer", "x")),
    "indefinite": (("problems/derivatives-and-integrals", {"topic": "indefinite-integral"}), put("answer", "x^{7}+C")),
    "definite": (("problems/derivatives-and-integrals", {"topic": "definite-integral"}), lambda r: r.update(answer="50", decimal="50")),
    "graph": (("problems/graphs", {}), lambda r: r["points"].__setitem__(44, [r["points"][44][0], "55.5"])),
    "limit": (("problems/limits-series-eigen", {"topic": "limit"}), lambda r: r.update(answer="77", decimal="77")),
    "series": (("problems/limits-series-eigen", {"topic": "series"}), lambda r: r.update(answer="77", decimal="77")),
    "taylor": (("problems/limits-series-eigen", {"topic": "taylor"}), lambda r: r["coefficients"].__setitem__(0, "77")),
    "eigen": (("problems/limits-series-eigen", {"topic": "eigen"}), lambda r: r["eigen"][0].__setitem__("value", "77")),
    "partial": (("problems/calculus-3", {"topic": "partial-derivative"}), put("answer", "x")),
    "gradient": (("problems/calculus-3", {"topic": "gradient"}), lambda r: r["answer"].__setitem__(0, "77")),
    "triple": (("problems/calculus-3", {"topic": "triple-integral"}), lambda r: r.update(answer="777", decimal="777")),
    "ode": (("problems/odes", {"topic": "ode-order-2"}), put("answer", "y=C_{1}x+C_{2}")),
    "ode constant": (("problems/odes", {"topic": "ode-order-1"}), put("answer", "y=0")),
    "physics": (("problems/physics", {}), put("decimal", "1234567")),
    "slip called right": (("steps/algebra-signs", {"verdict": "slip"}), put("verdict", "holds")),
    "right called slip": (("steps/algebra-signs", {"verdict": "holds"}), put("verdict", "slip")),
    "wrong fix": (("steps/algebra-signs", {"verdict": "slip"}), put("fix", "=x+12345")),
    "wrong proof": (("steps/algebra-equations", {"verdict": "slip"}), lambda r: r["proof"].__setitem__("to", [["1", "1"]])),
    "wrong reason": (("steps/algebra-signs", {"mistake": "flipped-sign"}), put("reason", "expansion")),
    "proof of nothing": (("steps/algebra-equations", {"topic": "divide", "verdict": "slip"}), lambda r: r["proof"]["values"].clear()),
    "row note": (("steps/row-operations", {"verdict": "holds", "topic": "add"}), put("note", r"R_{1}\to 5R_{1}")),
    "row note on a slip": (("steps/row-operations", {"verdict": "slip"}), put("note", r"R_{1}\to 5R_{1}")),
    "line beside": (("steps/stay-quiet", {"topic": "split-cases"}), lambda r: r["step"]["beside"][0].__setitem__("latex", "x=99")),
    "line above": (("steps/stay-quiet", {"topic": "dropped-negative-length"}), lambda r: r["step"]["earlier"][0].__setitem__("latex", "x<999")),
    "miss that is right": (("steps/may-miss", {}), lambda r: r["step"]["to"].__setitem__("latex", r["fix"])),
    "miss with a wrong fix": (("steps/may-miss", {}), put("fix", "=x+12345")),
    "break": (("problems/graphs", {"latex": r"y=\tan(x)"}), put("breaks", [])),
    "kind of break": (("problems/graphs", {"latex": r"y=\tan(x)"}), lambda r: r["breaks"][0].__setitem__("kind", "hole")),
    "vectors": (("problems/physics", {"topic": "vectors"}), lambda r: r.__setitem__("question", r["question"].replace("(", "(1", 1))),
    "unit": (("problems/physics", {"topic": "forces"}), put("unit", "kg")),
    "formula": (("problems/physics", {"topic": "energy"}), put("formula", "K=mv")),
    "cases without the other case": (("steps/stay-quiet", {"topic": "split-cases"}), lambda r: (r["step"].pop("beside"), r["tempting"].pop("beside"))),
    "no line above": (("steps/stay-quiet", {"topic": "dropped-extra-root"}), lambda r: (r["step"].pop("earlier"), r["tempting"].pop("earlier"))),
    "value higher up": (("steps/stay-quiet", {"topic": "looked-up-value"}), put("higher_on_the_page", ["a=99"])),
    "no value higher up": (("steps/stay-quiet", {"topic": "looked-up-value"}), lambda r: r.pop("higher_on_the_page")),
    "wrong root": (("steps/stay-quiet", {"topic": "real-root-only"}), lambda r: r["step"]["to"].__setitem__("latex", "x=99")),
    "wrong rounding": (("steps/stay-quiet", {"topic": "rounded"}), lambda r: r["step"]["to"].__setitem__("latex", r"x\approx 9.999")),
    "note that can't be read": (("steps/stay-quiet", {"topic": "note-beside-work"}), lambda r: r["step"]["to"].__setitem__("latex", r"x^{2}+\frac{")),
    "new problem that is a step": (("steps/stay-quiet", {"topic": "new-problem"}), put("lines", ["2x=4", "x=2"])),
    "new problem that can't be read": (("steps/stay-quiet", {"topic": "new-problem"}), put("lines", ["x=2", r"\frac{x"])),
    "what new problem looks like": (("steps/stay-quiet", {"topic": "new-problem", "looks_like": "slip"}), put("looks_like", "unreadable")),
    "what half looks like": (("steps/stay-quiet", {"topic": "half-written", "looks_like": "slip"}), put("looks_like", "correct")),
    "what misread looks like": (("steps/stay-quiet", {"topic": "misread", "looks_like": "slip"}), put("looks_like", "correct")),
    "misread with no choice": (("steps/stay-quiet", {"topic": "misread"}), lambda r: r["symbol"].__setitem__("others", [])),
    "unknown mistake": (("steps/algebra-equations", {"mistake": "wrong-log-rule"}), put("mistake", "banana")),
    "missing fix": (("steps/algebra-signs", {"verdict": "slip"}), lambda r: r.pop("fix")),
    "fix that repeats": (("steps/algebra-signs", {"verdict": "slip", "rule": "same-value"}), lambda r: r.__setitem__("fix", "=" + r["step"]["from"][0]["latex"])),
    "gains a solution": (("steps/algebra-equations", {"adds_solutions": True}), lambda r: r.pop("adds_solutions")),
    "gains nothing": (("steps/algebra-equations", {"topic": "divide", "verdict": "holds"}), put("adds_solutions", True)),
    "version": (("steps/algebra-signs", {}), put("version", 17)),
    "line id": (("steps/algebra-signs", {}), lambda r: r["step"]["to"].__setitem__("line", r["step"]["from"][0]["line"])),
    "verdict": (("steps/algebra-signs", {}), put("verdict", "maybe")),
    "reason for a miss": (("steps/may-miss", {}), put("reason", "other")),
    "few points": (("problems/graphs", {}), lambda r: r.__setitem__("points", r["points"][:3])),
    "torque without a vector": (("problems/physics", {"topic": "vectors", "unit": "N m"}), lambda r: r.pop("vector")),
    "habit that is a slip": (("steps/student-habits", {"habit": "one-jump"}), lambda r: r["step"]["to"].__setitem__("latex", "=x^{2}+49")),
    "habit without a reason": (("steps/student-habits", {"verdict": "unsure"}), lambda r: r.pop("why")),
    "habit called proven": (("steps/student-habits", {"verdict": "unsure"}), put("verdict", "holds")),
    "habit with the wrong meaning": (("steps/student-habits", {"habit": "constant-c", "verdict": "unsure"}), put("constant", ["5C"])),
    "habit that loses a solution": (("steps/student-habits", {"topic": "absolute-values", "habit": "short-solutions"}), lambda r: r["step"].pop("beside")),
    "misread": (("steps/stay-quiet", {"topic": "misread"}), lambda r: r["symbol"].__setitem__("written", "?")),
}


@pytest.mark.parametrize("case", CASES)
def test_a_wrong_record_is_reported(case):
    (name, match), change = CASES[case]
    record = first(name, **match)
    assert complaint(record) is None
    assert complaint(spoiled(record, change))
