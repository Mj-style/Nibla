"""Reads the LaTeX used in the test sets into SymPy.

The generators only write text. The checks read that text back with this file, so
an answer key is checked against what a test will really see, not against what the
generator meant to write.

It covers only the LaTeX in these sets. Anything else raises ReadError.
"""
import re

import sympy as sp

TOKEN = re.compile(r"\\[a-zA-Z]+|\\[,;!:|{}\\ ]|\d+(?:\.\d+)?|[a-zA-Z]|[{}()\[\]^_=<>+\-*/|!,'&.]")
SPACES = {r"\,", r"\;", r"\!", r"\:", r"\ ", r"\left", r"\right", r"\quad", r"\displaystyle"}
GREEK = {r"\theta", r"\lambda", r"\mu", r"\alpha", r"\beta", r"\omega", r"\phi", r"\rho", r"\varepsilon"}
FUNCTIONS = {
    r"\sin": sp.sin, r"\cos": sp.cos, r"\tan": sp.tan, r"\sec": sp.sec, r"\csc": sp.csc, r"\cot": sp.cot,
    r"\arcsin": sp.asin, r"\arccos": sp.acos, r"\arctan": sp.atan, r"\ln": sp.log, r"\exp": sp.exp,
    r"\sinh": sp.sinh, r"\cosh": sp.cosh,
}
RELATIONS = {"=": sp.Eq, "<": sp.Lt, ">": sp.Gt, r"\le": sp.Le, r"\ge": sp.Ge}
STOPS = {"+", "-", ")", "]", "}", "=", "<", ">", r"\le", r"\ge", "&", r"\\", ",", r"\pm", r"\lor", r"\end", r"\to", r"\}"}

UNITS = {}
for _name, _factor, _base in [
    ("m", 1, "m"), ("cm", "1/100", "m"), ("mm", "1/1000", "m"), ("km", 1000, "m"),
    ("s", 1, "s"), ("ms", "1/1000", "s"), ("min", 60, "s"), ("h", 3600, "s"),
    ("kg", 1, "kg"), ("g", "1/1000", "kg"), ("A", 1, "A"), ("K", 1, "K"),
    ("N", 1, "kg*m/s**2"), ("J", 1, "kg*m**2/s**2"), ("kJ", 1000, "kg*m**2/s**2"),
    ("W", 1, "kg*m**2/s**3"), ("Pa", 1, "kg/(m*s**2)"), ("C", 1, "A*s"),
    ("V", 1, "kg*m**2/(A*s**3)"), ("Hz", 1, "1/s"),
]:
    _bases = {n: sp.Symbol("unit_" + n, positive=True) for n in ("m", "s", "kg", "A", "K")}
    UNITS[_name] = sp.Rational(_factor) * sp.sympify(_base, locals=_bases)


class ReadError(ValueError):
    pass


def symbol(name):
    return sp.Symbol(name, real=True)


