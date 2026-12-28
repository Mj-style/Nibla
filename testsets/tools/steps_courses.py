"""Derivative, integral, matrix, ODE and unit steps. Same shape as steps_algebra.py.

A step may end with a fifth item: what the reader was told, such as ["u=x^2"].
"""
from fractions import Fraction as F

from steps_algebra import nz
from writing import augmented, num, over, poly, power, terms, times

D = r"\frac{d}{dx}"


def d(body):
    return rf"{D}\left[{body}\right]"


# Version 33: derivatives

def d_poly(r):
    c = [nz(r), nz(r), nz(r)]
    n = r.randint(2, 5)
    f = terms((c[0], power("x", n)), (c[1], "x"), (c[2], ""))
    return "same-value", d(f), terms((c[0] * n, power("x", n - 1)), (c[1], "")), [
        ("power-not-lowered", terms((c[0] * n, power("x", n)), (c[1], ""))),
        ("kept-the-constant", terms((c[0] * n, power("x", n - 1)), (c[1], ""), (c[2], ""))),
        ("flipped-sign", terms((c[0] * n, power("x", n - 1)), (-c[1], "")))]


def d_function(r):
    a, b, n, m = nz(r), nz(r), r.randint(5, 8), r.randint(2, 4)
    f = terms((a, power("x", n)), (b, power("x", m)))
    return "derivative-of", f"f(x)={f}", f"f'(x)={terms((a * n, power('x', n - 1)), (b * m, power('x', m - 1)))}", [
        ("power-not-lowered", f"f'(x)={terms((a * n, power('x', n)), (b * m, power('x', m - 1)))}")]


def d_second(r):
    a, n = nz(r), r.randint(3, 7)
    b = nz(r)
    f = terms((a, power("x", n)), (b, "x^2"))
    return "derivative-of", f"y={f}", f"y''={terms((a * n * (n - 1), power('x', n - 2)), (2 * b, ''))}", [
        ("power-not-lowered", f"y''={terms((a * n * (n - 1), power('x', n - 1)), (2 * b, ''))}")]


def d_product(r):
    n, k = r.randint(1, 4), nz(r, 1, 5)
    kx = times(k, "x")
    name, inner, sign, other = r.choice([
        ("sin", rf"\sin({kx})", 1, rf"\cos({kx})"), ("cos", rf"\cos({kx})", -1, rf"\sin({kx})"),
        ("exp", f"e^{{{kx}}}", 1, f"e^{{{kx}}}")])
    a = times(n, power("x", n - 1)) if n > 1 else ""
    def out(second):
        return f"{a}{inner}{'+' if second > 0 else '-'}{times(abs(second), power('x', n))}{other}"
    wrong = [("flipped-sign", out(-sign * k)),
             ("product-of-derivatives", f"{'-' if sign < 0 else ''}{times(n * k, power('x', n - 1))}{other}")]
    if k > 1:
        wrong.append(("missed-chain-rule", out(sign)))
    return "same-value", d(power("x", n) + inner), out(sign * k), wrong


def d_quotient(r):
    a, b = nz(r, 1, 6), nz(r)
    bottom = f"({poly([1, b])})^2"
    good = over(f"{a}({poly([1, b])})-{times(a, 'x')}", bottom)
    return "same-value", d(over(times(a, "x"), poly([1, b]))), good, [
        ("flipped-sign", over(f"{a}({poly([1, b])})+{times(a, 'x')}", bottom)),
        ("quotient-of-derivatives", str(a))]


def d_chain_power(r):
    a, b, n, m = nz(r, 1, 6), nz(r), r.randint(2, 6), r.randint(2, 3)
    inside = terms((a, power("x", m)), (b, ""))
    return "same-value", d(f"({inside})^{n}"), \
        f"{n}{power(f'({inside})', n - 1)}\\cdot {times(a * m, power('x', m - 1))}", [
            ("missed-chain-rule", f"{n}{power(f'({inside})', n - 1)}")]


def d_chain_trig(r):
    a, m = nz(r, 1, 6), r.randint(2, 4)
    inside, slope = times(a, power("x", m)), times(a * m, power("x", m - 1))
    f, good, bad = r.choice([(r"\sin", r"\cos", r"-1\cdot \cos"), (r"\tan", r"\sec^2", r"-1\cdot \sec^2")])
    return "same-value", d(f"{f}({inside})"), f"{slope}{good}({inside})", [
        ("missed-chain-rule", f"{good}({inside})"), ("flipped-sign", f"-{slope}{good}({inside})")]


