"""Proves the steps in steps/student-habits.jsonl with SymPy. It shares only the LaTeX reader with the other sets.

Every step must be proven, or it raises Unproven. A step that is only right by convention has a
`why`, and one of these:

- `meant`: which of the MEANT habits to read the second line with. The reading is always worked out
  from the line itself.
- `when`: what the writer takes for granted, such as v>0 for a speed.
- `constant`: what each new constant stands for, written with the old one.
- `rule` "definition": a new letter is given a meaning, so there is nothing to prove.

`put_in` is the number put in for a letter, as in f(2)= after f(x)=. The new line has to start with
f(2)= and can't hold the letter any more.

Only the antiderivative rule may work out an integral, because only it asks for the + C.
"""
import itertools
import random
import re

import sympy as sp

from reader import TOKEN, read, split_top, symbol

RELATION = re.compile(r"=|<|>|\\leq?(?![a-zA-Z])|\\geq?(?![a-zA-Z])|\\ne(?![a-zA-Z])|\\approx(?![a-zA-Z])")
COMPARE = {"<": sp.StrictLessThan, ">": sp.StrictGreaterThan, r"\le": sp.LessThan, r"\ge": sp.GreaterThan}
X = symbol("x")
NUMBER = r"\d+(?:\.\d+)?"
CONSTANTS = {read(c) for c in ("C", "c", "C_{1}", "C_{2}")}
INTEGRAL = re.compile(r"\\int(?![a-zA-Z])")

# Other ways to write the same math, which the LaTeX reader doesn't know.
NOTATION = [
    (r"([\d.]+)\\%", r"\\frac{\1}{100}"),
    (r"\\text\{ of \}", r"\\cdot "),
    (r"(\d+)(\\frac\{\d+\}\{\d+\})", r"(\1+\2)"),
    (r"\\text\{[ ,]*or[ ,]*\}", r"\\lor "),
    (r"\(x,y\)=\((.+),(.+)\)", r"x=\1,\\ y=\2"),
    (r"\\in\((.+),\\infty\)", r">\1"),
    (r"\\text\{ \(check: \}", r",\\ "),
    (r"\\text\{ since \}.*", ""),
]

# What a line means when it is false as it stands. "running" and "coefficients" are worked out in `prove`.
MEANT = {
    # Only a number with a decimal point is a rounded one, or 1/3=0 would count.
    "rounded": (r"=(?=-?\d+\.\d+$)", r"\\approx "),
    # Only a minus that starts a number. The one in 5-2^2 subtracts.
    "bracket": (r"(^|[=(\[{+]\s*|\\cdot\s*|\\times\s*)-(\d+)\^", r"\1(-\2)^"),
    "or": (r",\\ (?:x=)?(?=-?\d+$)", r"\\lor x="),
}

# The version each kind of math is for.
TOPICS = {
    "arithmetic": 16, "expanding": 16, "factoring": 16, "fractions": 16, "powers-and-roots": 16, "putting-values-in": 20,
    "lines-and-graphs": 21, "linear-equations": 25, "quadratic-equations": 25, "inequalities": 25, "systems": 25,
    "formulas": 25, "root-and-fraction-equations": 25, "logs-and-exponentials": 25, "absolute-values": 25,
    "derivatives": 33, "integrals": 34, "odes": 36,
}

# Each habit, and where the idea for it comes from.
HABITS = {
    "steps-at-once": "General knowledge: practised students do two or three small moves in their head and write only the last.",
    "crossed-out": "General knowledge: students strike out terms or factors that cancel, then copy what is left, or don't.",
    "decimals-and-fractions": "General knowledge: calculators give decimals and problems give fractions, so both end up on one line.",
    "words-between": "General knowledge: short words such as so, let or check join the lines, and a new letter gets a meaning.",
    "odd-brackets": "General knowledge: brackets are kept around single numbers, doubled, or left off where the meaning is plain.",
    "constant-c": "Decision 7 names using C again for 2C and letting it take in a sign. The other ways are general knowledge.",
    "chained-equals": "General knowledge: students run a whole calculation along one line, or solve and simplify in one chain.",
    "side-work": "General knowledge: a small sum, a factor search or a check is written beside the work, between two lines of it.",
    "other-names": "General knowledge: the same number or result has several usual forms, and students change between them unannounced.",
    "left-unsimplified": "General knowledge: students stop early, or put numbers in and tidy up later.",
    "one-jump": "General knowledge: a familiar kind of problem goes straight from the first line to the solution.",
    "reordered": "General knowledge: terms, factors and sides are swapped around to a form the writer likes better.",
    "short-solutions": "Decision 7 names conditions kept in the head. Listing solutions with commas or on two lines is general knowledge.",
}


