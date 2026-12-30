"""Makes random problems, and checks that Nibla and SymPy give the same exact answers.

One problem in eight is a quadratic, one a cubic, and one an equation of a higher power that splits
into smaller ones, so 4000 problems give 500 of each.

Each problem is built twice, as LaTeX for Nibla and as a SymPy expression, so
neither engine has to trust how the other one reads LaTeX.

    python compare_with_sympy.py [how many] [seed]
"""
import json
import random
import re
import subprocess
import sys
from pathlib import Path

import sympy as sp

LETTERS = sp.symbols("a b k x y z")
ANSWER_NAMES = {str(s): s for s in (*LETTERS, sp.Symbol("w"))}


def read_answer(text):
    """Reads the small set of LaTeX that Nibla writes in answers."""
    parts = re.findall(r"\\[a-zA-Z]+|\d+|\S", text)

    def total():
        value = 0
        while parts and parts[0] not in ("}", "]", ")"):
            sign = 1
            if parts[0] in "+-":
                sign = -1 if parts.pop(0) == "-" else 1
            product = sp.Integer(sign)
            while parts and parts[0] not in ("}", "]", ")", "+", "-"):
                product *= factor()
            value += product
        return value

    def braces():
        assert parts.pop(0) == "{"
        value = total()
        assert parts.pop(0) == "}"
        return value

    def factor():
        part = parts.pop(0)
        if part == r"\frac":
            top = braces()
            value = top / braces()
        elif part == r"\sqrt":
            index = 2
            if parts[0] == "[":
                parts.pop(0)
                index = int(parts.pop(0))
                assert parts.pop(0) == "]"
            value = sp.root(braces(), index)
        elif part == r"\pi":
            value = sp.pi
        elif part == "(":
            value = total()
            assert parts.pop(0) == ")"
        else:
            value = sp.Integer(part) if part.isdigit() else ANSWER_NAMES[part]
        if parts and parts[0] == "^":
            parts.pop(0)
            value **= braces()
        return value

    return total()


def is_zero(expression):
    if expression == 0:
        return True
    expression = sp.expand(expression)
    if expression.free_symbols:
        expression = sp.cancel(sp.together(expression))
        return expression == 0 or sp.radsimp(sp.simplify(expression)) == 0
    # Exact comparison of roots is slow in SymPy, so compare 60 digits instead.
    return abs(sp.N(expression, 80, maxn=2000)) < sp.Float("1e-60")


def expression(depth, letters, roots):
    """A random expression as (LaTeX, SymPy, whether it is a sum)."""
    if depth == 0:
        kind = random.random()
        if letters and kind < 0.45:
            letter = random.choice(letters)
            return str(letter), letter, False
        if roots and kind < 0.75:
            if random.random() < 0.15:
                return r"\pi", sp.pi, False
            inside = random.randint(2, 50)
            if random.random() < 0.3:
                return rf"\sqrt[3]{{{inside}}}", sp.cbrt(inside), False
            return rf"\sqrt{{{inside}}}", sp.sqrt(inside), False
        if kind < 0.85:
            number = random.randint(0, 12)
            return str(number), sp.Integer(number), False
        hundredths = random.randint(1, 999)
        return f"{hundredths // 100}.{hundredths % 100:02d}", sp.Rational(hundredths, 100), False
    left, a, left_sum = expression(depth - 1, letters, roots)
    kind = random.choice(["+", "-", "*", "frac", "negate", "power"])
    if kind == "power":
        n = random.choice([-2, -1, 0, 2, 3]) if depth < 3 else 2
        undefined = a is sp.nan or (n <= 0 and is_zero(a))
        return rf"\left({left}\right)^{{{n}}}", sp.nan if undefined else a**n, False
    if kind == "negate":
        return rf"-\left({left}\right)", -a, True
    right, b, right_sum = expression(random.randint(0, depth - 1), letters, roots)
    if kind == "frac":
        return rf"\frac{{{left}}}{{{right}}}", sp.nan if b is sp.nan or is_zero(b) else a / b, False
    if kind == "*":
        wrap = lambda latex, is_sum: f"({latex})" if is_sum else latex
        return rf"{wrap(left, left_sum)}\cdot {wrap(right, right_sum)}", a * b, False
    right = f"({right})" if right_sum else right
    return f"{left}{kind}{right}", a + b if kind == "+" else a - b, True


