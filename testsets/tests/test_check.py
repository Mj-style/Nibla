"""The checks must notice a wrong answer, or they prove nothing."""
import copy
import json
import pathlib
import re

import pytest
from check import check_record
from student_habits import NOTATION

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


def habit(number, to=None, **fields):
    """A student-habits step with another second line, or with other fields. None takes a field out."""
    def change(r):
        r["step"]["to"]["latex"] = to or r["step"]["to"]["latex"]
        r.update(fields)
        for key in [k for k, v in fields.items() if v is None]:
            del r[key]
    return ("steps/student-habits", {"id": f"student-habits-{number:03}"}), change


def wrong(number, above, to, **fields):
    """A student-habits step with another line above as well, for a wrong line no real step comes near."""
    match, change = habit(number, to, **fields)

    def both(r):
        r["step"]["from"][0]["latex"] = above
        change(r)
    return match, both


def twice_given(number, above, values, to):
    """A same-value step whose page gives one letter two values. The step needs as many lines as are given."""
    match, change = wrong(number, above, to)

    def lines_above(r):
        change(r)
        for line, latex in zip(r["step"]["from"][1:], values, strict=True):
            line["latex"] = latex
    return match, lines_above


def two_above(number, first_line, second_line, to):
    """A step with two lines above, both replaced."""
    match, change = wrong(number, first_line, to)

    def both(r):
        r["step"]["from"][1]["latex"] = second_line
        change(r)
    return match, both


def other_line(number, key, latex):
    """A step with another line higher up or beside."""
    match, change = habit(number)

    def also(r):
        r["step"][key][0]["latex"] = latex
        change(r)
    return match, also


def other_line_around(number, key, above, to, latex):
    """The same, with the lines above and below replaced too, so that only the line higher up or beside is odd."""
    match, change = other_line(number, key, latex)

    def around(r):
        change(r)
        r["step"]["from"][0]["latex"] = above
        r["step"]["to"]["latex"] = to
    return match, around