class Unproven(Exception):
    pass


def need(ok, message):
    if not ok:
        raise Unproven(message)


def plain(latex):
    """Words say nothing the math doesn't, and crossed-out math still counts."""
    for old, new in NOTATION:
        latex = re.sub(old, new, latex)
    latex = re.sub(r"\\text\{[^}]*\}", "", latex)
    return re.sub(r"(?<![\d.])\.(\d)", r"0.\1", latex.replace(r"\cancel{", "{")).strip()


def relations(text):
    """a=b=c as [(=, a, b), (=, b, c)]. A side that isn't there is None. No relation gives [(None, None, a)]."""
    signs = [{r"\leq": r"\le", r"\geq": r"\ge"}.get(s, s) for s in RELATION.findall(text)]
    sides = [read(s) if s.strip() else None for s in RELATION.split(text)]
    return list(zip(signs, sides, sides[1:])) if signs else [(None, None, sides[0])]


def written(latex):
    """The alternatives in a line, each a list of the pieces of text that must all be true."""
    out = []
    for part in split_top(plain(latex), r"\lor"):
        for sign in ("+", "-") if r"\pm" in part else ("",):
            one = part.replace(r"\pm", sign)
            cases = re.fullmatch(r"\s*\\begin\{cases\}(.*)\\end\{cases\}\s*", one)
            out.append(cases.group(1).split(r"\\") if cases else split_top(one, r",\ "))
    return out


def lines(latex):
    """The alternatives in a line, each a list of relations that must all be true."""
    return [[r for piece in option for r in relations(piece)] for option in written(latex)]


def one_chain(latex):
    """For a line that must be one expression or one a=b=c, with nothing listed after it or offered instead."""
    options = written(latex)
    need(len(options) == 1 and len(options[0]) == 1, "more than one statement on the line")


def one_statement_above(latex):
    """For a line that is carried on from. If it says two things, carrying on from one of them loses the other."""
    one_chain(latex)
    # x=4 and x=2 with only a space or a word between reads as x=4x=2, so the later sides must agree.
    [[chain]] = written(latex)
    links = relations(chain)
    for sign, _, _ in links:
        need(sign in (None, "="), "the line above says less, more or not equal, so it can't be carried on")
    for _, a, b in links[1:]:
        equal(a, b)


def check_decimals(latex):
    """Every number after an approximately sign is the value before it, rounded."""
    for option in written(latex):
        for piece in option:
            for (sign, a, b), text in zip(relations(piece), RELATION.split(piece)[1:]):
                if sign == r"\approx":
                    need(a is not None, "nothing before the approximately sign")
                    rounded(a, b, text)


def letters_of(options):
    return set().union(*(sp.sympify(e).free_symbols for o in options for _, a, b in o for e in (a, b) if e is not None))


def change(options, swap):
    return [[(s, *(e if e is None else sp.sympify(e).subs(swap, simultaneous=True) for e in ends)) for s, *ends in o] for o in options]


def conditions(texts):
    """Rewrites letters so that the conditions are built in: x>3 makes x into 3 plus a positive number."""
    swap = {}
    for text in texts:
        [[(sign, a, b)]] = lines(text)
        p = sp.Dummy(str(a), positive=True)
        if sign in ("<", ">"):
            swap[a] = b.subs(swap) + (p if sign == ">" else -p)
        else:
            need(sign == r"\ne" and b == 0, f"can't use the condition {text}")
            swap[a] = sp.Dummy(str(a), real=True, nonzero=True)
    return swap


def value(e, point):
    """A real number, or None."""
    v = sp.sympify(e).subs(point)
    if v.has(sp.nan, sp.zoo, sp.oo, -sp.oo):
        return None
    v = sp.N(v, 30)
    return v if v.is_real and v.is_finite else None


def signed(options):
    """The same options with every absolute value taken as plus or minus what is inside it, in every way."""
    inside_bars = sorted({a.args[0] for o in options for r in o for e in r[1:] for a in sp.sympify(e).atoms(sp.Abs, sp.sign)}, key=str)
    for signs in itertools.product((1, -1), repeat=len(inside_bars)):
        swap = {f(a): s * a if f is sp.Abs else s for s, a in zip(signs, inside_bars) for f in (sp.Abs, sp.sign)}
        yield change(options, swap)


