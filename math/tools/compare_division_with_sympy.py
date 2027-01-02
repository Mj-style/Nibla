"""Makes random equations with x under a division, and checks Nibla's answers with SymPy.

An equation may have the letters a and b in it. Then numbers are put in for them, many times, and
SymPy solves what is left. Where Nibla's conditions hold, its answer has to be right. And every
factor of every condition has to be needed by itself: somewhere only that factor is 0, and there
the answer has to be wrong. A factor for which no such place is tried is counted, not judged.

Nibla may refuse an equation, and this prints how often it does. It isn't part of test.mjs.

    python compare_division_with_sympy.py [how many] [seed]
"""
import json
import random
import re
import subprocess
import sys
from itertools import product
from pathlib import Path

import sympy as sp
from sympy.polys.fields import field

from compare_with_sympy import read_answer

X = sp.Symbol("x")
A, B = sp.symbols("a b")
PLAIN = field("x", sp.QQ)
WITH_ROOT = field("x", sp.QQ.algebraic_field(sp.sqrt(2)))
# 0, 1 and -1 are where a condition most often matters.
VALUES = [sp.Rational(n) for n in ("0", "1", "-1", "2", "-2", "1/2", "-1/3", "3", "4", "7/5")]


class Undefined(Exception):
    """A division by something that is 0 for every x."""


# ---- Random equations. Each part is (its LaTeX, a function that works it out). ----
# The function gets the numbers for the letters, and a list to add everything it divides by to.


def constant(latex, value):
    return latex, lambda at, divided: at["field"].from_expr(sp.sympify(value))


def variable(name):
    return name, lambda at, divided: at[name]


def add(one, two):
    return f"{one[0]}+{two[0]}", lambda at, divided: one[1](at, divided) + two[1](at, divided)


def times(one, two):
    return rf"\left({one[0]}\right)\left({two[0]}\right)", lambda at, divided: one[1](at, divided) * two[1](at, divided)


def power(base, n):
    return rf"\left({base[0]}\right)^{{{n}}}", lambda at, divided: base[1](at, divided) ** n


def over(divisor, divided):
    if divisor == 0:
        raise Undefined
    divided.append(divisor)
    return divisor


def fraction(top, bottom):
    def work(at, divided):
        above = top[1](at, divided)
        return above / over(bottom[1](at, divided), divided)

    return rf"\frac{{{top[0]}}}{{{bottom[0]}}}", work


def inverse_determinant(entries, added):
    """The determinant of the inverse of a matrix, with a number added to its first entry."""

    def work(at, divided):
        a, b, c, d = [entry[1](at, divided) for entry in entries]
        size = over(a * d - b * c, divided)
        return (d / size + added[1](at, divided)) * (a / size) - b * c / size**2

    a, b, c, d = [entry[0] for entry in entries]
    matrix = rf"\begin{{pmatrix}}{a}&{b}\\{c}&{d}\end{{pmatrix}}^{{-1}}"
    other = rf"\begin{{pmatrix}}{added[0]}&0\\0&0\end{{pmatrix}}"
    return rf"\det({matrix}+{other})", work


def small(kind):
    """Something without x in it."""
    pick = random.random()
    if kind != "numbers" and pick < 0.45:
        return variable(random.choice("ab"))
    if kind == "roots" and pick < 0.7:
        return constant(r"\sqrt{2}", sp.sqrt(2))
    n = random.choice([-3, -2, -1, 1, 2, 3])
    return constant(f"({n})", n)


def linear(kind):
    front = constant("1", 1)
    if random.random() < 0.6:
        front = small(kind)
        if kind != "numbers" and random.random() < 0.2:
            front = times(front, small(kind))
    end = small(kind)
    return add(times(front, variable("x")), end)


def factor(kind):
    pick = random.random()
    if pick < 0.12:
        return variable("x")
    if pick < 0.27:
        return add(power(variable("x"), random.choice([2, 2, 3])), small(kind))
    if pick < 0.35:
        return add(power(variable("x"), 2), linear(kind))
    return linear(kind)