def check_expression(problem, reply):
    latex, value = problem
    if value is sp.nan:
        return "ok" if reply.get("problem") == "undefined" else "answered something undefined"
    if "problem" in reply:
        # The engine may give up on something huge.
        return "gave up" if reply["problem"] == "too-big" else f"refused as {reply['problem']}"
    return "ok" if is_zero(read_answer(reply["latex"][1:]) - value) else "wrong"


def number(simple):
    top = random.randint(-9, 9)
    return sp.Rational(top, 1 if simple or random.random() < 0.7 else random.randint(2, 9))


def linear_system():
    """Equations as LaTeX and SymPy. About a third have no solution or endless ones."""
    size = random.choice([2, 2, 3, 3, 4])
    unknowns = list(sp.symbols("x y z w")[:size])
    count = size + random.choice([0, 0, 0, -1, 1])
    parameter = random.random() < 0.2 and size == 2
    rows = [[number(False) for _ in range(size + 1)] for _ in range(max(count, 1))]
    if parameter:
        for _ in range(random.randint(1, 3)):
            random.choice(rows)[random.randint(0, size)] = sp.Symbol(random.choice("ak"))
    if len(rows) > 1 and random.random() < 0.35:
        times = random.randint(-3, 3)
        rows[-1] = [rows[0][i] * times + (rows[1][i] if len(rows) > 2 else 0) for i in range(size + 1)]
        if random.random() < 0.5:
            rows[-1][-1] += random.randint(1, 5)
    lines = []
    for row in rows:
        left = "+".join(f"({sp.latex(c)}){u}" for c, u in zip(row, unknowns))
        lines.append(f"{left}={sp.latex(row[-1])}")
    return lines, rows, unknowns


def check_system(problem, reply):
    lines, rows, unknowns = problem
    if reply.get("problem") == "depends":
        return "ok" if any(sp.sympify(x).free_symbols for row in rows for x in row) else "wrongly said it depends"
    if "problem" in reply:
        return f"refused as {reply['problem']}"
    a, b = sp.Matrix([r[:-1] for r in rows]), sp.Matrix([r[-1] for r in rows])
    rank = a.rank(simplify=True)
    if a.row_join(b).rank(simplify=True) > rank:
        return "ok" if reply["outcome"] == "none" else "missed that nothing solves it"
    expected = "one" if rank == len(unknowns) else "infinite"
    if reply["outcome"] != expected or len(reply["free"]) != len(unknowns) - rank:
        return f"said {reply['outcome']}, not {expected}"
    text = re.sub(r"\\(begin|end)\{cases\}", "", reply["latex"] or "")
    found = dict(line.split("=") for line in text.split("\\\\") if line)
    values = [read_answer(found[str(u)]) if str(u) in found else u for u in unknowns]
    if {str(u) for u in unknowns} - set(found) != set(reply["free"]):
        return "free letters don't match"
    for part in a * sp.Matrix(values) - b:
        if not is_zero(part):
            return "wrong"
    return "ok"


def entry(kind):
    if kind == "letters" and random.random() < 0.4:
        letter = random.choice(LETTERS)
        return letter + random.randint(-2, 2) if random.random() < 0.4 else letter
    if kind == "roots" and random.random() < 0.4:
        return random.randint(-3, 3) * sp.sqrt(random.choice([2, 3, 6, 8]))
    return number(kind != "fractions")


def matrix(rows, columns, kind):
    made = sp.Matrix(rows, columns, lambda i, j: entry(kind))
    # Make one row depend on another now and then, so that some have no inverse.
    if rows > 1 and random.random() < 0.3:
        made[rows - 1, :] = made[0, :] * random.randint(-2, 2)
    return made


def matrix_latex(m):
    rows = ["&".join(sp.latex(x) for x in m.row(i)) for i in range(m.rows)]
    return r"\begin{pmatrix}" + r"\\".join(rows) + r"\end{pmatrix}"


