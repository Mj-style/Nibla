"""Checks every saved set. Usage: python tools/check.py [FILE ...]

Steps are judged again from the saved text. Problems are tested without SymPy's
algebra where possible: integrals by adding up slices, derivatives from nearby
points, and solutions by putting them back into the equations.
"""
import json
import pathlib
import re
import sys
import uuid
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction as F

import mpmath as mp
import sympy as sp

from make_quiet import verdict
from make_steps import CONTINUES, REASONS, SETS, proof_of
from physics import CONSTANTS
from prover import holds, judge, reversible, solutions
from reader import read, read_line, symbol
from student_habits import TOPICS, prove

ROOT = pathlib.Path(__file__).parent.parent
EXPECTED = {
    "steps/algebra-signs": (500, 300), "steps/algebra-equations": (500, 300), "steps/derivatives": (300, 200),
    "steps/integrals": (300, 200), "steps/row-operations": (300, 200), "steps/odes": (200, 150), "steps/units": (60, 60),
    "steps/stay-quiet": 600, "steps/student-habits": 500, "steps/may-miss": 60, "problems/arithmetic-and-systems": 100, "problems/matrices": 100,
    "problems/derivatives-and-integrals": 200, "problems/graphs": 50, "problems/limits-series-eigen": 100,
    "problems/calculus-3": 100, "problems/odes": 100, "problems/physics": 100,
}
mp.mp.dps = 20


def close(a, b, digits=9):
    if mp.isinf(a) or mp.isinf(b):
        return a == b
    return abs(a - b) <= mp.mpf(10) ** -digits * max(1, abs(a), abs(b))


def need(ok, message):
    if not ok:
        raise AssertionError(message)


def numeric(expr, letters):
    """A plain numeric function, so nothing is simplified on the way."""
    return sp.lambdify(letters, expr, "mpmath")


def saved(text):
    return {"infinity": mp.inf, "-infinity": -mp.inf}.get(text) if "inf" in text else mp.mpf(text)


def at(point):
    return {symbol(k): mp.mpf(F(v).numerator) / F(v).denominator for k, v in point.items()}


def evaluate(latex, point):
    e = read(latex)
    point = at(point)
    letters = sorted(e.free_symbols, key=str)
    return numeric(e, letters)(*(point[s] for s in letters))


def brute(e):
    """The value of a limit, sum or integral, worked out by numbers alone."""
    if isinstance(e, sp.Integral):
        # SymPy lists the innermost integral first.
        letters = [limit[0] for limit in e.limits]
        f = numeric(e.function, letters)
        bounds = [tuple(numeric(b, letters) for b in limit[1:]) for limit in e.limits]
        if e.limits[-1][2] == sp.oo:
            return mp.quad(f, [bounds[0][0](mp.mpf(0)), 5, 20, mp.inf])
        nodes = FINE if len(letters) == 1 else COARSE

        def layer(depth, point):
            if depth < 0:
                return f(*point)
            low, high = (b(*point) for b in bounds[depth])
            return gauss(lambda t: layer(depth - 1, point[:depth] + [t] + point[depth + 1:]), low, high, nodes)

        return layer(len(letters) - 1, [mp.mpf(0)] * len(letters))
    if isinstance(e, sp.Sum):
        n, low, high = e.limits[0]
        f = numeric(e.function, [n])
        if high != sp.oo:
            return mp.fsum(f(mp.mpf(k)) for k in range(int(low), int(high) + 1))
        if mp.isinf(brute_growth(f)):
            return mp.inf
        return mp.nsum(f, [int(low), mp.inf])
    if isinstance(e, sp.Limit):
        f, v, point, side = e.args
        g = numeric(f, [v])
        sides = {"+": [1], "-": [-1], "+-": [1, -1]}[str(side)]
        values = []
        with mp.workdps(60):
            for s in sides if point != sp.oo else [1]:
                near = [g(mp.mpf(10) ** k if point == sp.oo else mp.mpf(sp.N(point, 50)) + s * mp.mpf(10) ** -k) for k in (12, 14)]
                if abs(near[1]) > 1e10 and abs(near[1]) > 10 * abs(near[0]):
                    values.append(mp.sign(near[1]) * mp.inf)
                else:
                    values.append(near[1])
        need(len(values) == 1 or close(values[0], values[1], 8), "the two sides disagree")
        return values[0]
    return numeric(e, [])()


