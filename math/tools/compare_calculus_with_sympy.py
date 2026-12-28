"""Makes random derivatives and integrals, and checks Nibla's answers with SymPy.

Every problem is built twice, as LaTeX for Nibla and as a SymPy expression. SymPy
only differentiates and puts numbers in, at 30 digits, which it does reliably. It
never has to find an integral itself.

    python compare_calculus_with_sympy.py [how many] [seed]
"""
import json
import random
import re
import subprocess
import sys
from pathlib import Path

import mpmath
import sympy as sp

x, a, k = sp.symbols("x a k", real=True)
NAMES = {"x": x, "a": a, "k": k, "e": sp.E, r"\pi": sp.pi}
CALLS = {
    "sin": sp.sin, "cos": sp.cos, "tan": sp.tan, "sec": sp.sec, "csc": sp.csc, "cot": sp.cot,
    "arcsin": sp.asin, "arccos": sp.acos, "arctan": sp.atan, "sinh": sp.sinh, "cosh": sp.cosh, "tanh": sp.tanh, "ln": sp.log,
}  # fmt: skip
PLACES = [sp.Rational(n, 97) for n in (-803, -411, -152, -71, -33, 19, 44, 83, 131, 208, 377, 905)]
OTHERS = [{a: sp.Rational(13, 9), k: sp.Rational(17, 7)}, {a: -sp.Rational(5, 7), k: -sp.Rational(8, 5)}]


def read_answer(text):
    """Reads the LaTeX that Nibla writes in answers, with its own small reader."""
    parts = re.findall(r"\\[a-zA-Z]+|\d+|\S", text.replace(r"\left", "").replace(r"\right", "").replace(r"\cdot", ""))
    ends = ("}", "]", ")", None)

    def total(closing_bar=False):
        value = 0
        while (parts[0] if parts else None) not in ends and not (closing_bar and parts[0] == "|"):
            sign = 1
            if parts[0] in "+-":
                sign = -1 if parts.pop(0) == "-" else 1
            product = sp.Integer(sign)
            while (parts[0] if parts else None) not in (*ends, "+", "-") and not (closing_bar and parts[0] == "|"):
                product *= factor()
            value += product
        return value

    def between(opening, closing):
        assert parts.pop(0) == opening, text
        value = total(closing == "|")
        assert parts.pop(0) == closing, text
        return value

    def factor():
        part = parts.pop(0)
        if part[1:] in CALLS:
            power = 1
            if parts[0] == "^":
                parts.pop(0)
                power = between("{", "}")
            inside = sp.Abs(between("|", "|")) if parts[0] == "|" else between("(", ")")
            return CALLS[part[1:]](inside) ** power
        if part == r"\frac":
            top = between("{", "}")
            value = top / between("{", "}")
        elif part == r"\sqrt":
            index = int(between("[", "]")) if parts[0] == "[" else 2
            value = real_power(between("{", "}"), sp.Rational(1, index))
        elif part == "(":
            parts.insert(0, "(")
            value = between("(", ")")
        elif part == "|":
            parts.insert(0, "|")
            value = sp.Abs(between("|", "|"))
        else:
            value = sp.Integer(part) if part.isdigit() else NAMES[part]
        if parts and parts[0] == "^":
            parts.pop(0)
            value = real_power(value, between("{", "}"))
        return value

    value = total()
    assert not parts, text
    return value


def real_power(base, exponent):
    """Nibla's cube root of -8 is -2, but SymPy's isn't real."""
    if exponent.is_Rational and exponent.q % 2 and exponent.q > 1:
        whole = sp.Abs(base) ** exponent
        return whole * sp.sign(base) if exponent.p % 2 else whole
    return base**exponent


def small():
    return random.choice([1, 1, 2, 3, 4, 5])


def linear():
    """Something like 3x or 2x+1, as LaTeX and SymPy."""
    if random.random() < 0.12:
        letter = random.choice([a, k])
        return f"{letter}x", letter * x
    m, c = small(), random.choice([0, 0, 0, 1, 2, -3])
    return (f"{m if m > 1 else ''}x{f'{c:+d}' if c else ''}", m * x + c)


def inner():
    kind = random.random()
    if kind < 0.7:
        return linear()
    if kind < 0.9:
        c = random.randint(1, 6)
        return f"x^{{2}}+{c}", x**2 + c
    return r"\sqrt{x}", sp.sqrt(x)


def piece(easy):
    """One factor that needs no brackets around it."""
    kind = random.random()
    if kind < 0.35:
        n = random.randint(1, 4)
        return (f"x^{{{n}}}" if n > 1 else "x"), x**n
    latex, value = linear() if easy else inner()
    if kind < 0.55:
        return f"e^{{{latex}}}", sp.exp(value)
    if kind < 0.62:
        return rf"\ln({latex})", sp.log(value)
    if kind < 0.68:
        return rf"\sqrt{{{latex}}}", sp.sqrt(value)
    if kind < 0.74:
        n = random.randint(2, 3)
        return f"({latex})^{{{n}}}", value**n
    if kind < 0.78 and not easy:
        return rf"\sqrt[3]{{{latex}}}", real_power(value, sp.Rational(1, 3))
    name = random.choice(["sin", "cos"] if easy else list(CALLS))
    n = random.choice([1, 1, 1, 2, 3])
    return rf"\{name}{f'^{{{n}}}' if n > 1 else ''}({latex})", CALLS[name](value) ** n