def matrix_problem():
    """(what to ask, the LaTeX, the matrices in it)"""
    ask = random.choice(["determinant", "inverse", "row-reduce", "simplify"])
    kind = random.choice(["whole", "fractions", "roots", "letters"])
    n = random.randint(1, 3 if kind in ("letters", "roots") else 5)
    if ask == "simplify":
        shared = random.randint(1, 4)
        a, b = matrix(n, shared, kind), matrix(shared, random.randint(1, 4), kind)
        return ask, matrix_latex(a) + matrix_latex(b), (a, b)
    a = matrix(n, random.randint(1, 5) if ask == "row-reduce" else n, kind)
    return ask, matrix_latex(a), (a,)


def check_matrix(problem, reply):
    ask, _, matrices = problem
    a = matrices[0]
    if reply.get("problem") == "no-inverse":
        return "ok" if ask == "inverse" and is_zero(a.det(method="berkowitz")) else "wrongly said no inverse"
    if "problem" in reply:
        return "gave up" if reply["problem"] == "too-big" else f"refused as {reply['problem']}"
    if ask == "determinant":
        return "ok" if is_zero(read_answer(reply["latex"]) - a.det(method="berkowitz")) else "wrong"
    body = re.fullmatch(r"=?\\begin\{pmatrix\}(.*)\\end\{pmatrix\}", reply["latex"])[1]
    found = sp.Matrix([[read_answer(x) for x in row.split("&")] for row in body.split("\\\\")])
    if ask == "inverse":
        difference = a * found - sp.eye(a.rows)
    elif ask == "simplify":
        difference = a * matrices[1] - found
    else:
        difference = a.rref(iszerofunc=is_zero, simplify=sp.cancel)[0] - found
    return "ok" if all(is_zero(x) for x in difference) else "wrong"


def polynomial_side(coefficients):
    """The sum of the coefficients times powers of x, as LaTeX. The lowest power comes first."""
    pieces = []
    for power, c in enumerate(coefficients):
        if power == 0:
            pieces.append(sp.latex(c))
        elif c != 0:
            pieces.append(f"({sp.latex(c)})x^{{{power}}}")
    return "+".join(reversed(pieces))


def polynomial_equation(degrees):
    """An equation in x as (LaTeX, what must be 0). It is a product of polynomials with these degrees."""
    x = sp.Symbol("x")
    kind = random.random()
    factors = []
    for degree in degrees:
        coefficients = []
        for _ in range(degree + 1):
            coefficients.append(number(random.random() < 0.7))
        if coefficients[-1] == 0:
            coefficients[-1] = sp.Integer(1)
        # The formula for quadratics also takes letters and roots.
        if degrees == [2] and kind < 0.15:
            coefficients[random.randint(0, 2)] = random.choice(sp.symbols("a b k")) * random.choice([-2, 1, 3])
        elif degrees == [2] and kind < 0.3:
            coefficients[random.randint(0, 2)] = random.choice([sp.sqrt(2), 1 + sp.sqrt(3), 2 * sp.pi])
        factors.append(coefficients)
    value = sp.Integer(1)
    for coefficients in factors:
        polynomial = sp.Integer(0)
        for power, c in enumerate(coefficients):
            polynomial += c * x**power
        value *= polynomial
    if len(factors) > 1:
        latex = ""
        for coefficients in factors:
            latex += rf"\left({polynomial_side(coefficients)}\right)"
        return f"{latex}=0", sp.expand(value)
    # Move part of it to the other side, so that x is on both sides.
    left = []
    moved = []
    for c in factors[0]:
        part = sp.Integer(0)
        if random.random() < 0.5:
            part = number(True)
        moved.append(part)
        left.append(c + part)
    return f"{polynomial_side(left)}={polynomial_side(moved)}", sp.expand(value)


def quadratic_equation():
    return polynomial_equation(random.choice([[2], [2], [2], [1, 1]]))


def cubic_equation():
    return polynomial_equation(random.choice([[3], [3], [1, 2], [1, 1, 1]]))


def higher_equation():
    return polynomial_equation(random.choice([[2, 2], [1, 3], [2, 3], [1, 2, 2], [3, 3]]))