class Reader:
    def __init__(self, latex, pm=1, depends=()):
        if TOKEN.sub("", latex).strip():
            raise ReadError(f"unknown characters in {latex!r}")
        self.latex = latex
        self.toks = [t for t in TOKEN.findall(latex) if t not in SPACES]
        self.i = 0
        self.pm = pm
        self.depends = depends  # letters that are functions of x, as y is in an ODE
        self.bars = 0
        self.integrals = 0

    def peek(self, k=0):
        return self.toks[self.i + k] if self.i + k < len(self.toks) else None

    def take(self, want=None):
        t = self.peek()
        if t is None or (want is not None and t != want):
            raise ReadError(f"expected {want or 'more'}, found {t!r} in {self.latex!r}")
        self.i += 1
        return t

    def ahead(self, *toks):
        return self.toks[self.i:self.i + len(toks)] == list(toks)

    # sums, products, powers

    def expr(self):
        sign = self.sign()
        total = sign * self.term()
        while self.peek() in ("+", "-", r"\pm"):
            sign = self.sign()
            total = total + sign * self.term()
        return total

    def sign(self):
        sign = 1
        while self.peek() in ("+", "-", r"\pm"):
            t = self.take()
            sign *= {"+": 1, "-": -1, r"\pm": self.pm}[t]
        return sign

    def term_ends(self):
        t = self.peek()
        if t is None or t in STOPS or (t == "|" and self.bars):
            return True
        return bool(self.integrals and t == "d" and re.fullmatch(r"[a-zA-Z]|\\[a-z]+", self.peek(1) or ""))

    def term(self):
        value = self.power()
        while not self.term_ends():
            if self.peek() in ("*", r"\cdot", r"\times"):
                self.take()
                value = value * self.sign() * self.power()
            elif self.peek() in ("/", r"\div"):
                self.take()
                value = value / self.power()
            else:
                value = value * self.power()
        return value

    def power(self):
        base = self.atom()
        while self.peek() == "!":
            self.take()
            base = sp.factorial(base)
        if self.peek() == "^":
            self.take()
            if self.peek() == "T":
                self.take()
                return base.T
            return base ** self.script()
        return base

    def script(self):
        """What follows ^ or _, with or without braces."""
        if self.peek() == "{":
            return self.group()
        t = self.take()
        if t == r"\infty":
            return sp.oo
        if t == "-":
            return -self.script()
        if t[0].isdigit():
            self.i -= 1
            self.toks[self.i:self.i + 1] = list(t)  # x^23 means x^2 times 3
            return sp.Integer(self.take())
        self.i -= 1
        return self.atom()

    def group(self, open_="{", close="}"):
        self.take(open_)
        bars, self.bars = self.bars, 0
        integrals, self.integrals = self.integrals, 0
        value = self.expr()
        self.bars, self.integrals = bars, integrals
        self.take(close)
        return value

    # single pieces

    def atom(self):
        t = self.peek()
        if t is None:
            raise ReadError(f"{self.latex!r} stops early")
        if t[0].isdigit():
            return sp.Rational(self.take())
        if t in ("(", "["):
            return self.group(t, {"(": ")", "[": "]"}[t])
        if t == "{":
            return self.group()
        if t == "|":
            self.take()
            self.bars += 1
            value = self.expr()
            self.bars -= 1
            self.take("|")
            return sp.Abs(value)
        if t == r"\frac":
            return self.fraction()
        if t == r"\sqrt":
            self.take()
            n = self.group("[", "]") if self.peek() == "[" else 2
            return sp.real_root(self.group(), n) if n != 2 else sp.sqrt(self.group())
        if t in FUNCTIONS:
            return self.function()
        if t == r"\int":
            return self.integral()
        if t == r"\lim":
            return self.limit()
        if t == r"\sum":
            return self.sum()
        if t == r"\begin":
            return self.matrix()
        if t == r"\det":
            self.take()
            return self.atom().det()
        if t == r"\nabla":
            self.take()
            f = self.atom()
            names = [n for n in "xyz" if symbol(n) in f.free_symbols or n in "xy"]
            return sp.Matrix([f.diff(symbol(n)) for n in names])
        if t in (r"\text", r"\mathrm"):
            self.take()
            self.take("{")
            name = ""
            while self.peek() != "}":
                name += self.take()
            self.take()
            if name not in UNITS:
                raise ReadError(f"unknown unit {name!r}")
            return UNITS[name]
        if t == r"\pi":
            self.take()
            return sp.pi
        if t == r"\infty":
            self.take()
            return sp.oo
        if t in GREEK:
            return symbol(self.take()[1:])
        if t.isalpha():
            return self.letter()
        raise ReadError(f"did not expect {t!r} in {self.latex!r}")

    def letter(self):
        name = self.take()
        if name == "e":
            return sp.E
        if name == "d" and re.fullmatch(r"[a-z]", self.peek() or ""):
            return symbol("d" + self.take())
        if self.peek() == "_":
            self.take()
            braces = self.peek() == "{"
            if braces:
                self.take()
            name += "_" + self.take()
            if braces:
                self.take("}")
        while self.peek() == "'":
            name += self.take()
        if name.rstrip("'") in ("f", "g") and self.peek() == "(":
            self.take()
            name += "(" + self.take() + ")"
            self.take(")")
        elif name.rstrip("'") == "y" and self.depends and self.ahead("(", "x", ")"):
            self.i += 3  # y(x) is the same unknown as y
        return symbol(name)

    def derivative_variables(self):
        """The 'dx dy' or 'dx^2' under a derivative sign, up to the closing brace."""
        names = []
        while self.peek() != "}":
            if self.take() not in ("d", r"\partial"):
                raise ReadError(f"odd derivative in {self.latex!r}")
            name = self.take()
            times = 1
            if self.peek() == "^":
                self.take()
                times = int(self.script())
            names += [name] * times
        self.take("}")
        return names

    def fraction(self):
        self.take(r"\frac")
        for d in ("d", r"\partial"):
            for order in ([], ["^", "2"], ["^", "{", "2", "}"]):
                if self.ahead("{", d, *order, "}", "{", d):
                    self.i += 4 + len(order) - 1
                    self.take("{")
                    names = self.derivative_variables()
                    value = self.atom()
                    for name in names:
                        value = self.differentiate(value, name)
                    return value
        if self.ahead("{", "d", "y", "}", "{", "d", "x", "}"):
            self.i += 8
            return symbol("y'")
        if self.ahead("{", "d", "^", "2", "y", "}", "{", "d", "x", "^", "2", "}"):
            self.i += 12
            return symbol("y''")
        if self.peek() == "{":
            return self.group() / self.group()
        digits = self.take()
        if len(digits) == 2 and digits.isdigit():
            return sp.Rational(int(digits[0]), int(digits[1]))
        raise ReadError(f"odd fraction in {self.latex!r}")

    def differentiate(self, value, name):
        out = sp.diff(value, symbol(name))
        if self.depends and name == "x":
            for d in self.depends:
                for k in range(3):
                    out += sp.diff(value, symbol(d + "'" * k)) * symbol(d + "'" * (k + 1))
        return out

    def function(self):
        fn = FUNCTIONS[self.take()]
        power = None
        if self.peek() == "^":
            self.take()
            power = self.script()
        if self.peek() in ("(", "[", "|", "{", r"\frac", r"\sqrt"):
            arg = self.atom()
        else:  # sin 2x means sin(2x), but sin x e^x means sin(x) times e^x
            arg = self.power()
            while (not self.term_ends() and self.peek() != "e" and re.fullmatch(r"[a-zA-Z]", self.peek())
                   or self.peek() in GREEK | {r"\pi"}):
                arg = arg * self.power()
        value = fn(arg)
        return value if power is None else value ** power

    def bounds(self):
        self.take("_")
        low = self.script()
        self.take("^")
        return low, self.script()

    def integral(self):
        self.take(r"\int")
        limits = self.bounds() if self.peek() == "_" else ()
        bars, self.bars = self.bars, 0
        self.integrals += 1
        body = sp.Integer(1) if self.peek() == "d" else self.expr()
        self.integrals -= 1
        self.bars = bars
        self.take("d")
        name = self.take().lstrip("\\")
        return sp.Integral(body, (symbol(name), *limits) if limits else symbol(name))

    def limit(self):
        self.take(r"\lim")
        self.take("_")
        self.take("{")
        name = self.take()
        self.take(r"\to")
        point = self.sign() * self.atom()
        side = "+-"
        if self.peek() == "^":
            self.take()
            side = self.take()
        self.take("}")
        return sp.Limit(self.term(), symbol(name), point, side)

    def sum(self):
        self.take(r"\sum")
        self.take("_")
        self.take("{")
        n = symbol(self.take())
        self.take("=")
        low = self.expr()
        self.take("}")
        self.take("^")
        high = self.script()
        return sp.Sum(self.term(), (n, low, high))

    def matrix(self):
        self.take(r"\begin")
        self.take("{")
        kind = ""
        while self.peek() != "}":
            kind += self.take()
        self.take()
        if kind not in ("pmatrix", "bmatrix", "vmatrix", "array"):
            raise ReadError(f"unknown block {kind!r}")
        if kind == "array":
            self.take("{")
            while self.take() != "}":
                pass
        rows = [[]]
        while True:
            rows[-1].append(self.expr())
            t = self.take()
            if t == r"\\":
                rows.append([])
            elif t == r"\end":
                break
            elif t != "&":
                raise ReadError(f"odd matrix in {self.latex!r}")
        self.take("{")
        while self.take() != "}":
            pass
        m = sp.Matrix(rows)
        return m.det() if kind == "vmatrix" else m


