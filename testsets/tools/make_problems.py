"""Makes the problem banks in problems/. Usage: python tools/make_problems.py [BANK ...] [--seed N] [--out DIR]

SymPy works out each answer here. check.py then tests the saved answers another way,
for example by putting a solution back into its equations.
"""
import argparse
import pathlib
import random
import re
from fractions import Fraction as F

import sympy as sp

from make_steps import ROOT, write
from physics import PHYSICS
from reader import read, read_line, symbol
from steps_algebra import nz
from writing import matrix, num, over, poly, power, terms, tidy, times

x, y, z, C = (symbol(s) for s in "xyzC")


def exact(value):
    """An answer as LaTeX our own reader can read back."""
    text = sp.latex(sp.sympify(value), ln_notation=True, inv_trig_style="full")
    text = text.replace(r"\left|{", "|").replace(r"}\right|", "|").replace(r"\left", "").replace(r"\right", "")
    # SymPy writes \sin{(x )}. Drop the extra braces.
    while (end := text.find(" )}")) >= 0:
        depth, start = 1, end + 2
        while depth:
            start -= 1
            depth += {"}": 1, "{": -1}.get(text[start], 0)
        text = text[:start] + text[start + 1:end] + ")" + text[end + 3:]
    return re.sub(r"(^|[(\[{])- ", r"\1-", text)


def decimal(value):
    """15 digits, for engines that answer in decimals."""
    value = sp.sympify(value)
    if value.is_infinite:
        return "infinity" if value > 0 else "-infinity"
    return str(sp.N(value, 15))


def samples(value, spots):
    """The answer's value at a few points, so any correct form of it can be recognised."""
    value = sp.sympify(value)
    letters = sorted(value.free_symbols - {C}, key=str) or [x]
    out = []
    for k, s in enumerate(spots):
        at = {l: s + sp.Rational(k + 1, 3) * j for j, l in enumerate(letters)}
        v = sp.N(value.subs(at), 15)
        if v.is_real and v.is_finite:
            out.append({"at": {str(a): str(b) for a, b in at.items()}, "value": str(v)})
    return out


SPOTS = [sp.Rational(n, 10) for n in (3, 7, 11, 16, 23)]


def value_problem(topic, latex, answer=None):
    answer = read(latex).doit() if answer is None else answer
    return {"topic": topic, "ask": "evaluate", "latex": latex, "answer": exact(answer), "decimal": decimal(answer)}


# Version 6

def arithmetic(r):
    a, b, c, d, e = (nz(r, 1, 12) for _ in range(5))
    return value_problem("arithmetic", r.choice([
        rf"{over(a, b)}+{over(c, d)}\cdot {e}", rf"({a}-{b})^2-{c}\cdot {d}", rf"{over(a, b)}\div {over(c, d)}",
        rf"-{a}^2+{b}({c}-{d})", rf"2^{{-{min(a, 6)}}}+{over(b, c)}", rf"\sqrt{{{a * a * b}}}",
        rf"{over(f'{a}+{b}', f'{c}+{d}')}-{e}", rf"{a}-({b}-({c}-{d}))", rf"|{a}-{b}{c}|\cdot {d}",
        rf"0.{a}{b}+{over(c, 4)}", rf"\frac{{{min(a, 7)}!}}{{{b}}}", rf"\sqrt[3]{{{a ** 3}}}\cdot {over(b, c)}"]))


def system(r, size=None):
    size = size or r.choice([2, 2, 3])
    names = "xyz"[:size]
    kind = r.choice(["one"] * 6 + ["none", "many"])
    rows = [[r.randint(-6, 6) for _ in names] for _ in range(size)]
    if kind != "one":
        rows[-1] = [2 * v for v in rows[0]] if size == 2 else [p + q for p, q in zip(rows[0], rows[1])]
    if any(sum(map(bool, row)) < 2 for row in rows) or not all(map(any, zip(*rows))):
        return None
    rank = sp.Matrix(rows).rank()
    if rank != (size if kind == "one" else size - 1):
        return None
    if r.random() < .5:
        point = [F(nz(r), r.choice([1, 1, 2, 3])) for _ in names]
    else:
        point = [F(nz(r)) for _ in names]
    right = [sum((a * p for a, p in zip(row, point)), F(0)) for row in rows]
    if kind == "none":
        right[-1] += nz(r)
    lines = [f"{terms(*zip(row, names))}={num(b)}" for row, b in zip(rows, right)]
    latex = r"\begin{cases}" + r"\\".join(lines) + r"\end{cases}"
    solved = sp.linsolve([l - rr for _, l, rr in read_line(latex)[0]], *(symbol(n) for n in names))
    out = {"topic": "linear-system", "ask": "solve", "latex": latex}
    if not solved:
        return {**out, "solutions": "none"}
    sol = next(iter(solved))
    if sol.free_symbols:
        return {**out, "solutions": "infinitely-many", "general": dict(zip(names, map(exact, sol)))}
    return {**out, "solutions": "one", "answer": dict(zip(names, map(exact, sol)))}