def d_cos(r):
    a, k = nz(r, 1, 9), nz(r, 1, 9)
    kx = times(k, "x")
    return "same-value", d(rf"{times(a, '')if a > 1 else ''}\cos({kx})"), rf"-{times(a * k, '') if a * k > 1 else ''}\sin({kx})", [
        ("flipped-sign", rf"{times(a * k, '') if a * k > 1 else ''}\sin({kx})")]


def d_exp(r):
    a, k, b = nz(r, 1, 9), nz(r, -6, 6, skip=(1,)), nz(r)
    e = f"e^{{{poly([k, b])}}}"
    return "same-value", d(times(a, e)), times(a * k, e), [
        ("missed-chain-rule", times(a, e)), ("treated-as-a-power", times(a * k, f"e^{{{poly([k, b - 1])}}}"))]


def d_log(r):
    a, b = nz(r, 1, 6), nz(r)
    inside = terms((a, "x^2"), (abs(b), ""))
    return "same-value", d(rf"\ln({inside})"), over(times(2 * a, "x"), inside), [
        ("missed-chain-rule", over(1, inside))]


def d_root(r):
    a, b = nz(r, 1, 9), nz(r)
    inside = poly([a, b])
    return "same-value", d(rf"\sqrt{{{inside}}}"), over(a, rf"2\sqrt{{{inside}}}"), [
        ("missed-chain-rule", over(1, rf"2\sqrt{{{inside}}}")) if a > 1 else ("lost-the-half", over(1, rf"\sqrt{{{inside}}}"))]


def d_negative_power(r):
    a, n = nz(r), r.randint(1, 5)
    return "same-value", d(times(a, f"x^{{{-n}}}")), times(-a * n, f"x^{{{-n - 1}}}"), [
        ("power-raised", times(-a * n, f"x^{{{-n + 1}}}")), ("flipped-sign", times(a * n, f"x^{{{-n - 1}}}"))]


def d_inverse(r):
    a = nz(r, 1, 9)
    ax = times(a, "x")
    sq = times(a * a, "x^2")
    return "same-value", d(rf"\arctan({ax})"), over(a, f"1+{sq}"), [
        ("flipped-sign", over(a, f"1-{sq}")), ("power-missed-the-number", over(a, f"1+{times(a, 'x^2')}")) if a > 1 else ("lost-the-square", over(1, "1+x"))]


def d_tidy(r):
    """Tidying up after differentiating."""
    n, k = r.randint(2, 5), nz(r, 2, 6)
    e = f"e^{{{k}x}}"
    return "same-value", f"{times(n, power('x', n - 1))}{e}+{times(k, power('x', n))}{e}", \
        f"{power('x', n - 1)}{e}({poly([k, n])})", [("flipped-sign", f"{power('x', n - 1)}{e}({poly([-k, n])})"),
                                                   ("swapped-numbers", f"{power('x', n - 1)}{e}({poly([n, k])})")]


# Version 34: integrals

def i(body, v="x"):
    return rf"\int {body}\,d{v}"


def i_power(r):
    a, n = nz(r), r.randint(1, 7)
    k = F(a, n + 1)
    x = power("x", n + 1)
    return "antiderivative", i(times(a, power("x", n))), f"{times(k, x)}+C", [
        ("missing-constant", times(k, x)), ("forgot-to-divide", f"{times(a, x)}+C"),
        ("flipped-sign", f"{times(-k, x)}+C")]


def i_poly(r):
    a, b, c = nz(r), nz(r), nz(r)
    good = terms((F(a, 3), "x^3"), (F(b, 2), "x^2"), (c, "x"))
    return "antiderivative", i(f"({poly([a, b, c])})"), f"{good}+C", [
        ("missing-constant", good),
        ("flipped-sign", f"{terms((F(a, 3), 'x^3'), (-F(b, 2), 'x^2'), (c, 'x'))}+C"),
        ("differentiated-instead", f"{poly([2 * a, b])}+C")]