def brute_growth(f):
    """Terms like 1/n add up without end."""
    return mp.inf if f(mp.mpf(10) ** 8) * 10**8 > mp.mpf("1e-3") else 0


COARSE, FINE = (mp.calculus.quadrature.GaussLegendre(mp.mp).calc_nodes(degree, 80) for degree in (3, 5))


def gauss(f, lo, hi, nodes=FINE):
    mid, half = (hi + lo) / 2, (hi - lo) / 2
    return half * mp.fsum(w * f(mid + half * t) for t, w in nodes)


def strip_derivative(latex):
    top, inside = re.fullmatch(r"\\frac(.*?)\\left\[(.*)\\right\]", latex).groups()
    under = top.split("}{")[1]
    names = re.findall(r"(?:d|\\partial )([xy])(\^\{2\})?", under)
    return [n for n, squared in names for _ in range(2 if squared else 1)], read(inside)


def slope(f, names, point):
    letters = [symbol(n) for n in "xyz"]
    g = numeric(f, letters)
    where = tuple(point.get(s, mp.mpf(1)) for s in letters)
    orders = tuple(names.count(str(s)) for s in letters)
    return mp.diff(g, where, orders)


def rational_matrix(rows):
    return [[F(str(read(v))) for v in row] for row in rows]


def grid(latex):
    m = read(latex)
    return [[F(int(v.p), int(v.q)) for v in m.row(i)] for i in range(m.rows)]


def multiply(a, b):
    return [[sum(p * q for p, q in zip(row, col)) for col in zip(*b)] for row in a]


def reduce_rows(rows):
    """Our own row reduction, in exact fractions."""
    rows, lead = [r[:] for r in rows], 0
    for col in range(len(rows[0])):
        pick = next((i for i in range(lead, len(rows)) if rows[i][col]), None)
        if pick is None:
            continue
        rows[lead], rows[pick] = rows[pick], rows[lead]
        rows[lead] = [v / rows[lead][col] for v in rows[lead]]
        for i in range(len(rows)):
            if i != lead:
                rows[i] = [a - rows[i][col] * b for a, b in zip(rows[i], rows[lead])]
        lead += 1
        if lead == len(rows):
            break
    return rows


def check_system(p):
    lines = read_line(p["latex"])[0]
    names = [n for n in "xyz" if any(symbol(n) in (l - r).free_symbols for _, l, r in lines)]
    rows = []
    for _, left, right in lines:
        e = sp.expand(left - right)
        rows.append([F(str(e.coeff(symbol(n)))) for n in names] + [-F(str(e.subs({symbol(n): 0 for n in names})))])
    reduced = reduce_rows(rows)
    impossible = any(not any(r[:-1]) and r[-1] for r in reduced)
    rank = sum(any(r[:-1]) for r in reduced)
    kind = "none" if impossible else "one" if rank == len(names) else "infinitely-many"
    need(kind == p["solutions"], f"has {kind} solutions")
    answer = p.get("answer") or p.get("general")
    if answer:
        point = {symbol(k): read(v) for k, v in answer.items()}
        for _, left, right in lines:
            need(sp.expand((left - right).subs(point, simultaneous=True)) == 0, "the solution does not fit")