def read(latex, **options):
    """One expression."""
    r = Reader(latex, **options)
    try:
        value = r.expr()
    except (TypeError, AttributeError) as e:
        raise ReadError(f"{latex!r}: {e}") from e
    if r.peek() is not None:
        raise ReadError(f"left over {r.peek()!r} in {latex!r}")
    return value


def split_top(text, separator):
    """Split on a separator that is not inside brackets."""
    parts, depth, start, i = [], 0, 0, 0
    while i < len(text):
        if text[i] in "{([":
            depth += 1
        elif text[i] in "})]":
            depth -= 1
        elif depth == 0 and text.startswith(separator, i):
            parts.append(text[start:i])
            i += len(separator)
            start = i
            continue
        i += 1
    return parts + [text[start:]]


def read_relation(latex, **options):
    """'a=b' as (sp.Eq, a, b)."""
    r = Reader(latex, **options)
    left = r.expr()
    op = r.peek()
    if op not in RELATIONS:
        raise ReadError(f"no relation in {latex!r}")
    r.take()
    right = r.expr()
    if r.peek() is not None:
        raise ReadError(f"left over {r.peek()!r} in {latex!r}")
    return RELATIONS[op], left, right


def read_line(latex, **options):
    """A line of equations: a list of alternatives ("or"), each a list of relations ("and")."""
    out = []
    for part in split_top(latex, r"\lor"):
        cases = re.fullmatch(r"\\begin\{cases\}(.*)\\end\{cases\}", part.strip())
        pieces = cases.group(1).split(r"\\") if cases else split_top(part, r",\ ")
        for pm in (1, -1) if r"\pm" in part else (1,):
            out.append([read_relation(p, pm=pm, **options) for p in pieces])
    return out