def zero(e):
    e = sp.sympify(e).doit()
    if e.has(sp.Abs, sp.sign):
        return all(zero(o[0][1]) for (o,) in signed([[("=", e, sp.S.Zero)]]))
    return any(f(e) == 0 for f in (sp.expand, sp.simplify, sp.radsimp, lambda t: sp.simplify(sp.expand_log(t, force=False)),
                                   lambda t: sp.simplify(sp.expand(t, func=True)), sp.factor))


def points(letters, count=80):
    rng = random.Random(12)
    names = sorted(letters, key=str)
    for _ in range(count if names else 1):
        yield {s: sp.Rational(rng.randint(1, 24) if s.is_positive else rng.choice([-1, 1]) * rng.randint(1 if s.is_zero is False else 0, 24), rng.choice([1, 2, 3])) for s in names}


def equal(a, b):
    """The same everywhere, and b has a value wherever a has one."""
    a, b = sp.sympify(a), sp.sympify(b)
    if not zero(a - b):  # ln(x^3) is 3ln(x) wherever it has a value, so try letters below and above zero apart
        letters = sorted((a.free_symbols | b.free_symbols), key=str)
        for signs in itertools.product((1, -1), repeat=len(letters)):
            swap = {s: k * sp.Dummy(str(s), positive=True) for k, s in zip(signs, letters)}
            need(a.subs(swap).is_real is False or zero(a.subs(swap) - b.subs(swap)), f"{a} is not {b}")
    seen = 0
    for p in points(a.free_symbols | b.free_symbols):
        va, vb = value(a, p), value(b, p)
        if va is None:
            continue
        need(vb is not None and abs(va - vb) < 1e-15 * max(1, abs(va)), f"{a} and {b} differ at {p}")
        seen += 1
    need(seen >= (15 if a.free_symbols | b.free_symbols else 1), "too few numbers to try")


def rounded(exact, shown, text):
    """Whether `text` is `exact`, rounded to as many places as it shows."""
    digits = re.fullmatch(r"-?\d+(?:\.(\d+))?", text.strip())
    need(digits and sp.sympify(exact).is_number, f"{text} is not a decimal")
    need(abs(sp.N(exact - shown, 40)) <= sp.Rational(1, 2 * 10 ** len(digits[1] or "")), f"{exact} doesn't round to {text}")


def same_value(before, after, line, swap):
    """An expression, carried on. More lines in `before` give letters their values."""
    a = before[0][0][-1][2]
    given = {}
    for value_line in before[1:]:
        [[(sign, name, v)]] = value_line
        need(sign == "=" and name.is_Symbol, "a given value must look like a=5")
        need(name not in given, "a letter given two values")
        given[name] = v
    a = a.subs(given)
    one_chain(line)
    pieces = RELATION.split(plain(line))
    last, start = a, after[0][0][1]
    if start is not None and start != before[0][0][0][1]:
        equal(a, start)
    for k, (sign, _, b) in enumerate(after[0]):
        need(sign in (None, "=", r"\approx"), "not carried on with an equals sign")
        shown = b.subs(given)
        if sign == r"\approx":
            rounded(last.doit(), shown, pieces[k + 1])
        else:
            equal(last.subs(swap).doit(), shown.subs(swap).doit())
        last = shown


def region(options, letter):
    """The real numbers that make a line true."""
    out = sp.S.EmptySet
    for option in options:
        part = sp.S.Reals
        for sign, a, b in option:
            if not (a - b).free_symbols:
                truth = zero(a - b) if sign == "=" else bool(COMPARE[sign](a, b))
                part = part if truth else sp.S.EmptySet
            elif sign == "=":
                found = sp.solveset(a - b, letter, sp.S.Reals)
                if isinstance(found, sp.FiniteSet):  # solveset may keep a root where one side has no real value
                    found = sp.FiniteSet(*(r for r in found if None not in (value(a, {letter: r}), value(b, {letter: r}))))
                part = part & found
            else:
                part = part & sp.solveset(COMPARE[sign](a, b), letter, sp.S.Reals)
        out = out | part
    return out


def inside(a, b):
    """Whether set a lies in set b, and None if SymPy can't tell."""
    if isinstance(a, sp.FiniteSet) and isinstance(b, sp.FiniteSet):
        return all(any(zero(p - q) for q in b) for p in a)
    return a.is_subset(b)