def check_matrix(p):
    if p["topic"] == "product":
        r = p["latex"].replace(r"\end{pmatrix}\begin", r"\end{pmatrix}@\begin").split("@")
        need(multiply(grid(r[0]), grid(r[1])) == rational_matrix(p["matrix"]), "wrong product")
    elif p["topic"] == "inverse":
        m = grid(p["latex"].removesuffix("^{-1}"))
        size = len(m)
        one = [[F(i == j) for j in range(size)] for i in range(size)]
        if p.get("answer") == "none":
            need(not all(any(r) for r in reduce_rows(m)), "it does have an inverse")
        else:
            need(multiply(m, rational_matrix(p["matrix"])) == one, "times its inverse is not 1")
    else:
        need(reduce_rows(grid(p["latex"])) == rational_matrix(p["matrix"]), "wrong reduced form")


def complex_number(latex):
    """The reader takes i for an ordinary letter."""
    return read(latex).subs(symbol("i"), sp.I)


def check_eigen(p):
    m = read(p["latex"])
    total = 0
    for pair in p["eigen"]:
        value = complex_number(pair["value"])
        total += pair["multiplicity"]
        vectors = [sp.Matrix([complex_number(v) for v in vec]) for vec in pair["vectors"]]
        for v in vectors:
            gap = (m * v - value * v).applyfunc(lambda t: abs(sp.N(t, 20)))
            need(max(gap) < 1e-15 and any(v), f"{list(v)} is not an eigenvector")
        need(sp.Matrix.hstack(*vectors).rank() == len(vectors) <= pair["multiplicity"], "repeated eigenvectors")
        kernel = m.rows - (m - value * sp.eye(m.rows)).applyfunc(sp.nsimplify).rank(simplify=True)
        need(kernel == len(vectors), "missing an eigenvector")
    need(total == m.rows, "wrong number of eigenvalues")


def check_ode(p):
    options = {"depends": ("y",)}
    left, right = p["latex"].split("=")
    gap = read(left, **options) - read(right, **options)
    x = symbol("x")
    y = read(p["answer"].removeprefix("y(x)="))
    constants = [s for s in y.free_symbols if s != x]
    order = 2 if "y''" in p["latex"] else 1
    need(len(constants) == (0 if "given" in p else order), "wrong number of constants")
    fill = {c: k + 2 for k, c in enumerate(constants)}
    f = numeric(y.subs(fill), [x])
    letters = [x, symbol("y"), symbol("y'"), symbol("y''")]
    g = numeric(gap, letters)
    for t in ("0.4", "0.9", "1.3"):
        t = mp.mpf(t)
        values = [f(t), mp.diff(f, t), mp.diff(f, t, 2)]
        need(abs(g(t, *values)) < mp.mpf("1e-7") * max(1, *map(abs, values)), "does not solve the equation")
    for start in p.get("given", []):
        name, t, value = re.fullmatch(r"(y'?)\((.*)\)=(.*)", start).groups()
        need(close(mp.diff(f, mp.mpf(t), name.count("'")), mp.mpf(value)), f"misses {start}")
    if order == 2 and constants:
        u, v = (numeric(sp.diff(y, c), [x]) for c in constants)
        t = mp.mpf("0.4")
        need(abs(u(t) * mp.diff(v, t) - v(t) * mp.diff(u, t)) > 1e-12, "the two parts are multiples of each other")


def check_breaks(p, f):
    """Each break must be real, and no gap or jump may go unlisted."""
    def value(t):
        try:
            v = f(mp.mpf(t))
            return None if mp.im(v) or mp.isinf(v) or mp.isnan(v) else v
        except (ZeroDivisionError, ValueError):
            return None

    places = []
    for b in p["breaks"]:
        first = read(b["x"])
        for n in range(-4, 5) if first.has(symbol("n")) else [0]:
            t = mp.mpf(sp.N(first.subs(symbol("n"), n), 25))
            near = [value(t - mp.mpf("1e-9")), value(t + mp.mpf("1e-9"))]
            real = [v for v in near if v is not None]
            kind = "end" if len(real) == 1 and abs(real[0]) < 1 else "asymptote" if max(map(abs, real)) > 15 else "hole"
            need(b["kind"] == kind and (kind != "hole" or value(t) is None), f"the break at {b['x']} looks like: {kind}")
            places.append(t)
    points = [(mp.mpf(F(t).numerator) / F(t).denominator, v) for t, v in p["points"]]
    for (t, v), (u, w) in zip(points, points[1:]):
        listed = any(t - 0.001 <= b <= u + 0.001 for b in places)
        need((v is None) == (w is None) or listed, f"a gap near {t} is not listed")
        if v is not None and w is not None and not listed:
            middle = [value(t + (u - t) * k / 50) for k in range(51)]
            need(None not in middle, f"a gap near {t} is not listed")
            need(not any(a * b < 0 and min(abs(a), abs(b)) > 20 for a, b in zip(middle, middle[1:])), f"a jump near {t} is not listed")