# Version 7

def random_matrix(r, rows, cols, low=-6, high=6):
    return sp.Matrix(rows, cols, lambda i, j: r.randint(low, high))


def tex(m, kind="pmatrix"):
    return matrix([[F(int(v.p), int(v.q)) for v in m.row(i)] for i in range(m.rows)], kind)


def entries(m):
    return [[exact(v) for v in m.row(i)] for i in range(m.rows)]


def determinant(r):
    n = r.choice([2, 3, 3, 4])
    m = random_matrix(r, n, n)
    if r.random() < .15:
        m[n - 1, :] = 2 * m[0, :]
    return value_problem("determinant", tex(m, "vmatrix"), m.det())


def inverse(r):
    n = r.choice([2, 2, 3])
    m = random_matrix(r, n, n, -5, 5)
    if r.random() < .15:
        m[n - 1, :] = 3 * m[0, :]
    out = {"topic": "inverse", "ask": "evaluate", "latex": f"{tex(m)}^{{-1}}"}
    return {**out, "answer": "none"} if m.det() == 0 else {**out, "matrix": entries(m.inv())}


def product(r):
    a, b, c = (r.choice([2, 3]) for _ in range(3))
    p, q = random_matrix(r, a, b), random_matrix(r, b, c)
    return {"topic": "product", "ask": "evaluate", "latex": tex(p) + tex(q), "matrix": entries(p * q)}


def row_reduce(r):
    rows, cols = r.choice([(2, 3), (3, 4), (3, 5), (4, 3)])
    m = random_matrix(r, rows, cols, -4, 4)
    if r.random() < .3:
        m[rows - 1, :] = m[0, :] + m[1, :]
    return {"topic": "row-reduce", "ask": "row-reduce", "latex": tex(m), "matrix": entries(m.rref()[0])}


# Version 12

def some_function(r):
    a, b, n = nz(r, 1, 6), nz(r), r.randint(2, 5)
    ax = times(a, "x")
    return r.choice([
        poly([nz(r), nz(r), nz(r), nz(r)]), rf"x^{n}\sin({ax})", rf"x^{n}e^{{-{ax}}}", rf"\ln(x^2+{a})",
        rf"\sqrt{{x^2+{a}}}", over(poly([a, b]), "x^2+1"), rf"e^{{{ax}}}\cos({n}x)", rf"\sin^{n}({ax})",
        rf"\arctan({ax})", rf"\tan({ax})", rf"(x^2+{a})^{n}", rf"x\ln x+{ax}", over(r"\sin x", f"x^2+{a}"),
        rf"e^{{\sin({ax})}}", rf"\frac{{1}}{{\sqrt{{{a}+x^2}}}}"])


def derivative(r):
    f = some_function(r)
    second = r.random() < .2
    latex = rf"\frac{{d{'^2' if second else ''}}}{{dx{'^2' if second else ''}}}\left[{f}\right]"
    answer = sp.simplify(read(latex))
    return {"topic": "second-derivative" if second else "derivative", "ask": "evaluate", "latex": latex,
            "answer": exact(answer), "samples": samples(answer, SPOTS)}