def squares():
    """A sum of squares on the top, which is 0 only where several things are 0 at once."""
    front = constant("1", 1)
    if random.random() < 0.4:
        front = power(small("letters"), 2)
    top = add(times(front, power(variable("x"), 2)), power(small("letters"), 2))
    if random.random() < 0.5:
        top = add(top, power(small("letters"), 2))
    if random.random() < 0.3:
        top = times(factor("letters"), top)
    if random.random() < 0.2:
        top = times(add(power(variable("a"), 2), power(variable("b"), 2)), top)
    return with_right(fraction(top, factor("letters")), constant("0", 0))


def both_zero():
    """Something that is 0 at one place only, such as (a-1)^2+(b-2)^2."""
    squares_of = []
    for letter in "ab":
        shift = random.choice([0, 0, -1, -2])
        squares_of.append(power(add(variable(letter), constant(f"({shift})", shift)), 2))
    return add(*squares_of)


def products():
    """Conditions multiplied together, and divisions by a letter alone."""
    def piece():
        pick = random.random()
        if pick < 0.35:
            return both_zero()
        if pick < 0.7:
            return add(add(variable("a"), variable("b")), constant("(-1)", -1))
        return add(variable(random.choice("ab")), small("numbers"))

    front = times(piece(), piece())
    pick = random.random()
    if pick < 0.35:
        top = times(front, add(power(variable("x"), 2), constant("1", 1)))
    elif pick < 0.6:
        top = add(power(variable("x"), 2), power(front, 2))
    else:
        top = factor("letters")
    left = fraction(top, factor("letters"))
    if random.random() < 0.3:
        left = fraction(factor("letters"), times(front, factor("letters")))
    right = constant("0", 0)
    if random.random() < 0.5:
        alone = fraction(constant("1", 1), random.choice([variable("a"), piece(), front]))
        left = times(alone, left)
        if random.random() < 0.2:
            # x cancels, so every x is a solution that is allowed.
            left = times(alone, fraction(variable("x"), variable("x")))
            right = alone
    return with_right(left, right)


def equation(kind):
    """An equation as (LaTeX, a function for left minus right)."""
    if kind == "squares":
        return squares()
    if kind == "products":
        return products()
    if kind == "letters" and random.random() < 0.15:
        # Dividing by a letter alone, in two ways.
        inside = fraction(factor(kind), factor(kind))
        if random.random() < 0.5:
            return with_right(fraction(inside, small(kind)), constant("0", 0))
        alone = fraction(small(kind), variable(random.choice("ab")))
        return with_right(add(alone, inside), alone)
    shape = random.choice(["product", "product", "product", "sum", "nested", "matrix"])
    if shape == "matrix":
        entries = [linear(kind), small(kind), small(kind), linear(kind)]
        left = inverse_determinant(entries, constant(str(random.choice([0, 1])), 0))
        if left[0].endswith(r"\begin{pmatrix}1&0\\0&0\end{pmatrix})"):
            left = inverse_determinant(entries, constant("1", 1))
        return with_right(left, small(kind))
    if shape == "sum":
        return with_right(add(fraction(small(kind), linear(kind)), fraction(small(kind), factor(kind))), small(kind))
    if shape == "nested":
        inside = add(fraction(small(kind), power(linear(kind), random.choice([1, 2]))), small(kind))
        return with_right(fraction(factor(kind), inside), constant("0", 0))
    # Factors on the top come back on the bottom, and with other powers.
    shared = factor(kind)
    top = factor(kind)
    bottom = power(factor(kind), random.choice([1, 2, 3]))
    if random.random() < 0.6:
        top = times(power(shared, random.choice([1, 2, 3])), top)
        bottom = power(shared, random.choice([1, 2]))
        if random.random() < 0.4:
            bottom = times(bottom, factor(kind))
    if random.random() < 0.2:
        top = times(small(kind), top)
    return with_right(fraction(top, bottom), constant("0", 0))


def with_right(left, right):
    return f"{left[0]}={right[0]}", lambda at, divided: left[1](at, divided) - right[1](at, divided)


# ---- Checking ----


def real_solutions(work, kind, a, b):
    """The real solutions as decimals, or None if every allowed x is one."""
    made, x = PLAIN
    if kind == "roots" or not (a.is_rational and b.is_rational):
        made, x = WITH_ROOT
    at = {"field": made, "x": x, "a": made.from_expr(a), "b": made.from_expr(b)}
    divided = []
    try:
        value = work(at, divided)
    except Undefined:
        return []
    if value == 0:
        return None
    top = value.numer
    for divisor in divided:
        shared = top.gcd(divisor.numer)
        while shared.degree() > 0:
            top = top.exquo(shared)
            shared = top.gcd(divisor.numer)
    if top.degree() < 1:
        return []
    once = top.exquo(top.gcd(top.diff(top.ring.gens[0])))
    solutions = []
    for root in sp.Poly(once.as_expr(), X).nroots(n=40, maxsteps=500):
        if abs(sp.im(root)) < sp.Float("1e-25"):
            solutions.append(sp.re(root))
    return sorted(solutions)