def check_vectors(p):
    """Works the answer out again from the numbers in the question."""
    a, b = [[int(v) for v in m.split(",")] for m in re.findall(r"\(([-\d, ]+)\)", p["question"])]
    dot = sum(x * y for x, y in zip(a, b))
    size = lambda v: mp.sqrt(sum(x * x for x in v))
    turn = [b[1] * a[2] - b[2] * a[1], b[2] * a[0] - b[0] * a[2], b[0] * a[1] - b[1] * a[0]]
    want = {"N": size([x + y for x, y in zip(a, b)]), "J": dot, "rad": mp.acos(dot / size(a) / size(b)), "N m": size(turn)}
    need(p["unit"] in want and close(want[p["unit"]], mp.mpf(p["decimal"]), 8), "the numbers in the question disagree")
    word = {"N": "total force", "J": "work", "rad": "radians", "N m": "torque"}[p["unit"]]
    need(word in p["question"] and p.get("vector") == (turn if p["unit"] == "N m" else None), "wrong unit or vector")


UNITS = {  # which unit goes with which formula
    r"v=\sqrt{2gh}": "m/s", r"t=\sqrt{\frac{2h}{g}}": "s", r"s=\frac{v^2}{2a}": "m", r"R=\frac{v^2\sin 2\theta}{g}": "m",
    r"F=mg\sin\theta": "N", r"a=\frac{F-\mu mg}{m}": "m/s^2", r"K=\frac{1}{2}mv^2": "J", r"U=\frac{1}{2}kx^2": "J",
    r"T=2\pi\sqrt{\frac{L}{g}}": "s", r"v=\frac{m_1v_1+m_2v_2}{m_1+m_2}": "m/s", r"F=\frac{mv^2}{r}": "N",
    r"F=\frac{Gm_1m_2}{r^2}": "N", r"F=\frac{k_eq_1q_2}{r^2}": "N", r"I=\frac{V}{R_1}+\frac{V}{R_2}": "A",
    r"V=V_0e^{-\frac{t}{RC}}": "V", r"E=\frac{hc}{\lambda}": "J", r"v=\sqrt{\frac{2eV}{m_e}}": "m/s", r"p=\frac{nRT}{V}": "Pa",
}


