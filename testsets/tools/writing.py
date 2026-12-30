"""Writes numbers and polynomials as LaTeX, the way a student would."""
import re
from fractions import Fraction as F
from math import gcd

import sympy as sp


def num(v):
    """3, -3 or \\frac{3}{4}."""
    v = F(v)
    if v.denominator == 1:
        return str(v.numerator)
    sign = "-" if v < 0 else ""
    return rf"{sign}\frac{{{abs(v.numerator)}}}{{{v.denominator}}}"


def terms(*pairs, zero="0"):
    """terms((2,'x'),(-3,'')) is 2x-3. Terms with coefficient 0 are dropped."""
    out = ""
    for c, body in pairs:
        c = F(c)
        if c == 0:
            continue
        size = "" if abs(c) == 1 and body else num(abs(c))
        out += ("-" if c < 0 else "+" if out else "") + size + body
    return out or zero


def poly(coefficients, v="x"):
    """poly([1,-3,2]) is x^2-3x+2, highest power first."""
    n = len(coefficients) - 1
    return terms(*((c, power(v, n - i)) for i, c in enumerate(coefficients)))


def power(v, n):
    return "" if n == 0 else v if n == 1 else f"{v}^{n}" if 0 < n < 10 else f"{v}^{{{n}}}"


def times(c, body):
    """A coefficient in front of a body: 1 is dropped and -1 becomes a minus sign."""
    return terms((c, body))


def over(p, q):
    return rf"\frac{{{p}}}{{{q}}}"


def coprime(a, b):
    return gcd(a, b) == 1


def matrix(rows, kind="pmatrix"):
    body = r"\\".join("&".join(num(v) for v in row) for row in rows)
    return rf"\begin{{{kind}}}{body}\end{{{kind}}}"


def augmented(rows):
    body = r"\\".join("&".join(num(v) for v in row) for row in rows)
    return rf"\left[\begin{{array}}{{{'c' * (len(rows[0]) - 1)}|c}}{body}\end{{array}}\right]"


def tidy(latex, ode=False):
    """The spelling the shared line format uses: x^{2}, \\ln(x), and y(x) in an ODE."""
    if ode and not re.search(r"\\,dx|dy\}\{y", latex):  # dy/y = 2x dx is separated, so y stays bare
        latex = re.sub(r"(?<![d\\])y'*(?![a-z('])", lambda m: m.group() + "(x)", latex)
    latex = re.sub(r"\^([A-Za-z0-9])", r"^{\1}", latex)
    latex = re.sub(r"(\\(?:int|sum))_([A-Za-z0-9])", r"\1_{\2}", latex)
    latex = re.sub(r"(\\(?:ln|sin|cos|tan)(?:\^\{\w+\})?) ([a-z0-9]+)", r"\1(\2)", latex)
    return latex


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