def put_in(expression, a, b):
    """The value as a real decimal, or None if it has none."""
    try:
        value = sp.N(sp.real_root(sp.sympify(expression).subs({A: a, B: b})), 50)
    except ZeroDivisionError:
        return None
    if not value.is_number or not value.is_finite or abs(sp.im(value)) > sp.Float("1e-30"):
        return None
    return sp.re(value)


def read_reply(reply):
    answers = []
    for part in (reply["latex"] or "").split(r"\lor "):
        if part.startswith("x="):
            answers.append((read_answer(part[2:]), False))
        elif part:
            size = re.sub(r"\\cdot10\^\{(-?\d+)\}", r"e\1", part.removeprefix(r"x\approx"))
            answers.append((sp.Rational(size), True))
    conditions = []
    for condition in reply["assuming"]:
        latex, sign, _ = re.split(r"(\\ne|\\ge|\\le)", condition)
        conditions.append((read_answer(latex), sign))
    return answers, conditions


def is_right(answers, a, b, wanted):
    """Whether the answers, with these numbers in them, are exactly the wanted solutions."""
    if wanted is None:
        return False
    found = []
    for answer, is_rounded in answers:
        value = put_in(answer, a, b)
        if value is None:
            return False
        near = []
        for solution in wanted:
            allowed = sp.Float("1e-20")
            if is_rounded:
                allowed = abs(solution) * sp.Float("5.0001e-10")
            if abs(solution - value) <= allowed:
                near.append(solution)
        if not near:
            return False
        found.extend(near)
    return set(found) == set(wanted)


def holds(condition, a, b):
    expression, sign = condition
    value = put_in(expression, a, b)
    if value is None:
        return False
    if sign == r"\ge":
        return value >= 0
    if sign == r"\le":
        return value <= 0
    return abs(value) > sp.Float("1e-30")


def where_zero(expression, values):
    """Numbers for a and b that make a condition's expression 0, with one of them from `values`."""
    found = []
    if X in expression.free_symbols:
        return found
    for letter, other in ((A, B), (B, A)):
        for value in values:
            left = sp.expand(expression.subs(other, value))
            if left.free_symbols != {letter}:
                continue
            polynomial = sp.Poly(left, letter)
            if polynomial.domain.is_ZZ or polynomial.domain.is_QQ:
                roots = sp.roots(polynomial, filter="Q")
            elif polynomial.degree() == 1:
                # Next to sqrt(2), the number can have sqrt(2) in it too.
                roots = [sp.radsimp(-polynomial.coeff_monomial(1) / polynomial.LC())]
            else:
                continue
            for root in roots:
                if not root.atoms(sp.Pow) <= {sp.sqrt(2)}:
                    continue
                place = (root, value)
                if letter == B:
                    place = (value, root)
                found.append(place)
    return found


def places(conditions):
    """Numbers for a and b: a few at random, and some where a condition doesn't hold."""
    chosen = random.sample(list(product(VALUES, VALUES)), 8)
    for expression, _ in conditions:
        chosen.extend(where_zero(expression, [sp.Integer(0), *random.sample(VALUES, 3)]))
    return chosen


def factors_of(conditions):
    """Every factor of the conditions that something isn't 0, leaving out those about x."""
    factors = set()
    for expression, sign in conditions:
        if sign == r"\ne" and X not in expression.free_symbols:
            numbers = {}
            if expression.has(sp.sqrt(2)):
                numbers["extension"] = sp.sqrt(2)
            for piece, _ in sp.factor_list(expression, A, B, **numbers)[1]:
                # 3a+sqrt(2) and 3sqrt(2)a+2 are the same factor.
                factors.add(sp.Poly(piece, A, B, **numbers).monic().as_expr())
    return sorted(factors, key=str)