def term(easy):
    latex, value = piece(easy)
    kind = random.random()
    if kind < 0.35:
        more, other = piece(easy)
        latex, value = rf"{latex}\cdot {more}", value * other
    elif kind < 0.6:
        below, other = random.choice([linear, inner])() if easy else piece(easy)
        latex, value = rf"\frac{{{latex}}}{{{below}}}", value / other
    n = random.choice([1, 1, 2, 3, 7])
    return (rf"{n}\cdot {latex}" if n > 1 else latex), n * value


def function(easy):
    latex, value = term(easy)
    while random.random() < 0.3:
        more, other = term(easy)
        minus = random.random() < 0.5
        latex, value = f"{latex}{'-' if minus else '+'}{more}", value - other if minus else value + other
    return latex, value


def number(value, at):
    """The value at some numbers, or None if it isn't real."""
    try:
        found = sp.N(value.subs(at), 30)
        if not found.is_number or found.has(sp.zoo, sp.nan, sp.oo) or abs(sp.im(found)) > 1e-15:
            return None
        return mpmath.mpf(sp.re(found))
    except (TypeError, ValueError, ZeroDivisionError):
        return None


def close(one, other):
    return abs(one - other) <= mpmath.mpf("1e-15") * max(1, abs(one), abs(other))


def same(expected, found, conditions):
    """Compares two expressions wherever the first has a value and the conditions hold."""
    tried = 0
    for others in OTHERS:
        if any(f"{letter}>0" in conditions and value < 0 for letter, value in others.items()):
            continue
        for place in PLACES:
            at = {x: place, **others}
            one, other = number(expected, at), number(found, at)
            if one is None:
                continue
            if other is None or not close(one, other):
                return "wrong"
            tried += 1
    return "ok" if tried else "couldn't compare"


def check(kind, value, limits, reply):
    if "problem" in reply:
        return f"refused ({kind}, {reply['problem']})"
    latex = reply["latex"].removeprefix("=")
    if kind == "derivative":
        return same(sp.diff(value, x), read_answer(latex), reply["assuming"])
    if kind == "integral":
        if not latex.endswith("C"):
            return "forgot the + C"
        return same(value, sp.diff(read_answer(latex.removesuffix("C").removesuffix("+")), x), reply["assuming"])
    others = {letter: number for letter, number in OTHERS[0].items()}
    height = sp.lambdify(x, value.subs(others), "mpmath")
    with mpmath.workdps(20):
        cuts = mpmath.linspace(*[mpmath.mpf(limit) for limit in limits], 9)
        area = mpmath.quad(height, cuts)
        approximate = latex.startswith(r"\approx")
        found = mpmath.mpf(latex.removeprefix(r"\approx")) if approximate else number(read_answer(latex), others)
        slack = mpmath.mpf("1e-7" if approximate else "1e-8") * max(abs(area), 1)
        return "ok" if found is not None and abs(area - found) <= slack else f"wrong, should be {area}"


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 600
    random.seed(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    problems = []
    for i in range(count):
        kind = ("derivative", "integral", "area")[i % 3]
        latex, value = function(kind != "derivative")
        limits = sorted(random.sample(range(0, 5), 2))
        line = {
            "derivative": rf"\frac{{d}}{{dx}}\left[{latex}\right]",
            "integral": rf"\int ({latex})\,dx",
            "area": rf"\int_{{{limits[0]}}}^{{{limits[1]}}} ({latex})\,dx",
        }[kind]
        problems.append((line, kind, value, limits))
    sent = "\n".join(json.dumps({"asked": "simplify", "lines": [line]}) for line, *_ in problems)
    script = Path(__file__).with_name("answer-lines.mjs")
    replies = subprocess.run(["node", script, "--once"], input=sent, capture_output=True, text=True, check=True).stdout.splitlines()
    assert len(replies) == len(problems)

    counts = {}
    for (line, kind, value, limits), text in zip(problems, replies):
        reply = json.loads(text)
        verdict = check(kind, value, limits, reply)
        name = verdict.split(",")[0] if verdict.startswith("wrong") else verdict
        counts[name] = counts.get(name, 0) + 1
        if not verdict.startswith(("ok", "refused")) or "--refused" in sys.argv and verdict.startswith("refused"):
            print(f"{verdict}: {line}\n    Nibla: {reply}")
    print(counts)
    sys.exit(1 if any(not name.startswith(("ok", "refused", "couldn't")) for name in counts) else 0)


if __name__ == "__main__":
    main()
