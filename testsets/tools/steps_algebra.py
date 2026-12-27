"""Algebra steps. Each function draws one step at random.

A step is (relation, before, after, slips): "after" is right, and "slips" lists the
ways a student gets that same step wrong, as (name, wrong second line). A third item
in a slip replaces the first line too.
"""
from fractions import Fraction as F
from math import comb

from writing import coprime, num, over, poly, power, terms, times

LETTERS = "xxxxytanzkmpw"


def nz(r, low=-9, high=9, skip=()):
    while True:
        n = r.randint(low, high)
        if n and n not in skip:
            return n


def var(r):
    return r.choice(LETTERS)


def tail(b):
    """A number added at the end: +3 or -3."""
    return f"{b:+d}"


# Version 16: signs and expansions

def distribute(r):
    v, a, b, c = var(r), nz(r, skip=(1, -1)), nz(r, 1, 7), nz(r)
    before = times(a, f"({poly([b, c], v)})")
    return "same-value", before, poly([a * b, a * c], v), [
        ("flipped-sign", poly([a * b, -a * c], v)), ("distributed-once", poly([a * b, c], v))]


def distribute_minus(r):
    v, b, c, k = var(r), nz(r, 1, 9), nz(r), nz(r)
    return "same-value", f"{num(k)}-({poly([b, c], v)})", terms((k, ""), (-b, v), (-c, "")), [
        ("flipped-sign", terms((k, ""), (-b, v), (c, "")))]


def distribute_and_collect(r):
    v = var(r)
    a, b, c, d = nz(r, 2, 9), nz(r), nz(r, 2, 9), nz(r)
    before = f"{a}({poly([1, b], v)})-{c}({poly([1, d], v)})"
    return "same-value", before, terms((a, v), (a * b, ""), (-c, v), (-c * d, "")), [
        ("flipped-sign", terms((a, v), (a * b, ""), (-c, v), (c * d, "")))]


def foil(r):
    v, a, b, c, d = var(r), nz(r, 1, 5), nz(r), nz(r, 1, 5), nz(r)
    before = f"({poly([a, b], v)})({poly([c, d], v)})"
    return "same-value", before, poly([a * c, a * d + b * c, b * d], v), [
        ("missing-middle-term", poly([a * c, 0, b * d], v)),
        ("flipped-sign", poly([a * c, a * d + b * c, -b * d], v)),
        ("flipped-sign", poly([a * c, a * d - b * c, b * d], v))]


def foil_uncollected(r):
    v, b, d = var(r), nz(r), nz(r)
    s = power(v, 2)
    return "same-value", f"({poly([1, b], v)})({poly([1, d], v)})", \
        terms((1, s), (d, v), (b, v), (b * d, "")), [("flipped-sign", terms((1, s), (d, v), (-b, v), (b * d, "")))]


def square(r):
    v, a, b = var(r), nz(r, 1, 6), nz(r)
    return "same-value", f"({poly([a, b], v)})^2", poly([a * a, 2 * a * b, b * b], v), [
        ("missing-middle-term", poly([a * a, 0, b * b], v)),
        ("flipped-sign", poly([a * a, -2 * a * b, b * b], v)),
        ("flipped-sign", poly([a * a, 2 * a * b, -b * b], v))]


def square_two_letters(r):
    u, w = r.sample(["x", "y", "a", "b", "t"], 2)
    a, b = nz(r, 1, 5), nz(r, -5, 5)
    def out(m, last):
        return terms((a * a, u + "^2"), (m, u + w), (last, w + "^2"))
    return "same-value", f"({terms((a, u), (b, w))})^2", out(2 * a * b, b * b), [
        ("missing-middle-term", out(0, b * b)), ("flipped-sign", out(-2 * a * b, b * b))]


def conjugates(r):
    v, a, b = var(r), nz(r, 1, 7), nz(r, 1, 9)
    return "same-value", f"({poly([a, b], v)})({poly([a, -b], v)})", poly([a * a, 0, -b * b], v), [
        ("flipped-sign", poly([a * a, 0, b * b], v))]


def cube(r):
    v, b = var(r), nz(r, -5, 5)
    return "same-value", f"({poly([1, b], v)})^3", poly([comb(3, k) * b**k for k in range(4)], v), [
        ("missing-middle-term", poly([1, 0, 0, b**3], v)),
        ("flipped-sign", poly([1, -3 * b, 3 * b * b, b**3], v))]