def needless(conditions, is_right_at, counts):
    """A factor that isn't needed by itself, or None.

    It tries places where the factor is 0 and everything else that Nibla asks still holds. Odd
    numbers go in too, so that nothing else is special about them. At one of them the answer has
    to be wrong.
    """
    factors = factors_of(conditions)
    others = [condition for condition in conditions if condition[1] != r"\ne"]
    for factor in factors:
        places = where_zero(factor, [sp.Rational(11, 13), sp.Rational(-17, 19), *VALUES])
        if not places:
            counts["factors without a place to try"] = counts.get("factors without a place to try", 0) + 1
            continue
        counts["factors tried"] = counts.get("factors tried", 0) + 1
        rest = [(other, r"\ne") for other in factors if other != factor] + others
        is_wrong = False
        is_tried = False
        for a, b in places:
            if all(holds(condition, a, b) for condition in rest):
                is_tried = True
                if not is_right_at(a, b):
                    is_wrong = True
                    break
        if not is_wrong and not is_tried and has_other_zeros(factor):
            counts["factors without a place to try"] = counts.get("factors without a place to try", 0) + 1
        elif not is_wrong:
            return factor
    return None


def has_other_zeros(factor):
    """Whether the factor is also 0 at ordinary numbers that aren't fractions, as in 3a^4-b^2."""
    for letter, other in ((A, B), (B, A)):
        left = sp.expand(factor.subs(other, sp.Rational(11, 13)))
        if left.free_symbols == {letter} and not left.has(sp.sqrt(2)) and sp.Poly(left, letter).count_roots() > 0:
            return True
    return False


def check(work, kind, reply, counts):
    if "problem" in reply:
        # Other problems would be mistakes. A 0 on the bottom can really be there, as in 1/(x-x).
        if reply["problem"] in ("unsupported", "too-big", "not-linear", "depends", "undefined", "no-inverse", "nothing-to-solve", "not-real"):
            return f"refused as {reply['problem']}"
        return "unexpected problem"
    answers, conditions = read_reply(reply)
    chosen = [(sp.Integer(0), sp.Integer(0))]
    if kind != "numbers":
        chosen = places(conditions)
    def is_right_at(a, b):
        wanted = real_solutions(work, kind, a, b)
        if reply["outcome"] == "infinite":
            return wanted is None
        return is_right(answers, a, b, wanted)

    # When every x is a solution, the conditions with x in them only say which x aren't allowed.
    about_letters = [condition for condition in conditions if X not in condition[0].free_symbols]
    for a, b in chosen:
        counts["comparisons"] = counts.get("comparisons", 0) + 1
        if all(holds(condition, a, b) for condition in about_letters) and not is_right_at(a, b):
            if reply["outcome"] == "infinite" and real_solutions(work, kind, a, b) == []:
                # Something with x in it can be 0 for every x here, and then a condition with x says so.
                with_x = [condition[0] for condition in conditions if X in condition[0].free_symbols]
                if any(sp.expand(one.subs({A: a, B: b})) == 0 for one in with_x):
                    continue
            return f"WRONG with a={a} and b={b}: {real_solutions(work, kind, a, b)}"
    if kind != "numbers":
        factor = needless(conditions, is_right_at, counts)
        if factor is not None:
            return f"ASKS TOO MUCH: {factor}"
    return "ok"


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    random.seed(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    problems = []
    for i in range(count):
        kind = ["numbers", "letters", "squares", "roots", "products"][i % 5]
        problems.append((kind, *equation(kind)))
    sent = "\n".join(json.dumps({"asked": "solve", "lines": [latex], "variable": "x"}) for _, latex, _ in problems)
    script = Path(__file__).with_name("answer-lines.mjs")
    replies = subprocess.run(["node", script], input=sent, capture_output=True, text=True, check=True).stdout.splitlines()
    assert len(replies) == len(problems)

    counts = {}
    bad = 0
    for (kind, latex, work), line in zip(problems, replies):
        reply = json.loads(line)
        verdict = check(work, kind, reply, counts)
        if verdict != "ok" and not verdict.startswith("refused"):
            bad += 1
            print(f"{verdict}: {latex}\n    Nibla: {reply}")
            verdict = "bad"
        counts[f"{kind}: {verdict}"] = counts.get(f"{kind}: {verdict}", 0) + 1
    for name in sorted(counts):
        print(f"{name}: {counts[name]}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
