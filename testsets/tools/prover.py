"""Decides whether a step is correct or a slip, and proves each slip.

judge() returns None for a correct step, or a proof for a slip. A proof is a
dictionary saying which numbers show that the two lines disagree, or, for the few
slips no number can show, a "reason". It raises Undecided rather than guess.
"""
import random
import re

import mpmath
import sympy as sp

from reader import read, read_line, read_relation, symbol

X = symbol("x")
Y, DY, DDY = symbol("y"), symbol("y'"), symbol("y''")
CONSTANTS = [symbol(c) for c in ("C", "C_1", "C_2")]
TOLERANCE = 1e-20


class Undecided(Exception):
    pass


def judge(relation, before, after, given=()):
    return CHECKS[relation](before, after, given)


def number(value, digits=30):
    """A real number, or None where the expression has no real value."""
    try:
        v = complex_value(value, digits)
    except (ValueError, TypeError, ZeroDivisionError, OverflowError):
        return None
    if v is None or not mpmath.isfinite(v) or abs(mpmath.im(v)) > 1e-18:
        return None
    return mpmath.re(v)


def complex_value(value, digits):
    v = sp.N(value, digits, maxn=200)
    if v.has(sp.nan, sp.zoo, sp.oo) or not v.is_number:
        return None
    return mpmath.mpmathify(v)


def points(symbols, count=60, seed=5):
    """Test points: a few small whole numbers a person can check, then awkward fractions."""
    rng = random.Random(seed)
    names = sorted(symbols, key=str)
    small = [2, 3, -1, 5, -2]
    for k in range(len(small)):
        yield {s: sp.Integer(small[(k + j) % len(small)]) for j, s in enumerate(names)}
    for k in range(count):
        reach = 60 if k % 3 else 400  # some far out, for math such as sqrt(x-9)
        yield {s: sp.Rational(rng.randint(-reach, reach), rng.choice([7, 11, 13])) for s in names}


def show(point):
    return {str(k): str(v) for k, v in point.items()}


def far(a, b):
    return abs(a - b) > TOLERANCE * max(1, abs(a), abs(b))


def differ(a, b, seed=5):
    """A point where a and b have different real values, or None if they always agree."""
    a, b = sp.sympify(a).doit(), sp.sympify(b).doit()
    # Work the numbers out even if the symbols vanish, but at most once for constants.
    symbols = a.free_symbols | b.free_symbols
    agreed = 0
    for p in points(symbols, 60 if symbols else 1, seed):
        va, vb = number(a.subs(p)), number(b.subs(p))
        if va is None or vb is None:
            continue
        if far(va, vb):
            return {"at": show(p), "before": mpmath.nstr(va, 12), "after": mpmath.nstr(vb, 12)}
        agreed += 1
    if agreed < (6 if symbols else 1):
        raise Undecided(f"too few usable points for {a} and {b}")
    return None


def same_value(before, after, _given):
    a, b = read(before), read(after)
    if isinstance(a, sp.MatrixBase) or isinstance(b, sp.MatrixBase):
        if getattr(a, "shape", None) != getattr(b, "shape", None):
            return {"reason": "the two sides have different sizes"}
        for i in range(a.rows):
            for j in range(a.cols):
                proof = differ(a[i, j], b[i, j])
                if proof:
                    return {"entry": [i + 1, j + 1], **proof}
        return None
    return differ(a, b)


# Equations and inequalities

def holds(line, point):
    """Whether a line of equations is true at a point. None means it has no value there."""
    undefined = False
    for option in line:
        results = []
        for op, left, right in option:
            a, b = number(left.subs(point)), number(right.subs(point))
            if a is None or b is None:
                results.append(None)
            elif op is sp.Eq:
                results.append(not far(a, b))
            else:
                gap = 0 if not far(a, b) else a - b
                results.append({sp.Lt: gap < 0, sp.Gt: gap > 0, sp.Le: gap <= 0, sp.Ge: gap >= 0}[op])
        if all(results):
            return True
        undefined |= None in results
    return None if undefined else False