def true_at(options, swap):
    """Whether one alternative holds identically after `swap`."""
    return all(any(all(s == "=" and zero(a - b) for s, a, b in o) for o in case) for case in signed(change(options, swap)))


def implied(before, after, swap):
    """Whether every solution of the lines in `before` makes `after` true."""
    before, after = [change(b, swap) for b in before], change(after, swap)
    letters = set().union(*map(letters_of, before))
    need(letters_of(after) <= letters, "a new letter")
    if len(letters) == 1:
        [letter] = letters
        real = symbol("t")
        area = sp.Interval.open(0, sp.oo) if letter.is_positive else sp.S.Reals
        for b in before:
            area = area & region(change(b, {letter: real}), real)
        need(area is not sp.S.EmptySet, "nothing makes the first line true")
        fits = inside(area, region(change(after, {letter: real}), real))
        need(fits is not None, "SymPy can't compare the solutions")
        return fits
    # With several letters, solve for one or more of them, whatever the others are.
    tried = False
    for combination in itertools.product(*before):
        found_one = False
        equations = [(s, a, b) for option in combination for s, a, b in option]
        need(all(s == "=" for s, _, _ in equations), "an inequality with several letters")
        gaps = [a - b for _, a, b in equations]
        for unknowns in itertools.combinations(sorted(letters, key=str), min(len(gaps), len(letters))):
            found = sp.solve(gaps, unknowns, dict=True)
            if not found or not all(all(zero(g.subs(f)) for g in gaps) for f in found):
                continue
            if not all(true_at(after, f) for f in found):
                return False
            tried = found_one = True
        need(found_one, "SymPy can't solve the first line")
    # Dividing by a letter can lose solutions when it is 0, so put numbers in for all letters but one.
    rng = random.Random(7)
    for target in sorted(letters, key=str) if len(before) == 1 and len(before[0]) == 1 and len(before[0][0]) == 1 else ():
        for _ in range(6):
            fill = {s: sp.Rational(rng.choice([1, 2, 3, 5]), rng.choice([1, 2])) if s.is_positive
                    else sp.Integer(rng.choice([-2, -1, 1, 3] if s.is_zero is False else [-2, 0, 0, 1, 3])) for s in letters - {target}}
            real = symbol("t")
            left, right = (region(change(o, {**fill, target: real}), real) for o in (before[0], after))
            if target.is_positive:
                left = left & sp.Interval.open(0, sp.oo)
            if target.is_zero is False:
                left = left - sp.FiniteSet(0)
            if inside(left, right) is False:
                return False
    return tried


def antiderivative(before, after, swap):
    """The slopes agree, and there is a constant. A second line may say what u is."""
    a, u = before[0][0][-1][2], {}
    for line in before[1:]:
        [[(_, name, v)]] = line
        u[name] = v

    def slope(e):
        total, rest = 0, sp.expand(e)
        for part in rest.atoms(sp.Integral):
            letter = part.limits[0][0]
            need(letter == X or letter in u, "an integral in another letter")
            # An integral inside a power or a function has no coefficient, and diff below would work it out.
            times = rest.coeff(part)
            need(len(part.limits[0]) == 1 and times != 0 and not times.free_symbols, "not a plain integral")
            total += times * part.function.subs(u) * (sp.diff(u[letter], X) if letter in u else 1)
            rest = sp.expand(rest - times * part)
        return total + sp.diff(rest.subs(u), X)

    need(a.has(sp.Integral), "there is no integral to work out")
    need(after[0][0][1] is None and all(sign == "=" for sign, _, _ in after[0]), "not carried on with an equals sign")
    for _, _, b in after[0]:
        need(b.has(sp.Integral) or CONSTANTS & b.free_symbols, "the + C is missing")
        for c in CONSTANTS & b.free_symbols:  # C^2 or xC can't stand for any number
            need(sp.diff(b, c).is_number, "the constant isn't just added")
        need(zero(slope(a) - slope(b)), "the slopes differ")


def derivative_of(before, after, swap):
    [[(_, name, f)]], [[(_, slope, first), *rest]] = before[0], after
    need(str(slope).replace("'", "") == str(name).replace("'", ""), "a derivative of another letter")
    need(str(slope).count("'") == str(name).count("'") + 1, "not the next derivative")
    need(all(sign == "=" for sign, _, _ in before[0][0] + after[0]), "not an equals sign")
    need(f.free_symbols <= {X}, "not a function of x")
    for g in [first] + [b for _, _, b in rest]:
        need(zero(sp.diff(f, X) - g), "a wrong derivative")