def integrand(r):
    a, b, n = nz(r, 1, 6), nz(r, 1, 6), r.randint(1, 5)
    ax = times(a, "x")
    return r.choice([
        f"({poly([nz(r), nz(r), nz(r)])})", rf"\sin({ax})", rf"\cos({ax})", f"e^{{-{ax}}}", rf"x\sin({ax})",
        rf"xe^{{{ax}}}", rf"x^2e^{{{ax}}}", over(a, f"x+{b}"), over(1, f"x^2+{a * a}"), rf"x(x^2+{a})^{n}",
        rf"\sin^2({ax})", over("x", f"x^2+{a}"), rf"x^2\cos({ax})", over(1, rf"\sqrt{{x+{b}}}"),
        over(1, f"(x+{a})(x+{a + b})"), r"\ln({})".format(poly([a, b])), rf"e^{{x}}\sin({ax})", rf"\cos^3({ax})"])


def indefinite(r):
    f = integrand(r)
    answer = sp.integrate(read(f), x)
    if answer.has(sp.Integral, sp.Piecewise):
        return None
    if r"\ln" not in f:  # the integral of 1/x is ln|x|, not ln x
        answer = answer.replace(sp.log, lambda u: sp.log(u if u.is_positive else sp.Abs(u)))
    base = samples(answer, SPOTS)
    if len(base) < 4:
        return None
    # Antiderivatives may differ by a number, so compare changes from the first point.
    a0 = {symbol(k): sp.Rational(v) for k, v in base[0]["at"].items()}
    change = [{"from": base[0]["at"], "to": b["at"],
               "value": str(sp.N((answer.subs({symbol(k): sp.Rational(v) for k, v in b["at"].items()})
                                  - answer.subs(a0)), 15))} for b in base[1:]]
    return {"topic": "indefinite-integral", "ask": "evaluate", "latex": rf"\int {f}\,dx", "answer": exact(answer) + "+C",
            "changes": change}


def definite(r):
    f = integrand(r)
    low = r.choice([0, 0, 1])
    high = r.choice([low + 1, low + 2, r"\pi"] if "sin" in f or "cos" in f else [low + 1, low + 2, low + 3])
    if r.random() < .12 and "e^{-" in f:
        high = r"\infty"
    latex = rf"\int_{{{low}}}^{{{high}}} {f}\,dx"
    answer = sp.simplify(read(latex).doit())
    if answer.has(sp.Integral, sp.Piecewise) or not answer.is_finite:
        return None
    return value_problem("definite-integral", latex, answer)


# Version 21

def graph(r):
    a, b, k = nz(r, 1, 4), nz(r), nz(r, 1, 3)
    kx = times(k, "x")
    f, breaks = r.choice([
        (poly([nz(r, -3, 3), b]), []), (poly([nz(r, -2, 2), b, nz(r)]), []), (poly([1, 0, -a, nz(r, -3, 3)]), []),
        (rf"{a}\sin({kx})", []), (rf"\cos({kx})+{a}", []), (f"e^{{-{kx}}}", []), (rf"\ln(x+{a})", [-a]),
        (rf"\sqrt{{x+{a}}}", [-a]), (over(a, poly([1, -b])), [b]), (rf"|{poly([k, b])}|", []),
        (over("x", f"x^2+{a}"), []), (over("x^2", poly([1, 0, -a * a])), [-a, a]), (rf"x\sin({kx})", []),
        (rf"e^{{-x^2}}\cos({kx})", []), (rf"\arctan({kx})", []), (r"\tan x", ["pi/2 + n*pi"]),
        (rf"\frac{{\sin({kx})}}{{x}}", [0])])
    e = read(f)
    points = []
    for n in range(-40, 41):
        at = sp.Rational(n, 4)
        try:
            v = sp.N(e.subs(x, at), 15)
        except (ZeroDivisionError, ValueError):
            v = sp.nan
        points.append([str(at), str(v) if v.is_real and v.is_finite else None])
    return {"topic": "graph", "ask": "graph", "latex": f"y={f}", "window": {"x": [-10, 10], "y": [-10, 10]},
            "breaks": [str(v) for v in breaks], "points": points}


# Version 27