def i_split(r):
    a, b, n = nz(r), nz(r), r.randint(2, 5)
    f, g = times(a, power("x", n)), rf"{abs(b) if abs(b) > 1 else ''}\sin x"
    sign, other = ("+", "-") if b > 0 else ("-", "+")
    return "antiderivative", i(f"({f}{sign}{g})"), f"{i(f)}{sign}{i(g)}", [("flipped-sign", f"{i(f)}{other}{i(g)}")]


def i_trig(r):
    a, k = nz(r, 1, 9), nz(r, 1, 9)
    kx = times(k, "x")
    f, g, sign = r.choice([(r"\sin", r"\cos", -1), (r"\cos", r"\sin", 1)])
    c = F(a, k) * sign
    body = f"{g}({kx})"
    wrong = [("flipped-sign", f"{times(-c, body)}+C"), ("missing-constant", times(c, body))]
    if k > 1:
        wrong.append(("multiplied-instead-of-divided", f"{times(a * k * sign, body)}+C"))
    return "antiderivative", i(times(a, f"{f}({kx})")), f"{times(c, body)}+C", wrong


def i_exp(r):
    a, k = nz(r), nz(r, skip=(1, -1))
    e = f"e^{{{k}x}}"
    return "antiderivative", i(times(a, e)), f"{times(F(a, k), e)}+C", [
        ("multiplied-instead-of-divided", f"{times(a * k, e)}+C"), ("missing-constant", times(F(a, k), e))]


def i_log(r):
    a, b = nz(r), nz(r)
    body = rf"\ln|{poly([1, b])}|"
    return "antiderivative", i(over(a, poly([1, b]))), f"{times(a, body)}+C", [
        ("flipped-sign", f"{times(-a, body)}+C"), ("missing-constant", times(a, body)),
        ("differentiated-instead", f"{over(-a, f'({poly([1, b])})^2')}+C")]


def i_constants_differ(r):
    """Correct: the two answers differ by a number, which + C absorbs."""
    a, b = nz(r, 1, 5), nz(r)
    return "antiderivative", f"{over(f'({poly([a, b])})^2', 2)}+C", f"{terms((F(a * a, 2), 'x^2'), (a * b, 'x'))}+C", [
        ("flipped-sign", f"{terms((F(a * a, 2), 'x^2'), (-a * b, 'x'))}+C")]


def i_substitute(r):
    n, k = r.randint(2, 4), nz(r, 1, 6)
    u = terms((1, power("x", n)), (nz(r), ""))
    f = r.choice([rf"\cos({u})", f"e^{{{u}}}", f"({u})^{r.randint(2, 6)}"])
    g = f.replace(f"({u})", "(u)").replace(f"{{{u}}}", "{u}").replace("(u)^", "u^").replace("(u)", " u")
    before = i(f"{times(k * n, power('x', n - 1))}{f}")
    return "antiderivative", before, i(times(k, g), "u"), [
        ("missed-du", i(times(k * n, g), "u"))], [f"u={u}"]


def i_substitute_back(r):
    n, a = r.randint(2, 6), nz(r)
    m = r.randint(2, 3)
    u = terms((1, power("x", m)), (a, ""))
    return "antiderivative", i(power("u", n), "u"), rf"\frac{{1}}{{{n + 1}}}({u})^{n + 1}+C", [
        ("missing-constant", rf"\frac{{1}}{{{n + 1}}}({u})^{n + 1}"),
        ("forgot-to-divide", f"({u})^{n + 1}+C")], [f"u={u}"]


def i_parts(r):
    a, k = nz(r, 1, 7), nz(r, 1, 6)
    kx = times(k, "x")
    ax = times(a, "x")
    f, g, s = r.choice([(rf"\cos({kx})", rf"\sin({kx})", 1), (f"e^{{{kx}}}", f"e^{{{kx}}}", 1)])
    first = f"{times(F(a, k), 'x')}{g}"
    rest = i(times(F(a, k), g))
    return "antiderivative", i(ax + f), f"{first}-{rest}", [("flipped-sign", f"{first}+{rest}")]


def i_parts_finish(r):
    a, k = nz(r, 1, 7), nz(r, 1, 6)
    e = f"e^{{{times(k, 'x')}}}"
    first = f"{times(F(a, k), 'x')}{e}"
    c = F(a, k * k)
    before = f"{first}-{i(times(F(a, k), e))}"
    return "antiderivative", before, f"{first}-{times(c, e)}+C", [
        ("flipped-sign", f"{first}+{times(c, e)}+C"), ("missing-constant", f"{first}-{times(c, e)}")]