def no_odd_roots(options):
    """SymPy gives a negative number no real odd root, so solving x^(2/3)=4 finds 8 and loses -8."""
    for option in options:
        for _, *ends in option:
            for end in ends:
                for part in sp.preorder_traversal(sp.sympify(end)):
                    if part.is_Pow and part.exp.is_Rational and part.exp.q > 1 and part.exp.q % 2 == 1:
                        # A base that is never below zero, such as x^2, has the same root either way.
                        safe = not part.base.free_symbols or part.base.is_nonnegative
                        need(safe, f"can't solve with {part}, as an answer could get lost")


def always_true(after):
    """Side work must be true on its own."""
    for sign, a, b in [r for option in after for r in option]:
        if sign == "=":
            equal(a, b)
        else:
            need(bool(COMPARE[sign](a, b)), f"{a} {sign} {b} is false")


def running_on(before, text):
    """The last value of 12*2=24+1=25, if each part equals the one before it or carries on from its value."""
    parts = text.split("=")[1:]
    whole = rf"(?<![\d.]){re.escape(parts[0])}(?![\d.])"  # 2*2 isn't in 12*2
    need(re.search(whole, before), "it doesn't start with a part of the line above")
    above = set(re.findall(NUMBER, before))
    for a, b in zip(parts, parts[1:]):
        if read(a) == read(b):
            continue
        numbers, value_so_far = re.findall(NUMBER, b), str(read(a))
        need(value_so_far in numbers, f"{b} doesn't carry on from {a}")
        numbers.remove(value_so_far)
        need(set(numbers) <= above, f"{b} has a number from nowhere")
    return "=" + parts[-1]


def coefficients(line):
    """a, b and c for ax^2+bx+c=0, or m and b for y=mx+b."""
    [[(_, left, right)]] = line
    need(left == symbol("y") or right == 0, "neither y= nor =0, so the letters aren't known")
    found = sp.Poly(right if left == symbol("y") else left, X).all_coeffs()
    need(len(found) == 3 or (len(found) == 2 and left == symbol("y")), "not in a standard form")
    need(all(number.is_number for number in found), "a coefficient that isn't a number")
    return dict(zip(map(symbol, "abc" if len(found) == 3 else "mb"), found, strict=True))


def put_into(above, line, letter, number):
    """f(3)=... after f(x)=..., written back as f(x)=... so that it can be read. The 3 has to be on the page."""
    name = re.match(rf"([fg])\({re.escape(letter)}\)=", above)
    need(name, f"the line above isn't a function of {letter}")
    start = f"{name[1]}({number})="
    need(line.startswith(start), f"the line doesn't start with {start}")
    rest = line[len(start):]
    need(letter not in TOKEN.findall(plain(rest)), f"{letter} is still there after putting {number} in")
    return f"{name[1]}({letter})={rest}"


def no_integrals(step, rule):
    """Refuses a step that could work out an integral without anyone asking for the + C."""
    texts = [step["to"]["latex"]]
    # Side work stands on its own, so it may sit under an integral as long as it holds none itself.
    if rule != "side-work":
        for key in ("from", "earlier", "beside"):
            for q in step.get(key, []):
                texts.append(q["latex"])
    for text in texts:
        need(not INTEGRAL.search(text), "only the antiderivative rule may work out an integral")