def check_problem(p):
    topic = p["topic"]
    if topic == "linear-system":
        check_system(p)
    elif topic in ("product", "inverse", "row-reduce"):
        check_matrix(p)
    elif topic == "eigen":
        check_eigen(p)
    elif topic.startswith("ode"):
        check_ode(p)
    elif topic == "taylor":
        f = numeric(read(p["latex"]), [symbol("x")])
        want = mp.taylor(f, 0, p["degree"])
        for a, b in zip(want, p["coefficients"], strict=True):
            need(close(a, evaluate(b, {})), f"coefficient {b}")
    elif topic in ("derivative", "second-derivative", "partial-derivative"):
        names, f = strip_derivative(p["latex"])
        need(len(p["samples"]) >= 4, "too few samples")
        for s in p["samples"]:
            v = mp.mpf(s["value"])
            need(close(slope(f, names, at(s["at"])), v, 7), f"slope at {s['at']}")
            need(close(evaluate(p["answer"], s["at"]), v), f"answer at {s['at']}")
    elif topic == "gradient":
        f = read(p["latex"].removeprefix(r"\nabla"))
        for s in p["samples"]:
            for name, answer, v in zip("xyz", p["answer"], s["value"]):
                need(close(slope(f, [name], at(s["at"])), mp.mpf(v), 7), f"{name} slope at {s['at']}")
                need(close(evaluate(answer, s["at"]), mp.mpf(v)), f"answer at {s['at']}")
            need(len(p["answer"]) == len(s["value"]) == len(s["at"]), "wrong length")
    elif topic == "indefinite-integral":
        f = numeric(read(p["latex"]).function, [symbol("x")])
        answer = numeric(read(p["answer"].removesuffix("+C")), [symbol("x")])
        for c in p["changes"]:
            a, b = (at(c[k])[symbol("x")] for k in ("from", "to"))
            need(close(gauss(f, a, b), mp.mpf(c["value"])), "wrong change")
            need(close(answer(b) - answer(a), mp.mpf(c["value"])), "answer changes differently")
    elif topic == "graph":
        f = numeric(read(p["latex"].removeprefix("y=")), [symbol("x")])
        need([F(t) for t, _ in p["points"]] == [F(k, 4) for k in range(-40, 41)], "should have a point every quarter from -10 to 10")
        need(p["window"] == {"x": [-10, 10], "y": [-10, 10]}, "wrong window")
        for t, v in p["points"]:
            try:
                got = f(mp.mpf(F(t).numerator) / F(t).denominator)
                got = None if mp.im(got) or mp.isinf(got) or mp.isnan(got) else got
            except (ZeroDivisionError, ValueError):
                got = None
            need((got is None) == (v is None), f"at x={t}: {got} but saved {v}")
            need(v is None or close(got, mp.mpf(v)), f"at x={t}")
        check_breaks(p, f)
    elif "question" in p:
        need(close(evaluate(p["working"], {}), mp.mpf(p["decimal"]), 8), "working and answer disagree")
        for name, c in p["constants"].items():
            need((c["value"], c["unit"]) == CONSTANTS[name], f"constant {name}")
            number = c["value"].split("e")[0]
            need(number in p["working"], f"{name} is not used")
        numbers = re.findall(r"\d+(?:\.\d+)?", p["question"])
        if topic == "vectors":
            check_vectors(p)
        else:
            need(all(n in p["working"] for n in numbers if n not in ("2", "10")), "a number went missing")
            need(UNITS.get(p["formula"]) == p["unit"], "wrong formula or unit")
    elif p["answer"] == "none":
        e = read(p["latex"])
        f = numeric(e.args[0], [e.args[1]])
        need(not close(f(mp.mpf("1e-12")), f(mp.mpf("-1e-12"))), "the limit does exist")
    else:
        want = saved(p["decimal"])
        if not mp.isinf(want):
            need(close(evaluate(p["answer"], {}), want), "answer and decimal disagree")
        need(close(brute(read(p["latex"])), want, 8), f"numbers give {brute(read(p['latex']))}")


def unpack(record):
    """The arguments judge() takes: rule, first line, second line, and anything else the step was given."""
    step = record["step"]
    first, *others = (q["latex"] for q in step["from"])
    after = step["to"]["latex"]
    if record["rule"] in CONTINUES:
        need(after.startswith("="), "the second line should start with =")
        after = after[1:]
    return record["rule"], first, after, others + ([record["note"]] if "note" in record else [])


def truth_with(record, line):
    rule, first, _, others = unpack(record)
    return judge(rule, first, line.removeprefix("=") if rule in CONTINUES else line, others)