def i_definite(r):
    n, b = r.randint(1, 4), nz(r, 2, 4)
    a = r.randint(-2, b - 1)
    c = nz(r, 1, 6)
    good = F(c * (b ** (n + 1) - a ** (n + 1)), n + 1)
    wrong = [("flipped-sign", num(-good))]
    if a:
        wrong.append(("added-the-limits", num(F(c * (b ** (n + 1) + a ** (n + 1)), n + 1))))
    return "same-value", rf"\int_{{{a}}}^{{{b}}} {times(c, power('x', n))}\,dx", num(good), wrong


def i_definite_substitute(r):
    b, n, m = nz(r, 1, 3), r.randint(2, 5), 2
    good = rf"\int_0^{{{b ** m}}} u^{n}\,du"
    k = nz(r)
    low, high = k, b ** m + k
    before = rf"\int_0^{{{b}}} 2x({terms((1, 'x^2'), (k, ''))})^{n}\,dx"
    return "same-value", before, rf"\int_{{{low}}}^{{{high}}} u^{n}\,du", [("kept-the-old-limits", rf"\int_0^{{{b}}} u^{n}\,du")]


def i_partial_fractions(r):
    a, b = nz(r), nz(r)
    if a == b:
        b += 1 if b != -1 else 2
    pa, pb = poly([1, -a]), poly([1, -b])
    k = F(1, a - b)
    def out(sign):
        return f"{times(k, over(1, pa))}{'+' if -k * sign > 0 else '-'}{times(abs(k), over(1, pb))}"
    return "same-value", over(1, f"({pa})({pb})"), out(1), [("flipped-sign", out(-1))]


# Version 35: row operations, always on augmented matrices

def row_step(r, size):
    while True:
        a = [[r.randint(-5, 5) for _ in range(size)] for _ in range(size)]
        x = [nz(r, -4, 4) for _ in range(size)]
        rows = [row + [sum(p * q for p, q in zip(row, x))] for row in a]
        if all(any(row[:-1]) for row in rows) and all(row[k] for k, row in enumerate(rows)):
            return rows


def m_add(r):
    size = r.choice([2, 3, 3])
    rows = row_step(r, size)
    s, t = r.sample(range(size), 2)
    k = nz(r, -5, 5)
    done = [row[:] for row in rows]
    done[t] = [p + k * q for p, q in zip(rows[t], rows[s])]
    def but(col, v):
        bad = [row[:] for row in done]
        bad[t][col] = v
        return augmented(bad)
    col = r.randrange(size + 1)
    return "row-equivalent", augmented(rows), augmented(done), [
        ("flipped-sign", but(col, rows[t][col] - k * rows[s][col])),
        ("missed-last-column", but(size, rows[t][size])),
        ("wrong-arithmetic", but(col, done[t][col] + r.choice([-1, 1])))], [
            rf"R_{t + 1}\to R_{t + 1}{'+' if k > 0 else '-'}{times(abs(k), f'R_{s + 1}')}"]


def m_scale(r):
    size = r.choice([2, 3])
    rows = row_step(r, size)
    t, k = r.randrange(size), nz(r, -6, 6, skip=(1,))
    before = [row[:] for row in rows]
    before[t] = [k * v for v in rows[t]]
    bad = [row[:] for row in rows]
    bad[t][size] = before[t][size]
    return "row-equivalent", augmented(before), augmented(rows), [("missed-last-column", augmented(bad))], [
        rf"R_{t + 1}\to {num(F(1, k))}R_{t + 1}"]


def m_swap(r):
    rows = row_step(r, 3)
    s, t = sorted(r.sample(range(3), 2))
    done = [row[:] for row in rows]
    done[s], done[t] = done[t], done[s]
    bad = [row[:] for row in done]
    bad[s][3], bad[t][3] = bad[t][3], bad[s][3]
    return "row-equivalent", augmented(rows), augmented(done), [("missed-last-column", augmented(bad))], [
        rf"R_{s + 1}\leftrightarrow R_{t + 1}"]


# Version 36: ODEs

def rhs(k, n):
    return times(k, power("x", n) + "y")