def prove(s):
    """Raises Unproven unless the step is right."""
    step, rule, meant, put_in = s["step"], s["rule"], s.get("meant"), s.get("put_in", {})
    need(s["habit"] in HABITS, "no such habit")
    special = rule == "definition" or any(k in s for k in ("meant", "when", "constant"))
    need(special == ("why" in s) and s["verdict"] == ("unsure" if special else "holds"), "the label doesn't fit the proof")
    *above, line = [q["latex"] for q in step["from"]] + [step["to"]["latex"]]
    # A new letter's meaning is only named, never worked out.
    if rule not in ("antiderivative", "definition"):
        no_integrals(step, rule)
    if rule in ("same-value", "antiderivative"):
        one_statement_above(above[0])
    if meant == "running":
        line = running_on(above[0], line)
    elif meant in MEANT:
        line, count = re.subn(*MEANT[meant], line)
        need(count, "nothing to read another way")
    else:
        need(meant in (None, "coefficients"), "no such meaning")
    if put_in:
        need(len(put_in) == 1, "one letter at a time")
        [(letter, number)] = put_in.items()
        line = put_into(above[0], line, letter, number)
    before, after = [lines(t) for t in above], lines(line)
    if meant == "coefficients":
        after = change(after, coefficients(before[0]))
    for letter, values in s.get("constant", {}).items():
        values = [read(v) for v in values]
        name = symbol(letter)
        new = name in CONSTANTS or name not in set().union(*map(letters_of, before))
        need(name not in (X, symbol("y")) and new, "not a constant")
        need(all(v.free_symbols and v.free_symbols <= CONSTANTS for v in values), "a constant made from something else")
        after = [o for v in values for o in change(after, {symbol(letter): v})]
    if put_in:
        swap = {symbol(k): read(v) for k, v in put_in.items()}
        before, after = [change(b, swap) for b in before], change(after, swap)
    swap = conditions(s.get("when", []))
    earlier, beside = ([lines(q["latex"]) for q in step.get(k, [])] for k in ("earlier", "beside"))
    # Only these two rules solve an equation.
    if rule in ("follows", "rounded"):
        for options in before + earlier + beside + [after]:
            no_odd_roots(options)
    if rule == "same-value":
        same_value(before, after, line, swap)
    elif rule == "rounded":
        letter = after[0][0][1]
        need(letters_of(before[0]) == {letter}, "not the letter in the line above")
        need(all(len(o) == 1 and o[0][:2] == (r"\approx", letter) for o in after), "not one decimal for each solution")
        roots = region(before[0], letter)
        shown = [(o[0][2], RELATION.split(p)[-1]) for o, p in zip(after, split_top(plain(line), r"\lor"), strict=True)]
        need(isinstance(roots, sp.FiniteSet) and len(roots) == len(shown), "not one decimal for each solution")
        for root, (number, text) in zip(sorted(roots, key=sp.N), sorted(shown, key=lambda s: s[0])):
            rounded(root, number, text)
    elif rule == "side-work":
        always_true(after)
        need(s["about"].strip(), "side work about nothing")
        need(all(s["about"] in t for t in (" ".join(above), step["to"]["latex"])), "it isn't about the line above")
    elif rule == "definition":
        [[(sign, name, meaning)]] = after
        old = set().union(*map(letters_of, before))
        need(r"\text{let }" in step["to"]["latex"], "a meaning is only given with let")
        need(sign == "=" and name.is_Symbol and name not in old and meaning.free_symbols <= old, "not a new letter")
        need(meaning.free_symbols, "a new letter for a number")
        parts = [sp.sympify(e).replace(sp.Integral, lambda f, *_: f) for o in before[0] for _, *ends in o for e in ends if e is not None]
        need(any(e.subs(meaning, name) != e for e in parts), "its meaning isn't in the line above")
    elif rule in ("antiderivative", "derivative-of"):
        one_chain(line)
        {"antiderivative": antiderivative, "derivative-of": derivative_of}[rule](before, after, swap)
    else:
        need(rule == "follows", "no such rule")
        need("when" not in s or len(letters_of(before[0])) > 1, "with one letter, a condition must be on the page")
        need(all(sign is not None and a is not None for o in after for sign, a, _ in o), "not an equation")
        check_decimals(line)
        after = [[r for r in o if r[0] != r"\approx"] for o in after]
        need(all(after), "only a decimal, with nothing exact")
        need("adds_solutions" not in s or after[0][0][0] == "=", "an inequality must keep the same solutions")
        others = [o for b in beside for o in b]
        need(implied(before + earlier, after + others, swap), "the new line loses a solution")
        # Without this, "or y=999" passes wherever extra solutions can't be looked for below.
        for option in after:
            rest = [o for o in after if o != option]
            need(not rest or not implied(before + earlier, rest + others, swap), "an alternative that isn't needed")
        for b in [after] * bool(beside) + beside:
            need(implied([b], before[0], swap), "a case that isn't a solution")
        inequality = False
        for option in after:
            for sign, _, _ in option:
                if sign != "=":
                    inequality = True
        # With a condition or a second line, the check below is skipped, and n<4 would pass after 2n<6.
        if inequality and not beside and (earlier or len(before) > 1):
            for k, above_line in enumerate(before):
                other_lines = before[:k] + before[k + 1:]
                need(implied([after] + other_lines + earlier, above_line, swap), "the new line gains a solution")
        if "constant" not in s and not beside and not earlier and len(before) == 1:
            back = letters_of(before[0]) == letters_of(after) and implied([after], before[0], swap)
            need(back != s.get("adds_solutions", False), "adds_solutions is wrong")