def by_trinomial(r):
    v, a, b, c, d = var(r), nz(r), nz(r), nz(r), nz(r, 1, 3)
    before = f"({poly([d, a], v)})({poly([1, b, c], v)})"
    good = [d, d * b + a, d * c + a * b, a * c]
    return "same-value", before, poly(good, v), [("flipped-sign", poly(good[:3] + [-a * c], v))]


def monomial_times(r):
    v, a, n, b, c = var(r), nz(r, skip=(1,)), r.randint(1, 3), nz(r, 1, 6), nz(r)
    before = times(a, power(v, n)) + f"({poly([b, c], v)})"
    def out(k, m):
        return terms((a * b, power(v, m)), (k, power(v, n)))
    return "same-value", before, out(a * c, n + 1), [("flipped-sign", out(-a * c, n + 1))]


def split_fraction(r):
    v, c = var(r), nz(r, 2, 7)
    a, b = c * nz(r, 1, 5), nz(r)
    def out(k):
        return terms((a // c, v), (k, ""))
    return "same-value", over(poly([a, b], v), c), out(F(b, c)), [("divided-one-term", out(b))]


def nested(r):
    v, a, b, c = var(r), nz(r, 2, 6), nz(r, 2, 5), nz(r)
    before = f"{a}{v}-[{b}{v}-({poly([1, c], v)})]"
    return "same-value", before, terms((a, v), (-b, v), (1, v), (c, "")), [
        ("flipped-sign", terms((a, v), (-b, v), (-1, v), (-c, "")))]


def expand_equation(r):
    v, a, b, x0 = var(r), nz(r, skip=(1,)), nz(r), nz(r)
    side = num(a * (x0 + b))
    before = f"{times(a, f'({poly([1, b], v)})')}={side}"
    return "follows", before, f"{poly([a, a * b], v)}={side}", [
        ("distributed-once", f"{poly([a, b], v)}={side}"), ("flipped-sign", f"{poly([a, -a * b], v)}={side}")]


def expand_both_sides(r):
    v, a, b, c, d = var(r), nz(r, 2, 8), nz(r), nz(r, 2, 8), nz(r)
    if a == c:
        c += 1
    before = f"-{a}({poly([1, b], v)})={c}({poly([1, d], v)})"
    right = poly([c, c * d], v)
    return "follows", before, f"{poly([-a, -a * b], v)}={right}", [
        ("flipped-sign", f"{poly([-a, a * b], v)}={right}")]


def collect(r):
    v, a, b, c, d = var(r), nz(r), nz(r), nz(r), nz(r)
    return "same-value", terms((a, v), (b, ""), (c, v), (d, "")), poly([a + c, b + d], v), [
        ("flipped-sign", poly([a - c, b + d], v))]


def negative_power(r):
    v, a, n = var(r), nz(r, 2, 6), r.choice([2, 2, 3, 4])
    good = (-a) ** n
    return "same-value", f"(-{a}{v})^{n}", times(good, power(v, n)), [("flipped-sign", times(-good, power(v, n)))]


def flip_difference(r):
    v, a, b = var(r), nz(r, 1, 9), nz(r, 1, 9)
    if a == b:
        b += 1
    return "same-value", over(f"{a}-{v}", f"{b}-{v}"), over(f"{v}-{a}", f"{v}-{b}"), [
        ("flipped-sign", "-" + over(f"{v}-{a}", f"{v}-{b}"))]


def factor_out(r):
    v, g, a, b = var(r), nz(r, 2, 9), nz(r, 1, 6), nz(r)
    if not coprime(a, b):
        b += 1 if b != -1 else 2
    return "same-value", poly([g * a, g * b], v), f"{g}({poly([a, b], v)})", [
        ("flipped-sign", f"{g}({poly([a, -b], v)})")]


def factor_trinomial(r):
    v, a, b = var(r), nz(r), nz(r)
    if a == -b:
        b += 1 if b != -1 else 2
    def out(p, q):
        return f"({poly([1, p], v)})({poly([1, q], v)})"
    return "same-value", poly([1, a + b, a * b], v), out(a, b), [("flipped-sign", out(-a, -b))]


# Version 25: equations, lost solutions, and the rest of algebra

def move_term(r):
    v, a, b, c = var(r), nz(r, skip=(1,)), nz(r, -20, 20), nz(r, -20, 20)
    return "follows", f"{poly([a, b], v)}={c}", f"{times(a, v)}={c - b}", [("moved-without-flipping", f"{times(a, v)}={c + b}")]


def move_variable(r):
    v, a, b, c = var(r), nz(r), nz(r, -20, 20), nz(r)
    if a == c:
        a += 1 if a != -1 else 2
    if a + c == 0:
        a *= 2
    return "follows", f"{times(a, v)}={poly([c, b], v)}", f"{times(a - c, v)}={b}", [
        ("moved-without-flipping", f"{times(a + c, v)}={b}")]


def move_unsimplified(r):
    v, a, b, c, d = var(r), nz(r, 2, 9), nz(r), nz(r, 2, 9), nz(r)
    if a == c:
        a += 1
    return "follows", f"{poly([a, b], v)}={poly([c, d], v)}", f"{terms((a, v), (-c, v))}={terms((d, ''), (-b, ''))}", [
        ("moved-without-flipping", f"{terms((a, v), (-c, v))}={terms((d, ''), (b, ''))}"),
        ("moved-without-flipping", f"{terms((a, v), (c, v))}={terms((d, ''), (-b, ''))}")]


def divide(r):
    v, a, b = var(r), nz(r, skip=(1, -1)), nz(r, -40, 40)
    return "follows", f"{times(a, v)}={b}", f"{v}={num(F(b, a))}", [
        ("flipped-sign", f"{v}={num(F(-b, a))}"), ("subtracted-instead-of-dividing", f"{v}={b - a}")]


def multiply_out(r):
    v, a, b, c = var(r), nz(r, 2, 9), nz(r), nz(r)
    return "follows", f"{over(v, a)}{tail(b)}={c}", f"{terms((1, v), (a * b, ''))}={a * c}", [
        ("multiplied-one-term", f"{terms((1, v), (b, ''))}={a * c}")]


def negate(r):
    v, b, c = var(r), nz(r), nz(r)
    return "follows", f"-{v}{tail(b)}={c}", f"{terms((1, v), (-b, ''))}={-c}", [
        ("flipped-sign", f"{terms((1, v), (-b, ''))}={c}")]


def swap_sides(r):
    v, a, b, c = var(r), nz(r), nz(r), nz(r, -20, 20)
    return "follows", f"{c}={poly([a, b], v)}", f"{poly([a, b], v)}={c}", [("flipped-sign", f"{poly([a, -b], v)}={c}")]


def square_root(r):
    v, a = var(r), nz(r, 1, 15)
    return "follows", f"{v}^2={a * a}", f"{v}=\\pm {a}", [("lost-solution", f"{v}={a}")]


def square_root_shifted(r):
    v, a, b = var(r), nz(r, 1, 9), nz(r)
    return "follows", f"({poly([1, b], v)})^2={a * a}", f"{poly([1, b], v)}=\\pm {a}", [
        ("lost-solution", f"{poly([1, b], v)}={a}")]


def square_root_surd(r):
    v, a = var(r), r.choice([n for n in range(2, 60) if int(n**0.5) ** 2 != n])
    return "follows", f"{v}^2={a}", f"{v}=\\pm\\sqrt{{{a}}}", [("lost-solution", f"{v}=\\sqrt{{{a}}}")]


def divide_by_variable(r):
    v, a, k = var(r), nz(r, -12, 12), nz(r, 1, 4)
    before = f"{times(k, v + '^2')}={times(k * a, v)}"
    return "follows", before, rf"{v}=0\lor {v}={a}", [("lost-solution", f"{v}={a}")]


def zero_product(r):
    v, a, b = var(r), nz(r), nz(r)
    if a == b:
        b += 1 if b != -1 else 2
    before = f"({poly([1, -a], v)})({poly([1, -b], v)})=0"
    return "follows", before, rf"{v}={a}\lor {v}={b}", [
        ("lost-solution", f"{v}={a}"), ("flipped-sign", rf"{v}={-a}\lor {v}={-b}")]


def factor_equation(r):
    v, a, b = var(r), nz(r), nz(r)
    if a == -b:
        a += 1 if a != -1 else 2
    def out(p, q):
        return f"({poly([1, p], v)})({poly([1, q], v)})=0"
    return "follows", poly([1, a + b, a * b], v) + "=0", out(a, b), [("flipped-sign", out(-a, -b))]


def quadratic_formula(r):
    v, a, b, c = var(r), nz(r, 1, 5), nz(r), nz(r)
    if b * b - 4 * a * c <= 0:
        c = -abs(c)
    d = b * b - 4 * a * c
    return "follows", poly([a, b, c], v) + "=0", f"{v}={over(f'{-b}\\pm\\sqrt{{{d}}}', 2 * a)}", [
        ("flipped-sign", f"{v}={over(f'{b}\\pm\\sqrt{{{d}}}', 2 * a)}"),
        ("lost-solution", f"{v}={over(f'{-b}+\\sqrt{{{d}}}', 2 * a)}")]


def complete_square(r):
    v, h, k = var(r), nz(r), nz(r, 1, 30)
    # x^2+2hx = c, so (x+h)^2 = c+h^2
    c = k - h * h
    if c == 0:
        c, k = c + 1, k + 1
    return "follows", f"{poly([1, 2 * h, 0], v)}={c}", f"({poly([1, h], v)})^2={k}", [
        ("changed-one-side", f"({poly([1, h], v)})^2={c}")]


def absolute_value(r):
    v, a, b = var(r), nz(r), nz(r, 1, 12)
    return "follows", f"|{poly([1, a], v)}|={b}", rf"{v}={b - a}\lor {v}={-b - a}", [
        ("lost-solution", f"{v}={b - a}")]


def inequality(r):
    v, a, b = var(r), -nz(r, 2, 9), nz(r, -30, 30)
    op, flipped = r.choice([("<", ">"), (">", "<"), (r"\le ", r"\ge "), (r"\ge ", r"\le ")])
    x0 = num(F(b, a))
    return "follows", f"{times(a, v)}{op}{b}", f"{v}{flipped}{x0}", [("inequality-not-flipped", f"{v}{op}{x0}")]


def inequality_move(r):
    v, a, b, c = var(r), nz(r, 2, 9), nz(r), nz(r, -20, 20)
    op = r.choice(["<", ">", r"\le ", r"\ge "])
    return "follows", f"{poly([a, b], v)}{op}{c}", f"{times(a, v)}{op}{c - b}", [
        ("moved-without-flipping", f"{times(a, v)}{op}{c + b}")]


def rearrange(r):
    before, after, bad = r.choice([
        ("V=IR", r"I=\frac{V}{R}", r"I=\frac{R}{V}"),
        ("F=ma", r"a=\frac{F}{m}", "a=Fm"),
        (r"E=\frac{1}{2}mv^2", r"v^2=\frac{2E}{m}", r"v^2=\frac{E}{2m}"),
        ("v=u+at", "at=v-u", "at=v+u"),
        ("v=u+at", r"t=\frac{v-u}{a}", r"t=v-\frac{u}{a}"),
        ("v^2=u^2+2as", r"s=\frac{v^2-u^2}{2a}", r"s=\frac{v^2+u^2}{2a}"),
        ("PV=nRT", r"T=\frac{PV}{nR}", r"T=\frac{nR}{PV}"),
        (r"A=\frac{1}{2}bh", r"h=\frac{2A}{b}", r"h=\frac{A}{2b}"),
        ("p=2l+2w", r"l=\frac{p-2w}{2}", "l=p-w"),
        ("y=mx+b", r"x=\frac{y-b}{m}", r"x=\frac{y}{m}-b"),
        (r"s=ut+\frac{1}{2}at^2", r"s-ut=\frac{1}{2}at^2", r"s+ut=\frac{1}{2}at^2"),
        ("Q=mct", r"c=\frac{Q}{mt}", r"c=\frac{Qt}{m}"),
        ("ax+b=cx", "ax-cx=-b", "ax-cx=b"),
        ("a(x+b)=c", r"x=\frac{c}{a}-b", r"x=\frac{c-b}{a}"),
    ])
    return "follows", before, after, [("rearranged-wrongly", bad)]


def eliminate(r):
    a, b, c, x0, y0 = nz(r, 1, 5), nz(r, 1, 5), nz(r, 1, 5), nz(r), nz(r)
    if a == c:
        a += 1
    one = f"{terms((a, 'x'), (b, 'y'))}={a * x0 + b * y0}"
    two = f"{terms((c, 'x'), (-b, 'y'))}={c * x0 - b * y0}"
    total = (a + c) * x0
    before = rf"\begin{{cases}}{one}\\{two}\end{{cases}}"
    return "follows", before, f"{a + c}x={total}", [("subtracted-one-side", f"{times(a - c, 'x')}={total}")]


def substitute(r):
    a, b, c, x0 = nz(r, 1, 5), nz(r, 1, 5), nz(r), nz(r)
    total = a * x0 + b * (2 * x0 + c)
    before = rf"\begin{{cases}}y={poly([2, c])}\\{terms((a, 'x'), (b, 'y'))}={total}\end{{cases}}"
    def inside(k):
        return f"{times(a, 'x')}+{times(b, f'({poly([2, k])})')}={total}"
    return "follows", before, inside(c), [("flipped-sign", inside(-c))]


def clear_denominator(r):
    v, a, b, c = var(r), nz(r), nz(r, -30, 30), nz(r)
    return "follows", f"{over(b, poly([1, a], v))}={c}", f"{b}={times(c, f'({poly([1, a], v)})')}", [
        ("multiplied-one-term", f"{b}={poly([c, a], v)}")]


def square_both_sides(r):
    v, a, b = var(r), nz(r), nz(r, 2, 9)
    return "follows", rf"\sqrt{{{poly([1, a], v)}}}={b}", f"{poly([1, a], v)}={b * b}", [
        ("changed-one-side", f"{poly([1, a], v)}={b}")]


def square_both_sides_extra(r):
    """Correct, although the second line also has a solution the first one lacks."""
    v, b, x0 = var(r), nz(r, 1, 8), r.randint(1, 7)
    x0 = b + x0
    a = (x0 - b) ** 2 - x0
    return "follows", rf"\sqrt{{{poly([1, a], v)}}}={poly([1, -b], v)}", f"{poly([1, a], v)}=({poly([1, -b], v)})^2", [
        ("squared-each-term", f"{poly([1, a], v)}={poly([1, 0, -b * b], v)}")]


def take_log(r):
    v, a, b = var(r), nz(r, skip=(1,)), nz(r, 2, 40)
    return "follows", f"e^{{{times(a, v)}}}={b}", rf"{times(a, v)}=\ln {b}", [("dropped-log", f"{times(a, v)}={b}")]


def undo_log(r):
    v, a, b = var(r), nz(r), nz(r)
    return "follows", rf"\ln({poly([1, a], v)})={b}", f"{poly([1, a], v)}=e^{{{b}}}", [
        ("dropped-log", f"{poly([1, a], v)}={b}")]


def add_fractions(r):
    v, a, b = var(r), nz(r, 2, 9), nz(r, 2, 9)
    if a == b:
        b += 1
    return "same-value", f"{over(v, a)}+{over(v, b)}", over(times(a + b, v), a * b), [
        ("added-denominators", over("2" + v, a + b))]


def add_algebraic_fractions(r):
    v, a, b, c = var(r), nz(r, 1, 9), nz(r, 1, 9), nz(r)
    bottom = f"{v}({poly([1, c], v)})"
    return "same-value", f"{over(a, v)}+{over(b, poly([1, c], v))}", over(poly([a + b, a * c], v), bottom), [
        ("added-denominators", over(a + b, poly([2, c], v)))]


def cancel_factor(r):
    v, a = var(r), nz(r)
    return "same-value", over(poly([1, 0, -a * a], v), poly([1, -a], v)), poly([1, a], v), [
        ("flipped-sign", poly([1, -a], v))]


def cancel_term(r):
    v, a, b = var(r), nz(r, 2, 9), nz(r, 1, 6)
    return "same-value", over(poly([a, a * b], v), a), poly([1, b], v), [("cancelled-one-term", poly([1, a * b], v))]


def multiply_powers(r):
    v, m, n, a, b = var(r), r.randint(2, 6), r.randint(2, 6), nz(r, 1, 6), nz(r, 2, 6)
    if m * n == m + n:
        n += 1
    return "same-value", rf"{times(a, power(v, m))}\cdot {times(b, power(v, n))}", times(a * b, power(v, m + n)), [
        ("wrong-power-rule", times(a * b, power(v, m * n)))]


def power_of_power(r):
    v, a, m, n = var(r), nz(r, 2, 4), r.randint(2, 5), r.randint(2, 3)
    return "same-value", f"({a}{power(v, m)})^{n}", times(a**n, power(v, m * n)), [
        ("wrong-power-rule", times(a**n, power(v, m + n))), ("power-missed-the-number", times(a, power(v, m * n)))]


def divide_powers(r):
    v, m, n = var(r), r.randint(2, 6), r.randint(4, 9)
    n = max(n, m + 1)
    return "same-value", over(power(v, m), power(v, n)), over(1, power(v, n - m)), [
        ("wrong-power-rule", power(v, n - m))]


def simplify_root(r):
    a, b = nz(r, 2, 9), r.choice([2, 3, 5, 6, 7, 10, 11])
    return "same-value", rf"\sqrt{{{a * a * b}}}", rf"{a}\sqrt{{{b}}}", [("root-left-inside", rf"{a * a}\sqrt{{{b}}}")]


def root_of_square(r):
    v, a, b = var(r), nz(r, 1, 9), nz(r)
    inside = r.choice([f"{a * a}{v}^2" if a > 1 else f"{v}^2", f"({poly([1, b], v)})^2"])
    good = f"|{poly([1, b], v)}|" if inside.startswith("(") else times(a, f"|{v}|")
    return "same-value", rf"\sqrt{{{inside}}}", good, [("lost-absolute-value", good.replace("|", ""))]


def root_of_sum(r):
    v, a = var(r), nz(r, 1, 9)
    return "same-value", rf"(\sqrt{{{v}}}+{a})^2", rf"{v}+{2 * a}\sqrt{{{v}}}+{a * a}", [
        ("missing-middle-term", f"{v}+{a * a}")]


def rationalize(r):
    a, b = nz(r, 1, 9), r.choice([2, 3, 5, 6, 7, 10])
    return "same-value", over(a, rf"\sqrt{{{b}}}"), over(rf"{a if a > 1 else ''}\sqrt{{{b}}}", b), [
        ("changed-one-side", over(a, b))]


def log_rules(r):
    v, a, n = var(r), nz(r, 2, 9), r.randint(2, 6)
    return r.choice([
        ("same-value", rf"\ln({a}{v})", rf"\ln {a}+\ln {v}", [("wrong-log-rule", rf"\ln {a}\cdot\ln {v}")]),
        ("same-value", rf"\ln {v}+\ln({v}+{a})", rf"\ln({v}({v}+{a}))", [("wrong-log-rule", rf"\ln(2{v}+{a})")]),
        ("same-value", rf"\ln({v}+{a})-\ln {v}", rf"\ln({over(f'{v}+{a}', v)})", [("wrong-log-rule", rf"\ln {a}")]),
        ("same-value", rf"{n}\ln({v}+{a})", rf"\ln(({v}+{a})^{n})", [("wrong-log-rule", rf"\ln({n}{v}+{n * a})")]),
    ])


def number_fractions(r):
    a, b, c, d = nz(r, 1, 9), nz(r, 2, 9), nz(r, 1, 9), nz(r, 2, 9)
    op = r.choice("+-")
    good = F(a, b) + (1 if op == "+" else -1) * F(c, d)
    return "same-value", f"{over(a, b)}{op}{over(c, d)}", num(good), [
        ("added-denominators", over(a + c, b + d) if op == "+" else over(a - c, b + d)), ("flipped-sign", num(-good))]


def decimal_answer(r):
    v, a, b = var(r), r.choice([2, 4, 5, 8]), nz(r, 1, 40)
    value = F(b, a)
    text = f"{float(value):g}"
    return "follows", f"{a}{v}={b}", f"{v}={text}", [("flipped-sign", f"{v}=-{text}")]


SIGNS = [distribute, distribute_minus, distribute_and_collect, foil, foil_uncollected, square, square_two_letters,
         conjugates, cube, by_trinomial, monomial_times, split_fraction, nested, expand_equation, expand_both_sides,
         collect, negative_power, flip_difference, factor_out, factor_trinomial]
EQUATIONS = [move_term, move_variable, move_unsimplified, divide, multiply_out, negate, swap_sides, square_root,
             square_root_shifted, square_root_surd, divide_by_variable, zero_product, factor_equation,
             quadratic_formula, complete_square, absolute_value, inequality, inequality_move, rearrange, eliminate,
             substitute, clear_denominator, square_both_sides, square_both_sides_extra, take_log, undo_log,
             add_fractions, add_algebraic_fractions, cancel_factor, cancel_term, multiply_powers, power_of_power,
             divide_powers, simplify_root, root_of_square, root_of_sum, rationalize, log_rules, number_fractions,
             decimal_answer]