# The fields of a step that is proven as it stands, with no reading of its own.
PROVEN = {"meant": None, "why": None, "verdict": "holds"}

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
    "habit with the wrong meaning": (("steps/student-habits", {"habit": "constant-c", "verdict": "unsure"}), put("constant", {"C": ["5C"]})),
    "habit that loses a solution": (("steps/student-habits", {"topic": "absolute-values", "habit": "short-solutions"}), lambda r: r["step"].pop("beside")),
    "habit with an unknown name": habit(307, habit="banana"),
    "habit for the wrong version": habit(307, version=17),
    "habit, side work": habit(307, r"12\cdot2=25"),
    "habit, side work with an inequality": habit(317, "2^{2}-4(1)(7)=-24>0"),
    "habit, running on from another number": habit(280, r"=4\cdot5=21+2=23"),
    "habit, side work about nothing above": habit(307, about="99"),
    "habit, side work about nothing in it": habit(307, about="7"),
    "habit, antiderivative": habit(181, r"=\int u^{5}\,du"),
    "habit, antiderivative without + C": habit(254, r"=\frac{(x+1)^{3}}{3}"),
    "habit, derivative": habit(224, r"y'=(\cos(3x))(2)"),
    "habit, rounding": habit(123, "x=2.34"),
    "habit, new letter that isn't new": habit(148, r"\text{let }x=x^{2}"),
    "habit, new letter for nothing above": habit(148, r"\text{let }u=x^{2}+7"),
    "habit, case that isn't a solution": habit(484, r"x=0\lor x=5"),
    "habit, gains a solution": habit(161, adds_solutions=None),
    "habit, constant with an x in it": habit(225, "y=x+C", constant={"C": ["2C+x"]}),
    "habit, condition that isn't on the page": habit(27, "x=7", when=["x>4"], why="It counts.", verdict="unsure"),
    "habit, rounding with two relations": wrong(123, "3x=7", r"x=\frac{7}{3}=9.99"),
    "habit, rounding that is an inequality": wrong(123, "3x=7", "x>2.33", **PROVEN),
    "habit, rounding another letter": wrong(123, "x^{2}=2", r"x\approx1.41\lor y\approx-1.41", **PROVEN),
    "habit, wrong decimal after or": wrong(288, "x^{2}=2", r"x=\sqrt{2}\approx1.41\lor x=-\sqrt{2}\approx-9.99"),
    "habit, rounded to a whole number": wrong(107, r"\frac{1}{3}", "=0"),
    "habit, coefficients out of standard form": wrong(154, "x^{2}=5x-6", r"\text{so }b=-6", about="6"),
    "habit, bracket round a subtraction": wrong(198, r"5\cdot4", "=5-2^{2}"),
    "habit, derivative of another letter": wrong(224, "y=x^{2}", "z'=2x"),
    "habit, derivative inequality": wrong(224, "y=x^{2}", "y'>2x"),
    "habit, + C without an integral": wrong(250, "3x^{2}", "=3x^{2}+C"),
    "habit, antiderivative in another letter": wrong(250, r"\int 5\,dt", "=5x+C"),
    "habit, antiderivative after another value": wrong(250, r"\int 2x\,dx", "5=x^{2}+C"),
    "habit, definition without let": wrong(148, "3y=9", "x=3"),
    "habit, x as a constant": wrong(225, "y=3C", "y=3x", constant={"x": ["C"]}),
    "habit, running with a number from nowhere": wrong(280, r"2+3\cdot4", "=2+3=5+9=14"),
    "habit, running from inside a number": wrong(281, r"12\cdot2+1", r"=2\cdot2=4+21=25"),
    "habit, false side work after or": habit(302, r"34\cdot3=102\lor1=2"),
    "habit, a second statement after a comma": habit(5, r"=x^{3}+4x^{2}+x-6,\ 999=x^{3}+4x^{2}+x-6"),
    "habit, constant that is squared": habit(250, "=3x^{2}+C^{2}"),
    "habit, derivative of a function of t": wrong(224, "y=t^{2}", "y'=0"),
    "habit, new letter for a number": habit(148, r"\text{let }u=2"),
    "habit, extra answer after two lines": habit(166, r"\text{so }y=3\lor y=999"),
    "habit, extra answer after squaring": habit(161, r"x+6=x^{2}\lor x=999"),
    "habit, only a rounded number": habit(166, r"\text{so }2\approx2.00"),
    # The line above says two things, so carrying on from one of them loses the other.
    "habit, lost plus-minus answer": wrong(5, r"x=\frac{6\pm2}{2}", "=4"),
    "habit, lost plus-minus answer, named": wrong(5, r"x=\frac{6\pm2}{2}", "x=4"),
    "habit, lost answer after or": wrong(5, r"x=4\lor x=2", "=4"),
    "habit, lost answer after the word or": wrong(5, r"x=4\text{ or }x=2", "x=4"),
    "habit, lost answer after an unspaced or": wrong(5, r"x=4\text{or}x=2", "x=2"),
    "habit, lost answer after a comma": wrong(5, r"x=4,\ x=2", "=2"),
    "habit, lost case": wrong(5, r"\begin{cases}x=4\\x=2\end{cases}", "x=2"),
    "habit, lost plus-minus integral": wrong(181, r"\int(2x\pm1)\,dx", "=x^{2}+x+C"),
    # Only the antiderivative rule may work out an integral, or the + C is never asked for.
    "habit, no + C under same value": wrong(5, r"\int 6x\,dx", "=3x^{2}"),
    "habit, no + C under follows": wrong(27, r"y=\int 2x\,dx", "y=x^{2}", adds_solutions=None),
    "habit, no + C as side work": habit(332, r"\int 2x\,dx=x^{2}"),
    # A number put in for a letter has to be on the page, and has to go everywhere.
    "habit, value put in only on the right": habit(54, "f(x)=2(3)^{2}-3=15"),
    "habit, letter left where a value went": habit(54, "f(3)=2x^{2}-3=15"),
    "habit, letter left in one place": habit(54, "f(3)=18-x=15"),
    "habit, letter left at the end": habit(54, "f(3)=15=2x^{2}-x"),
    "habit, value that isn't the one written": habit(54, "f(x)=15"),
    "habit, value the page never gave": wrong(54, "y=2x+1", "y=7"),
    "habit, value for another function": wrong(54, "g(x)=2x^{2}-x", "f(3)=18-3=15"),
    "habit, value for another letter": habit(54, "f(3)=15", put_in={"t": "3"}),
    "habit, letter given two values": twice_given(53, "x^{2}", ["x=2", "x=3"], "=9"),
    "habit, side work about an empty text": habit(307, "3=3", about=""),
    "habit, lost answer after and": wrong(5, r"x=4\text{ and }x=2", "x=2"),
    "habit, lost answer after a space": wrong(5, r"x=4\quad x=2", "x=2"),
    "habit, no + C in a definite integral": wrong(27, r"y=\int x\,dx", r"y=\frac{x^{2}}{2}", adds_solutions=None),
    "habit, no + C with the integral inside a power": wrong(250, r"e^{\int 2x\,dx}", "=e^{x^{2}}+C"),
    # Carried on with an equals sign, so the line above may not say less or more.
    "habit, less than turned into equals": wrong(5, r"x<\frac{8}{2}", "=4"),
    "habit, less than turned into a named equals": wrong(5, r"x<\frac{8}{2}", "x=4"),
    "habit, at least turned into equals": wrong(5, r"x\ge\frac{6}{2}", "x=3"),
    "habit, at most turned into equals": wrong(5, r"x\le\frac{6}{2}", "x=3"),
    "habit, greater than turned into equals": wrong(5, r"x>\frac{6}{2}", "=3"),
    "habit, not equal turned into equals": wrong(5, r"x\ne\frac{6}{2}", "x=3"),
    "habit, two-sided turned into equals": wrong(5, r"-3<x<\frac{10}{2}", "=5"),
    "habit, two inequalities with a space": wrong(5, "x>4x>2", "=2"),
    "habit, approximately turned into equals": wrong(5, r"x\approx\frac{8}{2}", "x=4"),
    # With a condition on the page, an inequality may not gain solutions either.
    "habit, wider inequality beside a condition": wrong(485, "2n<6", "n<4"),
    "habit, equals let into an inequality beside a condition": wrong(485, "2n<6", r"n\le3"),
    "habit, equals let in with another letter": wrong(486, "3w+2<20", r"w\le6"),
    "habit, wider inequality from two lines": two_above(36, "2x<6", "x+1>0", "-1<x<4"),
    "habit, one of two inequalities dropped": two_above(36, "2x<6", "x+1>0", "x<3"),
    # SymPy gives a negative number no real odd root, so solving with one can lose an answer.
    "habit, lost answer with a two-thirds power": wrong(27, r"x^{\frac{2}{3}}=4", "x=8"),
    "habit, lost answer with a four-thirds power": wrong(27, r"x^{\frac{4}{3}}=16", "x=8"),
    "habit, lost answer with a cube root power": wrong(27, r"x^{\frac{1}{3}}=x", r"x=0\lor x=1"),
    "habit, lost answer with a decimal power": wrong(27, "x^{0.4}=4", "x=32"),
    "habit, lost answer with a negative power": wrong(27, r"x^{-\frac{2}{3}}=\frac{1}{4}", "x=8"),
    "habit, lost answer with a power of a power": wrong(27, r"(x^{\frac{1}{3}})^{2}=4", "x=8"),
    "habit, lost answer rounded": wrong(123, r"x^{\frac{2}{3}}=2", r"x\approx2.83", **PROVEN),
    # Each place the prover reads an inequality or an odd root from.
    "habit, wider inequality after an equals sign": two_above(36, "2x<6", "x+1>0", r"3=3,\ x<4"),
    "habit, wider inequality that says it gains solutions": wrong(27, "2x<6", "x<4", adds_solutions=True),
    "habit, gained answer with a power in the new line": wrong(27, "x=8", r"x^{\frac{2}{3}}=4", adds_solutions=None),
    "habit, lost answer with a power higher up": other_line_around(485, "earlier", "n^{2}=64", "n=8", r"n^{\frac{2}{3}}=4"),
    "habit, gained answer with a power beside": other_line_around(491, "beside", "(x-1)(x-8)=0", "x=1", r"x^{\frac{2}{3}}=4"),
    "habit, integral higher up": other_line(485, "earlier", r"n>\int_{0}^{1}0\,dt"),
    "habit, integral beside": other_line(491, "beside", r"x+1=-\int_{0}^{6}1\,dt"),
    "misread": (("steps/stay-quiet", {"topic": "misread"}), lambda r: r["symbol"].__setitem__("written", "?")),
}


