"""Physics problems with worked answers, for version 38.

Each worked line is ordinary arithmetic, so check.py can redo it. Constants are the
CODATA 2022 values, written into every problem that uses them.
"""
import math

G = 9.81
CONSTANTS = {
    "g": ("9.81", "m/s^2"), "G": ("6.67430e-11", "N m^2/kg^2"), "c": ("299792458", "m/s"),
    "h": ("6.62607015e-34", "J s"), "e": ("1.602176634e-19", "C"), "k_e": ("8.9875517862e9", "N m^2/C^2"),
    "m_e": ("9.1093837139e-31", "kg"), "R": ("8.314462618", "J/(mol K)"),
}


def sci(text):
    """6.62607015e-34 as LaTeX."""
    if "e" not in text:
        return text
    a, b = text.split("e")
    return rf"{a}\cdot 10^{{{int(b)}}}"


def problem(topic, question, formula, working, value, unit, uses=()):
    return {"topic": topic, "ask": "word-problem", "question": question, "formula": formula, "working": working,
            "decimal": f"{value:.10g}", "unit": unit,
            "constants": {k: {"value": CONSTANTS[k][0], "unit": CONSTANTS[k][1]} for k in uses}}


def c(name):
    return float(CONSTANTS[name][0])


def fall_speed(r):
    h = r.randint(2, 90)
    return problem("motion", f"A ball is dropped from {h} m. How fast is it moving when it lands? Ignore air.",
                   r"v=\sqrt{2gh}", rf"\sqrt{{2\cdot 9.81\cdot {h}}}", math.sqrt(2 * G * h), "m/s", ["g"])


def fall_time(r):
    h = r.randint(2, 90)
    return problem("motion", f"How long does a stone take to fall {h} m from rest? Ignore air.",
                   r"t=\sqrt{\frac{2h}{g}}", rf"\sqrt{{\frac{{2\cdot {h}}}{{9.81}}}}", math.sqrt(2 * h / G), "s", ["g"])


def braking(r):
    v, a = r.randint(8, 40), r.randint(2, 9)
    return problem("motion", f"A car moving at {v} m/s brakes at {a} m/s^2. How far does it go before stopping?",
                   r"s=\frac{v^2}{2a}", rf"\frac{{{v}^2}}{{2\cdot {a}}}", v * v / (2 * a), "m")


def projectile_range(r):
    v, d = r.randint(5, 50), r.choice([15, 20, 30, 40, 45, 50, 60, 75])
    return problem("motion", f"A ball is kicked at {v} m/s, {d} degrees above flat ground. How far away does it land? Ignore air.",
                   r"R=\frac{v^2\sin 2\theta}{g}", rf"\frac{{{v}^2\sin(\frac{{2\cdot {d}\pi}}{{180}})}}{{9.81}}",
                   v * v * math.sin(math.radians(2 * d)) / G, "m", ["g"])


def incline(r):
    m, d = r.randint(1, 60), r.choice([10, 15, 20, 25, 30, 35, 40])
    return problem("forces", f"A {m} kg box sits on a {d} degree slope. What part of its weight pulls it down the slope?",
                   r"F=mg\sin\theta", rf"{m}\cdot 9.81\sin(\frac{{{d}\pi}}{{180}})", m * G * math.sin(math.radians(d)), "N", ["g"])


def friction(r):
    m, mu = r.randint(2, 80), r.randint(1, 8) / 10
    f = r.randint(int(mu * m * G) + 5, int(mu * m * G) + 200)
    return problem("forces", f"A {f} N force pushes a {m} kg crate along a flat floor with friction coefficient {mu}. What is its acceleration?",
                   r"a=\frac{F-\mu mg}{m}", rf"\frac{{{f}-{mu}\cdot {m}\cdot 9.81}}{{{m}}}", (f - mu * m * G) / m, "m/s^2", ["g"])


def resultant(r):
    a = [r.randint(-20, 20) for _ in range(3)]
    b = [r.randint(-20, 20) for _ in range(3)]
    s = [p + q for p, q in zip(a, b)]
    if not any(s):
        return resultant(r)
    return problem("vectors", f"Forces of ({a[0]}, {a[1]}, {a[2]}) N and ({b[0]}, {b[1]}, {b[2]}) N act on a body. How large is the total force?",
                   r"|\vec{F}|=\sqrt{F_x^2+F_y^2+F_z^2}", rf"\sqrt{{({s[0]})^2+({s[1]})^2+({s[2]})^2}}", math.hypot(*s), "N")