def limit(r):
    a, b, n = nz(r, 1, 7), nz(r, 1, 7), r.randint(2, 4)
    latex = r"\lim_{x\to " + r.choice([
        rf"0}}\frac{{\sin({times(a, 'x')})}}{{{times(b, 'x')}}}", rf"0}}\frac{{1-\cos({times(a, 'x')})}}{{{times(b, 'x^2')}}}",
        rf"\infty}}\frac{{{poly([a, 1, b])}}}{{{poly([b, 0, 1])}}}", rf"0}}\frac{{e^{{{times(a, 'x')}}}-1}}{{{times(b, 'x')}}}",
        rf"{a}}}\frac{{x^2-{a * a}}}{{x-{a}}}", rf"\infty}}(1+\frac{{{a}}}{{x}})^{{{times(b, 'x')}}}",
        rf"\infty}}\frac{{{power('x', n)}}}{{e^{{x}}}}", rf"0^+}}{times(a, 'x')}\ln x", rf"0^-}}\frac{{{a}}}{{x}}",
        rf"0}}\frac{{\sqrt{{x+{a * a}}}-{a}}}{{x}}", rf"0}}\frac{{\tan({times(a, 'x')})}}{{\sin({times(b, 'x')})}}",
        rf"\infty}}\frac{{{poly([a, b])}}}{{{poly([1, 0, b])}}}", rf"0}}\frac{{|x|}}{{x}}"])
    value = read(latex)
    if str(value.args[3]) == "+-":
        sides = {sp.limit(value.args[0], x, value.args[2], s) for s in "+-"} if value.args[2] != sp.oo \
            else {value.doit()}
        if len(sides) > 1:
            return {"topic": "limit", "ask": "evaluate", "latex": latex, "answer": "none"}
        return value_problem("limit", latex, sides.pop())
    return value_problem("limit", latex, value.doit())


def series(r):
    a, b = nz(r, 1, 5), r.randint(2, 7)
    if r.random() < .4:
        f, n = r.choice(["e^{%dx}" % a, rf"\sin({times(a, 'x')})", rf"\cos({times(a, 'x')})", rf"\ln(1+{times(a, 'x')})",
                         over(1, f"1-{times(a, 'x')}"), rf"\sqrt{{1+{times(a, 'x')}}}", rf"x^2e^{{-{times(a, 'x')}}}"]), r.randint(3, 6)
        p = sp.Poly(sp.series(read(f), x, 0, n + 1).removeO(), x)
        return {"topic": "taylor", "ask": "taylor", "latex": f, "around": "0", "degree": n,
                "coefficients": [exact(p.coeff_monomial(x**k)) for k in range(n + 1)]}
    latex = r.choice([
        rf"\sum_{{n=0}}^{{\infty}}\frac{{{a}}}{{{b}^n}}", rf"\sum_{{n=1}}^{{\infty}}\frac{{{a}}}{{n^2}}",
        rf"\sum_{{n=0}}^{{\infty}}\frac{{{a}^n}}{{n!}}", rf"\sum_{{n=1}}^{{\infty}}\frac{{{a}}}{{n(n+1)}}",
        rf"\sum_{{n=1}}^{{\infty}}\frac{{{a}}}{{n}}", rf"\sum_{{n=1}}^{{{10 * b}}} n^2", rf"\sum_{{n=1}}^{{\infty}}\frac{{{a}}}{{n^4}}",
        rf"\sum_{{n=1}}^{{\infty}}\frac{{n}}{{{b}^n}}", rf"\sum_{{n=1}}^{{{5 * b}}} ({a}n+{b})"])
    return value_problem("series", latex, sp.simplify(read(latex).doit()))


def eigen(r):
    n = r.choice([2, 2, 3])
    if r.random() < .6:
        p = random_matrix(r, n, n, -2, 2)
        if abs(p.det()) != 1:
            return None
        d = sp.diag(*[r.randint(-4, 5) for _ in range(n)])
        if r.random() < .3 and d[0, 0] == d[1, 1]:
            d[0, 1] = 1
        m = p * d * p.inv()
    else:
        m = random_matrix(r, 2, 2, -4, 5)
    if m.is_diagonal() or max(abs(v) for v in m) > 60:
        return None
    pairs = []
    for value, times_, vectors in m.eigenvects():
        pairs.append({"value": str(sp.nsimplify(value)), "multiplicity": int(times_),
                      "vectors": [[str(sp.simplify(v)) for v in vec] for vec in vectors]})
    return {"topic": "eigen", "ask": "eigenvalues-and-eigenvectors", "latex": tex(m), "eigen": pairs}