def solutions(line):
    """Points that make a line true. Extra letters get random values."""
    found = []
    for option in line:
        symbols = set().union(*((l - r).free_symbols for _, l, r in option))
        if any(op is not sp.Eq for op, _, _ in option):
            if len(symbols) != 1:
                raise Undecided("inequality with more than one letter")
            s = symbols.pop()
            grid = {sp.Rational(k, 12) for k in range(-1200, 1201)}
            for _, l, r in option:
                roots = sp.solve(l - r, s)
                grid |= {r0 + d for r0 in roots if r0.is_real for d in (0, sp.Rational(1, 100), -sp.Rational(1, 100))}
            # Ends of every interval matter most, so keep the points next to a change.
            grid = sorted(grid)
            truth = [bool(holds([option], {s: g})) for g in grid]
            for k, ok in enumerate(truth):
                edge = k in (0, len(grid) - 1) or truth[k - 1] != ok or truth[k + 1] != ok
                if ok and (edge or k % 60 == 0):
                    found.append({s: grid[k]})
            continue
        equations = [l - r for _, l, r in option]
        free = max(0, len(symbols) - len(equations))
        names = sorted(symbols, key=str)
        for trial in range(4 if free else 1):
            rng = random.Random(trial)
            chosen = {s: sp.Rational(rng.randint(2, 40), rng.choice([1, 3, 7])) for s in rng.sample(names, free)}
            unknowns = [s for s in names if s not in chosen]
            for sol in sp.solve([e.subs(chosen) for e in equations], unknowns, dict=True):
                point = {**chosen, **sol}
                loose = set().union(*(sp.sympify(v).free_symbols for v in point.values())) | (symbols - set(point))
                fill = {s: sp.Rational(rng.randint(-9, 9), 2) for s in loose}
                point = {k: sp.sympify(v).subs(fill) for k, v in {**fill, **point}.items()}
                if holds([option], point):
                    found.append(point)
    return found


def breaks(line, other):
    """A solution of line that makes other false, or None if other always holds."""
    found = solutions(line)
    if not found:
        raise Undecided("the first line has no solution to try")
    letters = set().union(*((l - r).free_symbols for o in other for _, l, r in o))
    unclear = False
    for p in found:
        if letters - set(p):
            raise Undecided(f"{letters - set(p)} appear only in the second line")
        truth = holds(other, p)
        if truth is False:
            return p
        unclear |= truth is None
    if unclear:
        raise Undecided("the second line has no value at some solutions")
    return None


def follows(before, after, _given):
    p = breaks(read_line(before), read_line(after))
    return p and {"at": show(p), "before": "true", "after": "false"}


def worked(latex, point, borrowed=None):
    """A line worked out exactly, the way the shared hint format writes it."""
    def value(e):
        return sp.simplify(sp.sympify(e).doit().subs(point))

    if latex.startswith("="):
        return [[borrowed, value(read(latex[1:]))]]
    if not any(sign in latex for sign in ("=", "<", ">", r"\le ", r"\ge ")):
        return [[value(read(latex))]]
    return [[value(l), value(r)] for option in read_line(latex) for _, l, r in option]


def reversible(before, after):
    """Whether the second line also leads back to the first, so nothing was gained."""
    try:
        return breaks(read_line(after), read_line(before)) is None
    except Undecided:
        return False


# Calculus

def open_integrals(e):
    """The indefinite integrals in e, each with the number in front of it, and what is left."""
    parts, rest = [], sp.expand(e, deep=False)
    for integral in list(rest.atoms(sp.Integral)):
        if len(integral.limits[0]) > 1:
            continue
        mark = sp.Dummy()
        marked = rest.subs(integral, mark)
        parts.append((sp.diff(marked, mark), integral))
        rest = marked.subs(mark, 0)
        if parts[-1][0].free_symbols:
            raise Undecided("an integral with a variable in front of it")
    return parts, rest


def antiderivative(before, after, given):
    """Both lines must have the same derivative, and the + C must not disappear."""
    swap = {}
    for g in given:
        _, left, right = read_relation(g)
        swap[left] = right

    def slope(e):
        parts, rest = open_integrals(e)
        out = sp.diff(rest.subs(swap), X)
        for coefficient, integral in parts:
            u = integral.limits[0][0]
            # The derivative of an integral is what is inside it, times u' by the chain rule.
            out += coefficient * integral.function.subs(swap) * (sp.diff(swap[u], X) if u in swap else 1)
        return out

    a, b = read(before), read(after)
    proof = differ(slope(a), slope(b))
    if proof:
        return {"slopes": True, **proof}

    def has_constant(e):
        return bool(open_integrals(e)[0]) or symbol("C") in e.free_symbols

    if has_constant(a) and not has_constant(b):
        return {"reason": "the + C is missing"}
    return None


def derivative_of(before, after, _given):
    _, name, f = read_relation(before)
    _, dname, g = read_relation(after)
    order = str(dname).count("'") - str(name).count("'")
    if order < 1:
        raise Undecided("the second line is not a derivative")
    return differ(sp.diff(f, X, order), g)


# Matrices

def row_equivalent(before, after, _given):
    """Two augmented matrices must have exactly the same solutions."""
    a, b = read(before), read(after)
    if a.shape != b.shape:
        return {"reason": "the two matrices have different sizes"}
    if a.rref()[0] == b.rref()[0]:
        return None
    n = a.cols - 1
    names = [symbol(s) for s in "xyzw"[:n]]
    for first, second, label in ((a, b, "before"), (b, a, "after")):
        for sol in sp.linsolve((first[:, :n], first[:, n]), *names):
            free = sorted(sp.Tuple(*sol).free_symbols, key=str)
            for p in points(free, 5) if free else [{}]:
                v = sp.Matrix([s.subs(p) for s in sol])
                if second[:, :n] * v != second[:, n]:
                    return {"solves_only": label, "at": show(dict(zip(names, v)))}
    raise Undecided("the matrices differ but neither has a solution")