@pytest.mark.parametrize("case", CASES)
def test_a_wrong_record_is_reported(case):
    (name, match), change = CASES[case]
    record = first(name, **match)
    assert complaint(record) is None
    assert complaint(spoiled(record, change))


def test_a_habit_line_is_read_from_the_line_itself():
    """These lines are proven through another way to write them, so changing their first number must still be noticed."""
    steps = [r for r in load("steps/student-habits").values()
             if "meant" in r or "constant" in r or any(re.search(old, r["step"]["to"]["latex"]) for old, _ in NOTATION)]
    assert len(steps) > 20
    for record in steps:
        assert complaint(record) is None
        latex = record["step"]["to"]["latex"]
        raised = re.sub(r"\d+", lambda m: str(int(m[0]) + 1), latex, count=1)
        if raised == latex:  # no number to raise, as in y=Ce^{x}
            raised = latex + "+1"
        assert complaint(spoiled(record, lambda r: r["step"]["to"].__setitem__("latex", raised))), raised


RIGHT = {
    "inequality beside a condition": wrong(485, "2n<6", "n<3"),
    "inequality with the condition kept": wrong(485, "2n<6", "0<n<3"),
    "inequality from two lines": two_above(36, "2x<6", "x+1>0", "-1<x<3"),
    "inequality that needs the condition higher up": other_line_around(485, "earlier", "|n|<3", "n<3", "n>0"),
    "inequality that needs the other line above": two_above(36, "|x|<3", "x+3>0", "x<3"),
    "even root power": wrong(27, r"x^{\frac{3}{2}}=8", "x=4"),
    "cube root sign": wrong(27, r"\sqrt[3]{x}=-2", "x=-8"),
    "fraction power only rewritten": habit(341),
}


@pytest.mark.parametrize("case", RIGHT)
def test_a_right_line_still_passes(case):
    (name, match), change = RIGHT[case]
    assert complaint(spoiled(first(name, **match), change)) is None