# Version 29

def surface(r):
    a, b, n = nz(r, 1, 6), nz(r, 1, 6), r.randint(2, 4)
    return r.choice([
        rf"{times(a, 'x^2y')}+{times(b, power('y', n))}", rf"\sin({times(a, 'x')}y)", rf"e^{{{times(a, 'x')}+{times(b, 'y')}}}",
        rf"x^{n}e^{{{times(a, 'y')}}}", rf"\ln(x^2+{times(a, 'y^2')}+1)", over("x", f"y^2+{a}"), rf"\sqrt{{x^2+y^2+{a}}}",
        rf"xy^{n}-{times(b, 'x')}", rf"{power('x', n)}\cos({times(a, 'y')})"])


def partial(r):
    f = surface(r)
    under = r.choice([r"\partial x", r"\partial y", r"\partial x\partial y", r"\partial x^2", r"\partial y^2"])
    top = r"\partial" if under in (r"\partial x", r"\partial y") else r"\partial^2"
    latex = rf"\frac{{{top}}}{{{under}}}\left[{f}\right]"
    answer = sp.simplify(read(latex))
    if not answer.free_symbols:
        return None
    return {"topic": "partial-derivative", "ask": "evaluate", "latex": latex, "answer": exact(answer), "samples": samples(answer, SPOTS)}


def gradient(r):
    f = surface(r) + (r.choice(["", "+z^2", "+xz", r"-\sin z"]))
    latex = rf"\nabla\left({f}\right)"
    parts = [sp.simplify(v) for v in read(latex)]
    spots = [{"x": F(k, 2), "y": F(k + 1, 3), "z": F(2 - k, 4)} for k in range(1, 5)]
    rows = [{"at": {k: str(v) for k, v in s.items() if k != "z" or len(parts) == 3},
             "value": [str(sp.N(p.subs({symbol(k): sp.Rational(v) for k, v in s.items()}), 15)) for p in parts]} for s in spots]
    return {"topic": "gradient", "ask": "evaluate", "latex": latex, "answer": [exact(p) for p in parts], "samples": rows}


def double(r):
    a, b, c, d = 0, nz(r, 1, 3), r.randint(0, 1), nz(r, 2, 4)
    m, n = r.randint(1, 3), r.randint(1, 3)
    body = r.choice([f"{power('x', m)}{power('y', n)}", f"({times(m, 'x')}+{times(n, 'y')})", rf"xe^{{y}}", rf"x\cos y", f"(x^2+y^2)"])
    top = r.choice([str(d), "x", "x^2", f"{d}-x" if d >= b else str(d)])
    low = str(c) if top == str(d) else "0"
    latex = rf"\int_{a}^{{{b}}}\int_{{{low}}}^{{{top}}} {body}\,dy\,dx"
    return value_problem("double-integral", latex, sp.simplify(read(latex).doit()))


def triple(r):
    a, b, c = nz(r, 1, 3), nz(r, 1, 3), nz(r, 1, 3)
    body = r.choice(["xyz", "(x+y+z)", "x^2yz", "xz", r"ze^{x}", "(x^2+y^2+z^2)", "y^2z"])
    zt, yt = r.choice([(str(c), str(b)), ("x+y", str(b)), ("y", "x"), (str(c), "x")])
    latex = rf"\int_0^{{{a}}}\int_0^{{{yt}}}\int_0^{{{zt}}} {body}\,dz\,dy\,dx"
    return value_problem("triple-integral", latex, sp.simplify(read(latex).doit()))


# Version 30

