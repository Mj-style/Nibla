import pytest
from prover import Undecided, judge

CORRECT = [
    ("same-value", "2(x+3)", "2x+6", []),
    ("same-value", r"\sqrt{x^2}", "|x|", []),
    ("same-value", r"\frac{x^2-9}{x-3}", "x+3", []),
    ("same-value", r"\ln x+\ln y", r"\ln(xy)", []),
    ("follows", "2x+6=14", "2x=8", []),
    ("follows", "2x=8", "8=2x", []),
    ("follows", "x^2=9", r"x=\pm 3", []),
    ("follows", "x^2=9", r"x=3\lor x=-3", []),
    ("follows", r"\sqrt{x}=x-2", "x=(x-2)^2", []),
    ("follows", "-2x<6", "x>-3", []),
    ("follows", "V=IR", r"R=\frac{V}{I}", []),
    ("follows", r"\begin{cases}x+y=5\\x-y=1\end{cases}", "2x=6", []),
    ("antiderivative", r"\int 2x\cos(x^2)\,dx", r"\int \cos u\,du", ["u=x^2"]),
    ("antiderivative", r"\int 2x\,dx", "x^2+C", []),
    ("derivative-of", "f(x)=x^3", "f'(x)=3x^2", []),
    ("row-equivalent", r"\left[\begin{array}{cc|c}1&1&5\\2&1&8\end{array}\right]",
     r"\left[\begin{array}{cc|c}1&1&5\\0&-1&-2\end{array}\right]", []),
    ("ode", "y'=2xy", r"\frac{dy}{y}=2x\,dx", []),
    ("ode", r"\frac{dy}{y}=2x\,dx", r"\ln|y|=x^2+C", []),
    ("ode", r"\ln|y|=x^2+C", "y=Ce^{x^2}", []),
    ("ode", "y'+2y=e^{x}", r"\frac{d}{dx}\left[e^{2x}y\right]=e^{3x}", []),
    ("ode", "y''-3y'+2y=0", "y=C_1e^{x}+C_2e^{2x}", []),
    ("characteristic", "y''-3y'+2y=0", "r^2-3r+2=0", []),
    ("units", r"3\,\text{m}+20\,\text{cm}", r"3.2\,\text{m}", []),
]
SLIPS = [
    ("same-value", "-(x-3)", "-x-3", []),
    ("same-value", "(x+3)^2", "x^2+9", []),
    ("same-value", r"\sqrt{x^2}", "x", []),
    ("follows", "2x+6=14", "2x=20", []),
    ("follows", "x^2=9", "x=3", []),
    ("follows", "x^2=5x", "x=5", []),
    ("follows", "-2x<6", "x<-3", []),
    ("antiderivative", r"\int 2x\,dx", "x^2", []),
    ("antiderivative", r"\int \sin x\,dx", r"\cos x+C", []),
    ("derivative-of", "f(x)=x^3", "f'(x)=3x^3", []),
    ("row-equivalent", r"\left[\begin{array}{cc|c}1&1&5\\2&1&8\end{array}\right]",
     r"\left[\begin{array}{cc|c}1&1&5\\0&-1&2\end{array}\right]", []),
    ("ode", r"\ln|y|=x^2+C", "y=e^{x^2}+C", []),
    ("ode", r"\frac{dy}{y}=2x\,dx", r"\ln|y|=x^2", []),
    ("ode", "y''-3y'+2y=0", "y=C_1e^{x}+C_2e^{-2x}", []),
    ("ode", "y''-3y'+2y=0", "y=C_1e^{x}", []),
    ("characteristic", "y''-3y'+2y=0", "r^2+3r+2=0", []),
    ("units", r"3\,\text{m}+2\,\text{s}", r"5\,\text{m}", []),
]


@pytest.mark.parametrize("step", CORRECT)
def test_correct_steps_have_no_proof_against_them(step):
    assert judge(*step) is None


@pytest.mark.parametrize("step", SLIPS)
def test_every_slip_comes_with_a_proof(step):
    assert judge(*step)


def test_a_step_with_no_usable_numbers_is_left_undecided():
    with pytest.raises(Undecided):
        judge("follows", "x^2=-4", "x=2", [])
    with pytest.raises(Undecided):
        judge("follows", "2x=4", "y=1", [])