def check_proof(step, proof):
    """The saved numbers must make every earlier line true and the new line false."""
    point = {k: read(v) for k, v in proof["values"].items()}
    need(proof_of(step, point) == proof, "the lines do not come to what the proof says")
    point = {symbol(k): v for k, v in point.items()}
    for q in step["from"] + step.get("earlier", []):
        if "=" in q["latex"] or "<" in q["latex"] or ">" in q["latex"] or r"\le " in q["latex"] or r"\ge " in q["latex"]:
            need(holds(read_line(q["latex"]), point), f"{q['latex']} is false for these numbers")
    if step["to"]["latex"].startswith("="):
        a, b = (sp.N(read(v), 25) for v in proof["to"][0])
        need(abs(a - b) > 1e-12, "both sides are equal")
    else:
        need(holds(read_line(step["to"]["latex"]), point) is False, "the new line is true for these numbers")


def check_row_note(s):
    """Does the row operation that the writer noted, on the first matrix."""
    first, second = read(s["step"]["from"][0]["latex"]), read(s["step"]["to"]["latex"])
    done = first.copy()
    swap = re.fullmatch(r"R_\{?(\d)\}?\\leftrightarrow R_\{?(\d)\}?", s["note"])
    if swap:
        done.row_swap(*(int(k) - 1 for k in swap.groups()))
    else:
        target, change = s["note"].split(r"\to ")
        rows = {symbol(f"R_{k + 1}"): first.row(k) for k in range(first.rows)}
        change = sp.expand(read(change))
        done[int(re.search(r"\d", target).group()) - 1, :] = sum(
            (change.coeff(name) * row for name, row in rows.items()), sp.zeros(1, first.cols))
    need((done == second) == (s["verdict"] == "holds"), "the note does not match the matrices")
    if "fix" in s:
        need(done == read(s["fix"]), "the fix is not what the note says")


# What else each kind of trap must save. Without it, some of these really would be slips.
TRAP_FIELDS = {
    "split-cases": {"beside", "tempting"}, "split-product": {"beside", "tempting"},
    "dropped-extra-root": {"earlier", "tempting"}, "dropped-negative-length": {"earlier", "tempting"},
    "looked-up-value": {"higher_on_the_page", "tempting"}, "real-root-only": set(), "rounded": set(),
    "note-beside-work": set(), **dict.fromkeys(("intercept", "inverse-function", "expression-to-equation", "carried-on",
                                                "new-letter", "put-a-number-in"), {"tempting"}),
}


def check_trap(topic, before, after, s):
    """Whether the new line is the kind of correct work its topic names."""
    x, y = symbol("x"), symbol("y")
    if topic in ("expression-to-equation", "note-beside-work"):
        if topic == "note-beside-work":
            read_line(before)
            read(after)
        else:
            read(before)
            need(after == f"{before}=0", "not the same expression set to 0")
    elif topic == "put-a-number-in":
        gap = read(before) - read(after.removeprefix("="))
        need(after.startswith("=") and any(v.is_rational for v in sp.solve(gap, x)), "no number put in gives this")
    elif topic == "looked-up-value":
        point = {}
        for line in s["higher_on_the_page"]:
            name, value = line.split("=")
            point[symbol(name)] = read(value)
        need(sp.expand(read(before).subs(point) - read(after.removeprefix("="))) == 0, "the value higher up gives something else")
    elif topic == "rounded":
        value, shown = before.removeprefix("x="), after.removeprefix(r"x\approx ")
        places = len(shown.split(".")[1])
        need(abs(F(str(read(value))) - F(shown)) <= F(1, 2 * 10**places), "rounded wrongly")
    elif topic == "real-root-only":
        need(judge("follows", before, after) is None and judge("follows", after, before) is None, "not the real root")
    else:
        _, left, right = read_line(before)[0][0]
        if topic == "carried-on":
            gap = sp.expand(left - read(after.removeprefix("=")))
            need(after.startswith("=") and gap.is_number and gap != 0, "not the left side with its number moved away")
            return
        _, new_left, new_right = read_line(after)[0][0]
        if topic == "intercept":
            need(new_right == 0 and new_left in (x, right), "neither x nor y is set to 0")
        elif topic == "inverse-function":
            need(left == y and new_left == x and sp.expand(new_right - right.subs(x, y)) == 0, "x and y are not swapped")
        elif topic == "new-letter":
            need(new_left.is_Symbol and new_left not in (left - right).free_symbols, "the letter is not new")


