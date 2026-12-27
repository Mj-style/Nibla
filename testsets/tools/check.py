"""Checks every saved set. Usage: python tools/check.py [FILE ...]

Steps are judged again from the saved text. Problems are tested without SymPy's
algebra where possible: integrals by adding up slices, derivatives from nearby
points, and solutions by putting them back into the equations.
"""
import json
import pathlib
import re
import sys
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction as F

import mpmath as mp
import sympy as sp

from make_steps import CONTINUES, proof_of
from physics import CONSTANTS
from prover import judge
from reader import read, read_line, symbol

ROOT = pathlib.Path(__file__).parent.parent
EXPECTED = {
    "steps/algebra-signs": (500, 300), "steps/algebra-equations": (500, 300), "steps/derivatives": (300, 200),
    "steps/integrals": (300, 200), "steps/row-operations": (300, 200), "steps/odes": (200, 150), "steps/units": (60, 60),
    "steps/stay-quiet": 600, "steps/may-miss": 60, "problems/arithmetic-and-systems": 100, "problems/matrices": 100,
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


def check_eigen(p):
    m = read(p["latex"])
    total = 0
    for pair in p["eigen"]:
        value = sp.sympify(pair["value"])
        total += pair["multiplicity"]
        vectors = [sp.Matrix([sp.sympify(v) for v in vec]) for vec in pair["vectors"]]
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
    y = read(p["answer"].removeprefix("y="))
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
        for t, v in p["points"]:
            try:
                got = f(mp.mpf(F(t).numerator) / F(t).denominator)
                got = None if mp.im(got) or mp.isinf(got) or mp.isnan(got) else got
            except (ZeroDivisionError, ValueError):
                got = None
            need((got is None) == (v is None), f"at x={t}: {got} but saved {v}")
            need(v is None or close(got, mp.mpf(v)), f"at x={t}")
    elif "question" in p:
        need(close(evaluate(p["working"], {}), mp.mpf(p["decimal"]), 8), "working and answer disagree")
        for name, c in p["constants"].items():
            need((c["value"], c["unit"]) == CONSTANTS[name], f"constant {name}")
            number = c["value"].split("e")[0]
            need(number in p["working"], f"{name} is not used")
        numbers = re.findall(r"\d+(?:\.\d+)?", p["question"])
        need(topic == "vectors" or all(n in p["working"] for n in numbers if n not in ("2", "10")), "a number went missing")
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


def check_step(s):
    texts = json.dumps({k: v for k, v in s.items() if k != "id"})
    need(texts.isascii(), "LaTeX must be plain ASCII")
    topic = s["topic"]
    if topic == "new-problem":
        need(s["expect"] == "no-step" and len(s["lines"]) == 2, "wrong label")
    elif topic == "half-written":
        need(s["verdict"] == "unsure" and truth_with(s, s["finished"]) is None, "the full line is not correct")
        after = s["step"]["to"]["latex"]
        need(s["finished"].startswith(after) and s["finished"] != after, "not the start of the line")
    elif topic == "misread":
        need(s["verdict"] == "unsure" and truth_with(s, s["written"]) is None, "the written line is not correct")
        (i, end), k = s["symbol"]["at"], s["symbol"]
        need(s["written"][i:end] == k["written"], "wrong symbol")
        need(s["written"][:i] + k["read_as"] + s["written"][end:] == s["step"]["to"]["latex"], "wrong reading")
    elif "rule" not in s:
        need(s["verdict"] == ("slip" if "must_catch" in s else "unsure"), "wrong label")
    else:
        proof = judge(*unpack(s))
        if s["verdict"] == "holds":
            need(proof is None, f"called correct, but {proof}")
            return
        need(proof, "called a slip, but no proof")
        if "proof" in s:
            need(proof_of(s["step"], proof["at"]) == s["proof"], "the proof has changed")
        else:
            need(proof == s["evidence"], f"the evidence is now {proof}")
        if "fix" in s:
            need(truth_with(s, s["fix"]) is None, "the fix is wrong")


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