def o_separate(r):
    k, n = nz(r), r.randint(1, 4)
    fx = times(k, power("x", n))
    return "ode", r.choice(["y'", r"\frac{dy}{dx}"]) + f"={rhs(k, n)}", rf"\frac{{dy}}{{y}}={fx}\,dx", [
        ("separated-wrongly", rf"y\,dy={fx}\,dx")]


def o_integrate(r):
    k, n = nz(r), r.randint(1, 4)
    fx = times(k, power("x", n))
    good = times(F(k, n + 1), power("x", n + 1))
    return "ode", rf"\frac{{dy}}{{y}}={fx}\,dx", rf"\ln|y|={good}+C", [
        ("missing-constant", rf"\ln|y|={good}"), ("forgot-to-divide", rf"\ln|y|={times(k, power('x', n + 1))}+C")]


def o_exponentiate(r):
    k, n = nz(r), r.randint(1, 4)
    good = times(F(k, n + 1), power("x", n + 1))
    return "ode", rf"\ln|y|={good}+C", f"y=Ce^{{{good}}}", [
        ("constant-in-the-wrong-place", f"y=e^{{{good}}}+C"), ("missing-constant", f"y=e^{{{good}}}")]


def o_integrating_factor(r):
    a, b = nz(r), nz(r)
    k = nz(r, skip=(a, -a))
    left = f"y'{'+' if a > 0 else '-'}{times(abs(a), 'y')}"
    f = f"e^{{{times(a, 'x')}}}"
    return "ode", f"{left}={times(b, f'e^{{{times(k, "x")}}}')}", \
        rf"\frac{{d}}{{dx}}\left[{f}y\right]={times(b, f'e^{{{times(a + k, "x")}}}')}", [
            ("multiplied-one-side", rf"\frac{{d}}{{dx}}\left[{f}y\right]={times(b, f'e^{{{times(k, "x")}}}')}"),
            ("flipped-sign", rf"\frac{{d}}{{dx}}\left[e^{{{times(-a, 'x')}}}y\right]={times(b, f'e^{{{times(k - a, "x")}}}')}")]


def o_integrate_both(r):
    a, m, b = nz(r), nz(r), nz(r)
    f = f"e^{{{times(a, 'x')}}}y"
    g = f"e^{{{times(m, 'x')}}}"
    return "ode", rf"\frac{{d}}{{dx}}\left[{f}\right]={times(b, g)}", f"{f}={times(F(b, m), g)}+C", [
        ("missing-constant", f"{f}={times(F(b, m), g)}"),
        ("flipped-sign", f"{f}={times(-F(b, m), g)}+C")]


def o_isolate(r):
    a, m, b = nz(r), nz(r), nz(r)
    if a == m:
        m += 1 if m != -1 else 2
    f, back = f"e^{{{times(a, 'x')}}}y", f"e^{{{times(-a, 'x')}}}"
    good = times(b, f"e^{{{times(m - a, 'x')}}}")
    return "ode", f"{f}={times(b, f'e^{{{times(m, "x")}}}')}+C", f"y={good}+C{back}", [
        ("constant-in-the-wrong-place", f"y={good}+C")]


def two_roots(r):
    p, q = nz(r, -6, 6), nz(r, -6, 6)
    while q in (p, -p):
        q = nz(r, -6, 6)
    return p, q


def second(p, q):
    return terms((1, "y''"), (-(p + q), "y'"), (p * q, "y")) + "=0"


def o_characteristic(r):
    p, q = two_roots(r)
    return "characteristic", second(p, q), poly([1, -(p + q), p * q], "r") + "=0", [
        ("flipped-sign", poly([1, p + q, p * q], "r") + "=0")]


def o_two_exponentials(r):
    p, q = two_roots(r)
    def out(a, b):
        return f"y=C_1e^{{{times(a, 'x')}}}+C_2e^{{{times(b, 'x')}}}"
    return "ode", second(p, q), out(p, q), [
        ("flipped-sign", out(-p, -q)), ("missing-constant", f"y=C_1e^{{{times(p, 'x')}}}")]


def o_repeated(r):
    p = nz(r)
    e = f"e^{{{times(p, 'x')}}}"
    return "ode", second(p, p), f"y=C_1{e}+C_2x{e}", [("repeated-root", f"y=C_1{e}+C_2{e}")]