def check_quiet(s):
    """Correct work that looks wrong. The false proof must look convincing."""
    step = s["step"]
    has = {k for k in ("beside", "earlier") if step.get(k)} | {k for k in ("tempting", "higher_on_the_page") if s.get(k)}
    need(has == TRAP_FIELDS[s["topic"]], f"has {sorted(has)}, should have {sorted(TRAP_FIELDS[s['topic']])}")
    check_trap(s["topic"], step["from"][0]["latex"], step["to"]["latex"], s)
    if "beside" in step:  # with its neighbours, the new line must cover every solution
        whole = r"\lor ".join([step["to"]["latex"]] + [q["latex"] for q in step["beside"]])
        need(judge("follows", step["from"][0]["latex"], whole) is None, "the cases leave a solution out")
    if "earlier" in step:
        for point in solutions(read_line(step["from"][0]["latex"])):
            if all(holds(read_line(q["latex"]), point) for q in step["earlier"]):
                need(holds(read_line(step["to"]["latex"]), point), "it drops a real solution")
    if "tempting" in s:
        check_proof({k: v for k, v in step.items() if k != "earlier"}, {k: v for k, v in s["tempting"].items() if k != "earlier"})


MISS_REASONS = {"slip-without-equals": "expansion", "wrong-after-putting-in": "arithmetic", "wrong-intercept": "moved-term"}


def check_miss(s):
    """A slip the checker may miss is still a slip, once the writer's number is put in."""
    step, put_in = s["step"], {symbol(k): read(v) for k, v in s["put_in"].items()}
    before = step["from"][0]["latex"]
    def right(after):
        if "=" in before:
            points = [p | put_in for p in solutions([[(sp.Eq, l.subs(put_in), r.subs(put_in)) for _, l, r in read_line(before)[0]]])]
            return all(holds(read_line(after), p) for p in points)
        return sp.expand(read(before).subs(put_in) - read(after.removeprefix("="))) == 0

    need(s["reason"] == MISS_REASONS[s["topic"]], "the reason does not fit")
    need(right(s["fix"]) and not right(step["to"]["latex"]), "the slip is right, or the fix is wrong")


VERSIONS = {name: version for name, version, *_ in SETS} | {"half-written": 17, "misread": 19, "new-problem": 17}


def check_label(s):
    """The fields every step has, whatever it is about."""
    want = TOPICS[s["topic"]] if "habit" in s else VERSIONS.get(s["id"].rsplit("-", 1)[0], 16)
    need(s["version"] == want, "wrong version")
    if "step" in s:
        need(s["verdict"] in ("holds", "slip", "unsure"), "no such verdict")
        step = s["step"]
        ids = [q["line"] for part in ("from", "earlier", "beside") for q in step.get(part, [])] + [step["to"]["line"]]
        need(len(set(ids)) == len(ids) and all(str(uuid.UUID(i)) == i for i in ids), "line ids must be different UUIDs")


def looks_like(s, after):
    """What a checker that sees only the text would say."""
    after = after.removeprefix("=") if s["rule"] in CONTINUES else after
    return verdict({"rule": s["rule"], "before": s["step"]["from"][0]["latex"]}, after)