# ODEs. y, y' and y'' are plain letters, so every line is an equation between numbers.

def total(e):
    return sp.diff(e, X) + sp.diff(e, Y) * DY + sp.diff(e, DY) * DDY


def gap_of(latex):
    _, left, right = read_relation(latex, depends=("y",))
    gap = left - right
    dx = symbol("dx")
    if gap.has(symbol("dy")) or gap.has(dx):
        return sp.expand(gap.subs(symbol("dy"), DY * dx) / dx), True
    parts, rest = open_integrals(gap)
    if parts:
        # Take the derivative of both sides, which removes the integral signs.
        slope = total(rest)
        for coefficient, integral in parts:
            slope += coefficient * integral.function * (DY if integral.limits[0][0] == Y else 1)
        return slope, True
    return gap, DY in gap.free_symbols or DDY in gap.free_symbols


def slopes_of(gap, is_equation):
    """y' in terms of x and y, for an ODE or for a family of curves with one C.

    None means the line is a single curve, with no C in it.
    """
    c = symbol("C")
    if is_equation:
        found = sp.solve(gap, DY)
    elif c not in gap.free_symbols:
        return None
    else:
        found = [-sp.diff(level, X) / sp.diff(level, Y) for level in sp.solve(gap, c)]
    if not found:
        raise Undecided("cannot find the slope")
    return found


def ode(before, after, given):
    a, a_eq = gap_of(before)
    b, b_eq = gap_of(after)
    if DDY in a.free_symbols:
        return second_order(a, b)
    sa, sb = slopes_of(a, a_eq), slopes_of(b, b_eq)
    if sa is None:
        raise Undecided("the first line has no C")
    if sb is None:
        if not given:
            return {"reason": "the constant C is missing"}
        return through_start(sa[0], b, given)
    for one in sb:
        proof = differ(sa[0], one)
        if proof:
            return {"slopes": True, **proof}
    return None


def through_start(slope, curve, given):
    """One curve must obey the ODE and pass through the starting point, given as y(0)=3."""
    y = sp.solve(curve, Y)[0]
    proof = differ(sp.diff(y, X), slope.subs(Y, y))
    if proof:
        return {"slopes": True, **proof}
    x0, y0 = re.fullmatch(r"y\((.*)\)=(.*)", given[0]).groups()
    proof = differ(y.subs(X, read(x0)), read(y0))
    return proof and {**proof, "at": {"x": x0}}


def second_order(a, b):
    if DDY in b.free_symbols:
        return differ(sp.solve(a, DDY)[0], sp.solve(b, DDY)[0])
    y = sp.solve(b, Y)[0]
    used = [c for c in CONSTANTS if c in y.free_symbols]
    proof = differ(a.subs({DDY: sp.diff(y, X, 2), DY: sp.diff(y, X), Y: y}), 0)
    if proof:
        return {"residual": True, **proof}
    if len(used) < 2:
        return {"reason": "a second-order equation needs two constants"}
    u, v = (sp.diff(y, c) for c in used)
    if differ(u * sp.diff(v, X) - v * sp.diff(u, X), 0) is None:
        return {"reason": "the two parts of the solution are multiples of each other"}
    return None


def characteristic(before, after, _given):
    a, _ = gap_of(before)
    _, left, right = read_relation(after)
    r = symbol("r")
    want = sp.expand(a.subs({DDY: r**2, DY: r, Y: 1}))
    got = sp.expand(left - right)
    scale = sp.Poly(want, r).LC() / sp.Poly(got, r).LC()
    return differ(want, got * scale)


# Units

def units(before, after, _given):
    a, b = (sp.expand(read(t)) for t in (before, after))
    for value, which in ((a, "before"), (b, "after")):
        kinds = {sp.Mul(*[f for f in sp.Mul.make_args(t) if f.free_symbols]) for t in sp.Add.make_args(value)}
        if len(kinds) > 1:
            return {"reason": f"adds different kinds of quantity ({which})",
                    "units": sorted(str(k).replace("unit_", "") for k in kinds)}
    ratio = sp.simplify(a / b)
    if ratio.free_symbols:
        return {"reason": "the two lines have different units"}
    return None if ratio == 1 else {"ratio": str(sp.nsimplify(ratio))}


CHECKS = {
    "same-value": same_value,
    "follows": follows,
    "antiderivative": antiderivative,
    "derivative-of": derivative_of,
    "row-equivalent": row_equivalent,
    "ode": ode,
    "characteristic": characteristic,
    "units": units,
}