def work_dot(r):
    f, d = [[r.randint(-12, 12) for _ in range(3)] for _ in range(2)]
    w = sum(p * q for p, q in zip(f, d))
    return problem("vectors", f"A force of ({f[0]}, {f[1]}, {f[2]}) N moves a body by ({d[0]}, {d[1]}, {d[2]}) m. How much work does it do?",
                   r"W=\vec{F}\cdot\vec{d}", "+".join(rf"({p})\cdot ({q})" for p, q in zip(f, d)), w, "J")


def torque_cross(r):
    p, f = [[r.randint(-9, 9) for _ in range(3)] for _ in range(2)]
    t = [p[1] * f[2] - p[2] * f[1], p[2] * f[0] - p[0] * f[2], p[0] * f[1] - p[1] * f[0]]
    if not any(t):
        return torque_cross(r)
    out = problem("vectors", f"A force of ({f[0]}, {f[1]}, {f[2]}) N acts at ({p[0]}, {p[1]}, {p[2]}) m from a pivot. How large is the torque?",
                  r"|\vec{\tau}|=|\vec{r}\times\vec{F}|", rf"\sqrt{{({t[0]})^2+({t[1]})^2+({t[2]})^2}}", math.hypot(*t), "N m")
    return {**out, "vector": t}


def angle_between(r):
    a, b = [[r.randint(-9, 9) for _ in range(3)] for _ in range(2)]
    aa, bb, ab = sum(v * v for v in a), sum(v * v for v in b), sum(p * q for p, q in zip(a, b))
    if aa * bb == 0 or ab * ab >= aa * bb:
        return angle_between(r)
    return problem("vectors", f"What is the angle between ({a[0]}, {a[1]}, {a[2]}) and ({b[0]}, {b[1]}, {b[2]})? Answer in radians.",
                   r"\theta=\arccos\frac{\vec{a}\cdot\vec{b}}{|\vec{a}||\vec{b}|}",
                   rf"\arccos(\frac{{{ab}}}{{\sqrt{{{aa}}}\sqrt{{{bb}}}}})", math.acos(ab / math.sqrt(aa * bb)), "rad")


def kinetic(r):
    m, v = r.randint(1, 2000), r.randint(2, 60)
    return problem("energy", f"What is the kinetic energy of a {m} kg object moving at {v} m/s?",
                   r"K=\frac{1}{2}mv^2", rf"\frac{{1}}{{2}}\cdot {m}\cdot {v}^2", m * v * v / 2, "J")


def spring(r):
    k, d = r.randint(20, 900), r.randint(2, 40)
    return problem("energy", f"How much energy is stored in a spring of stiffness {k} N/m stretched by {d} cm?",
                   r"U=\frac{1}{2}kx^2", rf"\frac{{1}}{{2}}\cdot {k}\cdot (\frac{{{d}}}{{100}})^2", k * (d / 100) ** 2 / 2, "J")


def pendulum(r):
    cm = r.randint(10, 400)
    return problem("oscillation", f"A pendulum {cm} cm long makes small swings. What is its period?",
                   r"T=2\pi\sqrt{\frac{L}{g}}", rf"2\pi\sqrt{{\frac{{{cm}}}{{100\cdot 9.81}}}}", 2 * math.pi * math.sqrt(cm / 100 / G), "s", ["g"])


def collision(r):
    m1, m2, v1, v2 = r.randint(1, 20), r.randint(1, 20), r.randint(1, 15), r.randint(-15, 0)
    return problem("momentum", f"A {m1} kg cart at {v1} m/s hits a {m2} kg cart at {v2} m/s and they stick together. What is their velocity afterwards?",
                   r"v=\frac{m_1v_1+m_2v_2}{m_1+m_2}", rf"\frac{{{m1}\cdot {v1}+{m2}\cdot ({v2})}}{{{m1}+{m2}}}", (m1 * v1 + m2 * v2) / (m1 + m2), "m/s")


