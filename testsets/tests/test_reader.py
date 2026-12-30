import pytest
import sympy as sp
from reader import ReadError, read, read_line

x, y = sp.symbols("x y", real=True)


@pytest.mark.parametrize("latex, expected", [
    ("2x-3", 2 * x - 3),
    ("-3^2", -9),
    ("(-3)^2", 9),
    ("-x^2y", -(x**2) * y),
    ("2(x+3)(x-1)", 2 * (x + 3) * (x - 1)),
    (r"\frac{x+1}{2}", (x + 1) / 2),
    (r"\frac12", sp.Rational(1, 2)),
    ("0.25", sp.Rational(1, 4)),
    (r"\sqrt{x^2}", sp.Abs(x)),
    (r"\sqrt[3]{8}", 2),
    (r"|x-3|", sp.Abs(x - 3)),
    (r"\sin 2x\cos x", sp.sin(2 * x) * sp.cos(x)),
    (r"\sin^2 x", sp.sin(x) ** 2),
    (r"x\sin(x)e^{2x}", x * sp.sin(x) * sp.exp(2 * x)),
    (r"\ln|x|+C", sp.log(sp.Abs(x)) + sp.Symbol("C", real=True)),
    (r"3\cdot 4\div 2", 6),
    (r"\frac{d}{dx}\left[x^2y\right]", 2 * x * y),
    (r"\frac{\partial^2}{\partial x\partial y}\left[x^2y\right]", 2 * x),
    (r"\int_0^1\int_0^2 xy\,dy\,dx", 1),
    (r"\begin{vmatrix}1&2\\3&4\end{vmatrix}", -2),
    (r"\lim_{x\to 0}\frac{\sin x}{x}", 1),
    (r"\sum_{n=0}^{\infty}\frac{1}{2^n}", 2),
])
def test_reads_the_same_math(latex, expected):
    assert sp.simplify(read(latex).doit() - expected) == 0


def test_a_line_keeps_or_and_and_apart():
    assert len(read_line(r"x=2\lor x=3")) == 2
    assert len(read_line(r"x=\pm 3")) == 2
    assert len(read_line(r"x=2,\ y=3")) == 1
    assert len(read_line(r"\begin{cases}x+y=2\\x-y=0\end{cases}")[0]) == 2


@pytest.mark.parametrize("latex", ["2x+", "(x+1", r"\frac{1}", r"\foo x", "x)"])
def test_refuses_what_it_cannot_read(latex):
    with pytest.raises(ReadError):
        read(latex)