def ode(r):
    Y = sp.Function("y")
    k, a, m, y0 = nz(r, -5, 5), nz(r, -5, 5), nz(r, -4, 4), nz(r, -5, 5)
    n = r.randint(1, 3)
    d1, d2 = Y(x).diff(x), Y(x).diff(x, 2)
    if a == -m:
        m = -m
    side = "+" if a > 0 else "-"
    p, q = nz(r, -5, 5), nz(r, -5, 5)
    w = nz(r, 1, 5)
    latex, order, eq = r.choice([
        (f"y'={times(k, power('x', n))}y", 1, d1 - k * x**n * Y(x)),
        (f"y'{side}{times(abs(a), 'y')}={times(k, f'e^{{{times(m, "x")}}}')}", 1, d1 + a * Y(x) - k * sp.exp(m * x)),
        (f"y'{side}{times(abs(a), 'y')}={times(k, 'x')}", 1, d1 + a * Y(x) - k * x),
        (f"xy'+{times(abs(a), 'y')}={power('x', n)}", 1, x * d1 + abs(a) * Y(x) - x**n),
        (terms((1, "y''"), (-(p + q), "y'"), (p * q, "y")) + "=0", 2, d2 - (p + q) * d1 + p * q * Y(x)),
        (terms((1, "y''"), (-2 * a, "y'"), (a * a + w * w, "y")) + "=0", 2, d2 - 2 * a * d1 + (a * a + w * w) * Y(x)),
        (terms((1, "y''"), (w * w, "y")) + f"={times(k, 'x')}", 2, d2 + w * w * Y(x) - k * x),
        (terms((1, "y''"), (-(p + q), "y'"), (p * q, "y")) + f"={num(k)}", 2, d2 - (p + q) * d1 + p * q * Y(x) - k)])
    start, given = {}, []
    if r.random() < .4 and not latex.startswith("xy'"):
        start = {Y(0): y0}
        given = [f"y(0)={y0}"]
        if order == 2:
            start[d1.subs(x, 0)] = k
            given.append(f"y'(0)={k}")
    sol = sp.dsolve(eq, Y(x), ics=start or None)
    answer = sp.expand(sol.rhs).subs({sp.Symbol("C1"): symbol("C_1" if order == 2 else "C"), sp.Symbol("C2"): symbol("C_2")})
    out = {"topic": "ode-order-%d" % order, "ask": "solve", "latex": latex}
    if given:
        out["given"] = given
    return {**out, "answer": f"y={exact(answer)}"}


def physics(r):
    return r.choice(PHYSICS)(r)


# bank, version, [(maker, how many)]
BANKS = [
    ("arithmetic-and-systems", 6, [(arithmetic, 40), (system, 60)]),
    ("matrices", 7, [(determinant, 25), (inverse, 25), (product, 25), (row_reduce, 25)]),
    ("derivatives-and-integrals", 12, [(derivative, 80), (indefinite, 60), (definite, 60)]),
    ("graphs", 21, [(graph, 50)]),
    ("limits-series-eigen", 27, [(limit, 30), (series, 30), (eigen, 40)]),
    ("calculus-3", 29, [(partial, 25), (gradient, 25), (double, 25), (triple, 25)]),
    ("odes", 30, [(ode, 100)]),
    ("physics", 38, [(physics, 100)]),
]


def spell(value):
    """tidy() for every piece of LaTeX in a problem."""
    if isinstance(value, str):
        return tidy(value)
    if isinstance(value, dict):
        return {k: spell(v) for k, v in value.items()}
    return [spell(v) for v in value]


def make(name, version, makers, seed):
    rng = random.Random(f"{seed}-{name}")
    seen, out = set(), []
    for maker, wanted in makers:
        kept = tries = 0
        while kept < wanted:
            tries += 1
            if tries > 80 * wanted:
                raise SystemExit(f"{name}: {maker.__name__} ran out at {kept}")
            p = maker(rng)
            if p is None or (key := p.get("latex", p.get("question"))) in seen:
                continue
            seen.add(key)
            p.update({k: spell(p[k]) for k in ("latex", "answer", "general", "matrix", "coefficients") if k in p})
            kept += 1
            out.append({"id": f"{name}-{len(out) + 1:03}", "version": version, **p})
    return out


def main():
    args = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    args.add_argument("banks", nargs="*", help="which banks to make; all of them if left out")
    args.add_argument("--seed", type=int, default=1)
    args.add_argument("--out", type=pathlib.Path, default=ROOT / "problems")
    args = args.parse_args()
    unknown = set(args.banks) - {b[0] for b in BANKS}
    if unknown:
        raise SystemExit(f"no such bank: {', '.join(sorted(unknown))}")
    for name, *rest in BANKS:
        if args.banks and name not in args.banks:
            continue
        records = make(name, *rest, args.seed)
        write(args.out / f"{name}.jsonl", records)
        print(name, len(records))


if __name__ == "__main__":
    main()