def expected_solutions(value, x):
    """The real solutions as decimals. With letters or roots in it, only how many there are."""
    polynomial = sp.Poly(value, x)
    for c in polynomial.all_coeffs():
        if not c.is_rational:
            discriminant = sp.discriminant(value, x)
            if is_zero(discriminant):
                return 1, None
            if not discriminant.free_symbols and sp.N(discriminant, 50) < 0:
                return 0, None
            return 2, None
    solutions = []
    for solution, _ in polynomial.real_roots(multiple=False):
        solutions.append(sp.N(solution, 40))
    return len(solutions), sorted(solutions)


def most_rounded(value, x):
    """How many solutions may be rounded: only those of cubics that don't split into smaller pieces."""
    most = 0
    for piece, _ in sp.Poly(value, x).factor_list()[1]:
        if piece.degree() == 3:
            most += piece.count_roots()
    return most


def check_polynomial(problem, reply):
    """Puts every solution back into the equation, and compares how many there are."""
    _, value = problem
    x = sp.Symbol("x")
    if reply.get("problem") == "too-big":
        return "gave up"
    if "problem" in reply:
        return f"refused as {reply['problem']}"
    found = []
    for part in (reply["latex"] or "").split(r"\lor "):
        if part.startswith("x="):
            solution = read_answer(part[2:])
            if not is_zero(value.subs(x, solution)):
                return "wrong"
            found.append((solution, False))
        elif part:
            size = re.sub(r"\\cdot10\^\{(-?\d+)\}", r"e\1", part.removeprefix(r"x\approx"))
            found.append((sp.Rational(size), True))
    count, expected = expected_solutions(value, x)
    if len(found) != count:
        return "wrong number of solutions"
    if reply["outcome"] != {0: "none", 1: "one"}.get(count, "several"):
        return "wrong outcome"
    if expected is None:
        return "ok"
    rounded = 0
    for (solution, is_rounded), wanted in zip(found, expected):
        allowed = sp.Float("1e-35", 40)
        if is_rounded:
            rounded += 1
            # Rounding to ten digits is off by at most five in the eleventh.
            allowed = abs(wanted) * sp.Float("5.0001e-10", 40)
        if abs(sp.N(solution, 50) - wanted) > allowed:
            return "wrong, or in the wrong order"
    if rounded > 0 and rounded > most_rounded(value, x):
        return "rounded something that has an exact form"
    return "ok"


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 1500
    random.seed(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    problems = []
    for i in range(count):
        kind = i % 8
        if kind >= 5:
            equation = [quadratic_equation, cubic_equation, higher_equation][kind - 5]()
            problems.append(({"asked": "solve", "lines": [equation[0]], "variable": "x"}, check_polynomial, equation))
            continue
        if kind == 4:
            asked = matrix_problem()
            problems.append(({"asked": asked[0], "lines": [asked[1]]}, check_matrix, asked))
            continue
        if kind == 3:
            system = linear_system()
            request = {"asked": "solve", "lines": system[0]}
            problems.append((request, check_system, system))
            continue
        latex, value, _ = expression(random.randint(1, 4 if kind == 0 else 3), LETTERS if kind == 2 else (), kind == 1 or (kind == 2 and i % 3 == 0))
        problems.append(({"asked": "simplify", "lines": [latex]}, check_expression, (latex, value)))
    sent = "\n".join(json.dumps(request) for request, _, _ in problems)
    script = Path(__file__).with_name("answer-lines.mjs")
    replies = subprocess.run(["node", script], input=sent, capture_output=True, text=True, check=True).stdout.splitlines()
    assert len(replies) == len(problems)

    counts = {}
    for (request, check, problem), line in zip(problems, replies):
        reply = json.loads(line)
        verdict = check(problem, reply)
        if verdict == "ok" and reply.get("again", True) is not True:
            verdict = "can't read its own answer"
        counts[verdict] = counts.get(verdict, 0) + 1
        if verdict not in ("ok", "gave up"):
            print(f"{verdict}: {request['lines']}\n    Nibla: {reply}\n    SymPy: {problem[-1]}")
    print(counts)
    bad = sum(n for verdict, n in counts.items() if verdict not in ("ok", "gave up"))
    # Giving up is allowed, but only rarely.
    sys.exit(1 if bad or counts.get("gave up", 0) > count / 100 else 0)


if __name__ == "__main__":
    main()