def circular(r):
    m, v, d = r.randint(1, 1500), r.randint(2, 30), r.randint(2, 90)
    return problem("forces", f"A {m} kg object goes round a circle of radius {d} m at {v} m/s. What force keeps it on the circle?",
                   r"F=\frac{mv^2}{r}", rf"\frac{{{m}\cdot {v}^2}}{{{d}}}", m * v * v / d, "N")


def gravity(r):
    m1, m2, d = r.randint(10, 5000), r.randint(10, 5000), r.randint(1, 20)
    return problem("gravity", f"What is the gravitational force between {m1} kg and {m2} kg placed {d} m apart?",
                   r"F=\frac{Gm_1m_2}{r^2}", rf"\frac{{{sci(CONSTANTS['G'][0])}\cdot {m1}\cdot {m2}}}{{{d}^2}}", c("G") * m1 * m2 / d**2, "N", ["G"])


def coulomb(r):
    q1, q2, d = r.randint(1, 50), r.randint(1, 50), r.randint(1, 9)
    return problem("electricity", f"What force do charges of {q1} and {q2} microcoulombs exert on each other {d} m apart?",
                   r"F=\frac{k_eq_1q_2}{r^2}",
                   rf"\frac{{{sci(CONSTANTS['k_e'][0])}\cdot {q1}\cdot 10^{{-6}}\cdot {q2}\cdot 10^{{-6}}}}{{{d}^2}}",
                   c("k_e") * q1 * q2 * 1e-12 / d**2, "N", ["k_e"])


def parallel(r):
    a, b, v = r.randint(1, 100), r.randint(1, 100), r.randint(3, 24)
    return problem("electricity", f"Resistors of {a} ohm and {b} ohm are in parallel across {v} V. What total current flows?",
                   r"I=\frac{V}{R_1}+\frac{V}{R_2}", rf"\frac{{{v}}}{{{a}}}+\frac{{{v}}}{{{b}}}", v / a + v / b, "A")


def capacitor(r):
    rr, cc, t = r.randint(1, 50), r.randint(1, 100), r.randint(1, 900)
    tau = rr * cc  # kilo-ohm times microfarad is milliseconds
    return problem("electricity", f"A {cc} microfarad capacitor at 10 V empties through {rr} kilo-ohm. What is its voltage after {t} ms?",
                   r"V=V_0e^{-\frac{t}{RC}}", rf"10e^{{-\frac{{{t}}}{{{rr}\cdot {cc}}}}}", 10 * math.exp(-t / tau), "V")


def photon(r):
    nm = r.randint(200, 900)
    return problem("light", f"How much energy does one photon of {nm} nm light carry?", r"E=\frac{hc}{\lambda}",
                   rf"\frac{{{sci(CONSTANTS['h'][0])}\cdot 299792458}}{{{nm}\cdot 10^{{-9}}}}", c("h") * c("c") / (nm * 1e-9), "J", ["h", "c"])


def electron_speed(r):
    v = r.randint(5, 900)
    return problem("electricity", f"An electron starts at rest and crosses {v} V. How fast is it moving? Ignore relativity.",
                   r"v=\sqrt{\frac{2eV}{m_e}}",
                   rf"\sqrt{{\frac{{2\cdot {sci(CONSTANTS['e'][0])}\cdot {v}}}{{{sci(CONSTANTS['m_e'][0])}}}}}",
                   math.sqrt(2 * c("e") * v / c("m_e")), "m/s", ["e", "m_e"])


def ideal_gas(r):
    n, t, v = r.randint(1, 9), r.randint(250, 500), r.randint(5, 90)
    return problem("heat", f"What pressure do {n} mol of an ideal gas exert in {v} litres at {t} K?", r"p=\frac{nRT}{V}",
                   rf"\frac{{{n}\cdot 8.314462618\cdot {t}\cdot 1000}}{{{v}}}", n * c("R") * t * 1000 / v, "Pa", ["R"])


PHYSICS = [fall_speed, fall_time, braking, projectile_range, incline, friction, resultant, work_dot, torque_cross,
           angle_between, kinetic, spring, pendulum, collision, circular, gravity, coulomb, parallel, capacitor, photon,
           electron_speed, ideal_gas]