def o_complex(r):
    a, w = r.randint(-4, 4), nz(r, 1, 6)
    e = f"e^{{{times(a, 'x')}}}" if a else ""
    wx = times(w, "x")
    before = terms((1, "y''"), (-2 * a, "y'"), (a * a + w * w, "y")) + "=0"
    good = rf"y={e}(C_1\cos({wx})+C_2\sin({wx}))"
    return "ode", before, good, [("wrong-kind-of-solution", f"y=C_1e^{{{times(w + a, 'x')}}}+C_2e^{{{times(a - w, 'x')}}}")
                                 if abs(a) != w else ("wrong-kind-of-solution", f"y=C_1e^{{{times(2 * w, 'x')}}}+C_2")]


def o_start(r):
    k, y0 = nz(r), nz(r)
    e = f"e^{{{times(k, 'x')}}}"
    return "ode", f"y=C{e}", f"y={times(y0, e)}", [("wrong-constant", f"y={times(y0 + 1 if y0 != -1 else 2, e)}")], [f"y(0)={y0}"]


# Version 37: units

def unit(v, u):
    return rf"{v}\,\text{{{u}}}"


def u_same(r):
    big, small, k = r.choice([("m", "cm", 100), ("km", "m", 1000), ("min", "s", 60), ("h", "min", 60), ("kg", "g", 1000)])
    a, b = nz(r, 1, 30), nz(r, 1, 90)
    good = unit(a * k + b, small)
    return "units", f"{unit(a, big)}+{unit(b, small)}", good, [("ignored-units", unit(a + b, small))]


def u_add(r):
    """Adding meters to seconds is wrong before anything is worked out, so this slip changes the first line."""
    one, other = r.sample(["m", "s", "kg", "A", "K", "N", "J", "W"], 2)
    a, b = nz(r, 1, 40), nz(r, 1, 40)
    good = unit(a + b, one)
    return "units", f"{unit(a, one)}+{unit(b, one)}", good, [
        ("added-different-units", good, f"{unit(a, one)}+{unit(b, other)}")]


def u_product(r):
    a, b = nz(r, 2, 30), nz(r, 2, 30)
    one, two, out = r.choice([
        ("N", "m", r"\text{J}"), ("V", "A", r"\text{W}"), ("W", "s", r"\text{J}"), ("A", "s", r"\text{C}")])
    return "units", rf"{unit(a, one)}\cdot {unit(b, two)}", rf"{a * b}\,{out}", [
        ("wrong-unit", rf"{a * b}\,\text{{N}}"), ("added-instead", rf"{unit(a, one)}+{unit(b, two)}")]


def u_quotient(r):
    b = nz(r, 2, 12)
    a = b * nz(r, 2, 20)
    top, bottom, good, bad = r.choice([
        ("m", "s", r"\frac{\text{m}}{\text{s}}", r"\text{m}\,\text{s}"),
        ("J", "s", r"\text{W}", r"\text{J}"), ("N", "kg", r"\frac{\text{m}}{\text{s}^2}", r"\frac{\text{m}}{\text{s}}")])
    return "units", over(unit(a, top), unit(b, bottom)), rf"{a // b}\,{good}", [("wrong-unit", rf"{a // b}\,{bad}")]


def u_speed(r):
    v = 18 * nz(r, 1, 12)
    return "units", rf"{v}\,\frac{{\text{{km}}}}{{\text{{h}}}}", rf"{v * 5 // 18}\,\frac{{\text{{m}}}}{{\text{{s}}}}", [
        ("converted-the-wrong-way", rf"{num(F(v * 18, 5))}\,\frac{{\text{{m}}}}{{\text{{s}}}}")]


DERIVATIVES = [d_poly, d_function, d_second, d_product, d_quotient, d_chain_power, d_chain_trig, d_cos, d_exp, d_log,
               d_root, d_negative_power, d_inverse, d_tidy]
INTEGRALS = [i_power, i_poly, i_split, i_trig, i_exp, i_log, i_constants_differ, i_substitute, i_substitute_back,
             i_parts, i_parts_finish, i_definite, i_definite_substitute, i_partial_fractions]
MATRICES = [m_add, m_add, m_add, m_scale, m_swap]
ODES = [o_separate, o_integrate, o_exponentiate, o_integrating_factor, o_integrate_both, o_isolate, o_characteristic,
        o_two_exponentials, o_repeated, o_complex, o_start]
UNITS = [u_same, u_add, u_add, u_product, u_quotient, u_speed]