def check_step(s):
    check_label(s)
    texts = json.dumps({k: v for k, v in s.items() if k != "id"})
    need(texts.isascii(), "LaTeX must be plain ASCII")
    topic = s["topic"]
    if "habit" in s:
        prove(s)
    elif topic == "new-problem":
        need(s["expect"] == "no-step" and len(s["lines"]) == 2, "wrong label")
        for line in s["lines"]:
            read_line(line)
        need(s["looks_like"] == verdict({"rule": "follows", "before": s["lines"][0]}, s["lines"][1]) != "correct", "wrong looks_like")
    elif topic == "half-written":
        need(s["verdict"] == "unsure" and truth_with(s, s["finished"]) is None, "the full line is not correct")
        after = s["step"]["to"]["latex"]
        need(s["finished"].startswith(after) and s["finished"] != after, "not the start of the line")
        need(s["looks_like"] == looks_like(s, after), "wrong looks_like")
    elif topic == "misread":
        need(s["verdict"] == "unsure" and truth_with(s, s["written"]) is None, "the written line is not correct")
        (i, end), k = s["symbol"]["at"], s["symbol"]
        need(s["written"][i:end] == k["written"], "wrong symbol")
        need(s["written"][:i] + k["read_as"] + s["written"][end:] == s["step"]["to"]["latex"], "wrong reading")
        need(s["expect"] == "ask" and k["written"] in [o["latex"] for o in k["others"]], "nothing to ask about")
        need(s["looks_like"] == looks_like(s, s["step"]["to"]["latex"]) != "correct", "wrong looks_like")
    elif "rule" not in s:
        need(s["verdict"] == ("slip" if "must_catch" in s else "unsure"), "wrong label")
        (check_miss if "must_catch" in s else check_quiet)(s)
    else:
        proof = judge(*unpack(s))
        if "note" in s:
            check_row_note(s)
        if s["verdict"] == "holds":
            need(proof is None, f"called correct, but {proof}")
            rule, before, after, _ = unpack(s)
            gains = rule == "follows" and not reversible(before, after)
            need(s.get("adds_solutions", False) == gains, "adds_solutions is wrong")
            return
        need(s["verdict"] == "slip" and proof, "called a slip, but no proof")
        need(s["mistake"] in REASONS and s["reason"] == REASONS[s["mistake"]], "the reason does not fit the mistake")
        # This one slips in the first line, so there is no right second line.
        need(("fix" in s) == (s["mistake"] != "added-different-units"), "a fix is missing, or can't be one")
        if "proof" in s:
            check_proof(s["step"], s["proof"])
        else:
            need(proof == s["evidence"], f"the evidence is now {proof}")
        if "fix" in s:
            need(truth_with(s, s["fix"]) is None, "the fix is wrong")
            need(s["fix"].removeprefix("=") != s["step"]["from"][0]["latex"], "the fix only repeats the first line")


def check_record(line):
    record = json.loads(line)
    try:
        (check_problem if "ask" in record else check_step)(record)
    except Exception as e:  # report every bad record, whatever went wrong with it
        return f"{record['id']}: {type(e).__name__}: {e}"
    return None


def check_file(path):
    """Problems with the file as a whole."""
    name = f"{path.parent.name}/{path.stem}"
    records = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    bad = []
    if len({r["id"] for r in records}) != len(records):
        bad.append(f"{name}: repeated id")
    asked = [str([q["latex"] for q in r["step"]["from"]] + [r["step"]["to"]["latex"]]) if "step" in r
             else str(r.get("lines") or r.get("latex") or r["question"]) for r in records]
    if len(set(asked)) != len(asked):
        bad.append(f"{name}: repeated entry")
    if name in EXPECTED:
        want = EXPECTED[name]
        have = len(records) if isinstance(want, int) else tuple(
            sum(r["verdict"] == e for r in records) for e in ("holds", "slip"))
        if have != want:
            bad.append(f"{name}: has {have} entries, should have {want}")
    return bad


def main():
    paths = [pathlib.Path(p).resolve() for p in sys.argv[1:]] or [ROOT / f"{n}.jsonl" for n in EXPECTED]
    bad = []
    with ProcessPoolExecutor() as pool:
        for path in paths:
            lines = path.read_text(encoding="utf-8").splitlines()
            found = check_file(path) + [b for b in pool.map(check_record, lines, chunksize=8) if b]
            print(f"{path.parent.name}/{path.stem}: {len(lines)} checked, {len(found)} wrong", flush=True)
            bad += found
    print("\n".join(bad[:60]))
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
