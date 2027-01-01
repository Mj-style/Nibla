"""Makes drawings for testing shape snapping: python tools/make_shapes.py

It writes two sets into core/tests/shapes/, because the core's tests read them:

- tune.jsonl is for choosing the limits in core/src/shapes.rs.
- check.jsonl is only for measuring. Don't look at its failures and then change a limit.
  Its hand shakes in another way and it writes many letters differently, so the
  core can't pass just because it learned how the first set was made.

A program made every drawing, so these are guesses about how people draw. No person's
handwriting is in here. They don't replace the drawings by people that the plan asks for.

Each line of a file is one drawing:

- "group" is shapes (15 to 140 mm), letters (at writing size, 3.5 to 12 mm),
  big-letters (as big as a shape, 12 to 60 mm), others (15 to 140 mm drawings that are
  no shape), tiny (shapes of 1 to 9 mm, too small to snap) or signs (math signs and
  fractions, 13 to 60 mm long). Nothing under 12.7 mm snaps, so small letters pass by
  their size alone. Big letters and signs are what test the rules about shape.
- "kind" is what should come out: line, circle, ellipse, rectangle, triangle, arrow or none.
- "what" says what was drawn, such as the letter.
- "strokes" has one list per stroke: x and y of the first point, then how far each
  point is from the one before. The unit is a hundredth of a point, like the page.
- "points" says where the perfect shape is: both ends of a line or arrow (tail first),
  the corners, or the center of a circle or ellipse followed by the ends of its axes.

To try fresh ones: python tools/make_shapes.py --seed 7 --count 1000 --out /tmp/shapes
"""
import argparse
import json
import math
import pathlib
import random

OUT = pathlib.Path(__file__).parent.parent.parent / "core" / "tests" / "shapes"
KINDS = ["line", "circle", "ellipse", "rectangle", "triangle", "arrow"]
MM = 283.5  # hundredths of a point in a millimetre


# ---- Places and paths. A path is a list of (x, y). ----

def between(a, b, part):
    return a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part


def distance(a, b):
    return math.hypot(b[0] - a[0], b[1] - a[1])


def length_of(path):
    total = 0
    for i in range(1, len(path)):
        total += distance(path[i - 1], path[i])
    return total


def turned(path, angle, center):
    out = []
    for x, y in path:
        dx, dy = x - center[0], y - center[1]
        out.append((center[0] + dx * math.cos(angle) - dy * math.sin(angle),
                    center[1] + dx * math.sin(angle) + dy * math.cos(angle)))
    return out


def dense(path, step):
    """The same path with points about a step apart."""
    out = [path[0]]
    for i in range(1, len(path)):
        # Without the tiny part taken off, 400 or 401 pieces could depend on the computer.
        pieces = max(1, math.ceil(distance(path[i - 1], path[i]) / step - 1e-6))
        for k in range(1, pieces + 1):
            out.append(between(path[i - 1], path[i], k / pieces))
    return out


def rounded(path, radius):
    """A path of straight sides whose corners are cut to a curve, as a fast hand does."""
    out = [path[0]]
    for i in range(1, len(path) - 1):
        before, corner, after = path[i - 1], path[i], path[i + 1]
        into = min(radius, distance(before, corner) * .4)
        away = min(radius, distance(corner, after) * .4)
        a = between(corner, before, into / max(distance(before, corner), 1))
        b = between(corner, after, away / max(distance(corner, after), 1))
        for k in range(9):
            out.append(between(between(a, corner, k / 8), between(corner, b, k / 8), k / 8))
    out.append(path[-1])
    return out


# ---- The hand ----

class Hand:
    """How one drawing is made: how fast, how shaky, and how careless at corners."""

    shakier = 1  # --shake changes it, to see how much shaking is too much

    def __init__(self, r, other):
        self.r = r
        self.other = other
        self.speed = r.uniform(.2, 1)  # 1 is hurried
        self.shake = r.uniform(.004, .012) + self.speed * r.uniform(0, .014)  # as a part of the drawing's size
        self.tremor = r.uniform(3, 14)
        self.careless = r.uniform(0, 1)

    def drift(self, count):
        """Slow wandering, from -1 to 1 or a little more, for each of `count` points."""
        r = self.r
        out = []
        if self.other:
            # A walk of random pushes that always pulls back to the middle.
            knots = []
            value = 0
            for _ in range(r.randint(6, 12)):
                value = value * .6 + r.gauss(0, .6)
                knots.append(value)
            for i in range(count):
                place = i / max(1, count - 1) * (len(knots) - 1)
                k = min(int(place), len(knots) - 2)
                part = place - k
                part = part * part * (3 - 2 * part)
                out.append(knots[k] + (knots[k + 1] - knots[k]) * part)
        else:
            waves = []
            for wave in range(1, 5):
                waves.append((r.uniform(.3, 1) / wave, r.uniform(0, math.tau), wave * r.uniform(.7, 1.3)))
            for i in range(count):
                value = 0
                for size, start, turns in waves:
                    value += size * math.sin(start + math.tau * turns * i / count)
                out.append(value)
        return out

    def draw(self, path, size, hold=False):
        """The points a pen would record along a path. `size` is how big the whole drawing is."""
        r = self.r
        fine = dense(path, max(20, size / 400))
        across, along = self.drift(len(fine)), self.drift(len(fine))
        shake = self.shake * self.shakier * size
        shaken = []
        for i, (x, y) in enumerate(fine):
            shaken.append((x + across[i] * shake, y + along[i] * shake))

        # The pen records at even times, so a fast hand leaves points far apart.
        # It starts and ends slowly.
        gap = size * (.004 + .03 * self.speed)
        total = length_of(shaken)
        points = []
        done, wanted = 0, 0
        for i in range(len(shaken)):
            if i > 0:
                done += distance(shaken[i - 1], shaken[i])
            if done >= wanted or i == len(shaken) - 1:
                x, y = shaken[i]
                points.append((x + r.gauss(0, self.tremor), y + r.gauss(0, self.tremor)))
                ends = min(done, total - done) / max(total, 1)
                wanted = done + gap * min(1, .25 + ends * 8) * r.uniform(.8, 1.2)
        if hold:
            # The writer holds the pen still to snap, and it still trembles.
            x, y = points[-1]
            for _ in range(r.randint(10, 60)):
                points.append((x + r.gauss(0, 12), y + r.gauss(0, 12)))
        return points


# ---- Shapes. Each function returns (strokes as paths, points of the perfect shape). ----

def place(r):
    return r.uniform(15000, 45000), r.uniform(15000, 60000)


def line(r, hand, size):
    middle = place(r)
    angle = r.choice([0, 0, math.pi / 2, r.uniform(0, math.pi)]) + r.gauss(0, .03) + r.choice([0, math.pi])
    ends = turned([(middle[0] - size / 2, middle[1]), (middle[0] + size / 2, middle[1])], angle, middle)
    # A quick line often bows a little.
    bow = r.gauss(0, .012) * size
    path = []
    for k in range(41):
        part = k / 40
        x, y = between(ends[0], ends[1], part)
        side = bow * 4 * part * (1 - part)
        path.append((x - math.sin(angle) * side, y + math.cos(angle) * side))
    return [path], ends


def oval(r, hand, size, flat):
    """A circle or ellipse, left a little open, just closed, or with its ends overlapping."""
    middle = place(r)
    tilt = r.choice([0, math.pi / 2, r.uniform(0, math.pi)]) + r.gauss(0, .04)
    way = r.choice([-1, 1])
    start = r.uniform(0, math.tau)
    # -40 degrees leaves it open. +50 degrees draws over the start.
    extra = math.radians(r.triangular(-40, 50, 5))
    drift_out = r.gauss(0, .03)  # A hand seldom comes back to exactly the same distance.

    def spot(turn, grow):
        x = middle[0] + size / 2 * grow * math.cos(turn)
        y = middle[1] + size / 2 * flat * grow * math.sin(turn)
        return x, y

    def arc(a, b, first, last):
        path = []
        for k in range(121):
            path.append(spot(a + (b - a) * k / 120, first + (last - first) * k / 120))
        return turned(path, tilt, middle)

    if r.random() < .15:
        # Two halves from the same place, one each way round.
        reach = math.pi + r.uniform(-.15, .2)
        paths = [arc(start, start + reach, 1, 1 + drift_out), arc(start, start - reach, 1, 1 - drift_out)]
    else:
        paths = [arc(start, start + way * (math.tau + extra), 1 - drift_out, 1 + drift_out)]
    axes = turned([(middle[0] + size / 2, middle[1]), (middle[0], middle[1] + size / 2 * flat)], tilt, middle)
    return paths, [middle] + axes


def circle(r, hand, size):
    return oval(r, hand, size, r.uniform(.92, 1))


def ellipse(r, hand, size):
    # A quarter of them are very flat.
    if r.random() < .25:
        return oval(r, hand, size, r.uniform(.16, .28))
    return oval(r, hand, size, r.uniform(.28, .75))


def sides(r, hand, corners, size):
    """Draws straight sides through the corners, in one stroke or several."""
    count = len(corners)
    if r.random() < .5:
        corners = corners[::-1]
    first = r.randrange(count)
    loop = []
    for i in range(count):
        loop.append(corners[(first + i) % count])
    miss = size * (.01 + .05 * hand.careless)
    if hand.careless > .5:
        radius = size * r.uniform(0, .06)
    else:
        radius = 0

    def stretched(path):
        """Each end stops short of its corner or goes past it."""
        path = list(path)
        for end, inside in [(0, 1), (-1, -2)]:
            whole = distance(path[inside], path[end])
            path[end] = between(path[inside], path[end], 1 + r.uniform(-miss, miss) / whole)
        return rounded(path, radius)

    way = r.random()
    if way < .6:
        if r.random() < .25:
            # It starts in the middle of a side.
            middle = between(loop[0], loop[1], r.uniform(.3, .7))
            return [stretched([middle] + loop[1:] + [loop[0], middle])]
        return [stretched(loop + [loop[0]])]
    if way < .8:
        # Two strokes that meet at two corners. Both may start from the same corner.
        cut = r.randint(1, count - 1)
        one = loop[:cut + 1]
        two = loop[cut:] + [loop[0]]
        if r.random() < .5:
            two = two[::-1]
        return [stretched(one), stretched(two)]
    paths = []
    for i in range(count):
        side = [loop[i], loop[(i + 1) % count]]
        if r.random() < .3:
            side = side[::-1]
        paths.append(stretched(side))
    r.shuffle(paths)
    return paths


def careless_corners(r, corners, size):
    out = []
    for x, y in corners:
        out.append((x + r.gauss(0, .012) * size, y + r.gauss(0, .012) * size))
    return out


def rectangle(r, hand, size):
    middle = place(r)
    tall = size * r.uniform(.25, 1)
    w, h = size / 2, tall / 2
    if r.random() < .8:
        tilt = r.gauss(0, .03) + r.choice([0, math.pi / 2])
    else:
        tilt = r.uniform(0, math.pi)
    box = [(-w, -h), (w, -h), (w, h), (-w, h)]
    corners = []
    for x, y in box:
        corners.append((middle[0] + x, middle[1] + y))
    corners = turned(corners, tilt, middle)
    return sides(r, hand, careless_corners(r, corners, size), size), corners


def angles_of(corners):
    out = []
    for i in range(3):
        a, b, c = corners[i - 1], corners[i], corners[(i + 1) % 3]
        one = math.atan2(a[1] - b[1], a[0] - b[0])
        two = math.atan2(c[1] - b[1], c[0] - b[0])
        turn = abs(one - two) % math.tau
        out.append(math.degrees(min(turn, math.tau - turn)))
    return out


def triangle(r, hand, size):
    """Any triangle whose corners are all at least 22 degrees."""
    middle = place(r)
    while True:
        corners = []
        for _ in range(3):
            corners.append((r.uniform(-1, 1), r.uniform(-1, 1)))
        longest = max(distance(corners[0], corners[1]), distance(corners[1], corners[2]), distance(corners[2], corners[0]))
        if longest > .3 and min(angles_of(corners)) >= 22:
            break
    out = []
    for x, y in corners:
        out.append((middle[0] + x * size / longest, middle[1] + y * size / longest))
    return sides(r, hand, careless_corners(r, out, size), size), out


def arrow(r, hand, size):
    middle = place(r)
    angle = r.choice([0, math.pi / 2, math.pi, -math.pi / 2, r.uniform(0, math.tau)]) + r.gauss(0, .04)
    tail, tip = turned([(middle[0] - size / 2, middle[1]), (middle[0] + size / 2, middle[1])], angle, middle)
    wing = min(size * r.uniform(.12, .4), 6000)
    wings = []
    for side in [-1, 1]:
        open_by = math.radians(r.uniform(24, 55)) * side
        reach = wing * r.uniform(.8, 1.2)
        wings.append((tip[0] - reach * math.cos(angle + open_by), tip[1] - reach * math.sin(angle + open_by)))
    if r.random() < .5:
        wings = wings[::-1]

    def near(spot):
        """The parts of a head seldom meet at exactly the tip."""
        slip = wing * .08 * (.3 + hand.careless)
        return spot[0] + r.gauss(0, slip), spot[1] + r.gauss(0, slip)

    way = r.random()
    if way < .4:
        return [[tail, tip], [wings[0], near(tip), wings[1]]], [tail, tip]
    if way < .65:
        paths = [[tail, tip]]
        for spot in wings:
            side = [near(tip), spot]
            if r.random() < .4:
                side = side[::-1]
            paths.append(side)
        return paths, [tail, tip]
    if way < .9:
        # One stroke: to the tip, back along a wing, to the tip again, and out along the other.
        return [[tail, near(tip), wings[0], near(tip), wings[1]]], [tail, tip]
    # The line is drawn from the tip back to the tail, after the head.
    return [[wings[0], near(tip), wings[1]], [near(tip), tail]], [tail, tip]


MAKERS = {"line": line, "circle": circle, "ellipse": ellipse, "rectangle": rectangle, "triangle": triangle, "arrow": arrow}


# ---- Big drawings that are no shape. Each returns paths in a box from -1 to 1. ----

def curve_of(function, count=120):
    path = []
    for k in range(count + 1):
        path.append(function(k / count))
    return path


def around(part, radius=1.0):
    return radius * math.cos(math.tau * part), radius * math.sin(math.tau * part)


def spiral(r):
    turns = r.uniform(1.6, 3)
    return [curve_of(lambda p: around(p * turns, .15 + .85 * p))]


def open_arc(r):
    reach = r.uniform(.3, .75)
    return [curve_of(lambda p: around(p * reach))]


def wave(r):
    turns = r.uniform(1, 3)
    tall = r.uniform(.15, .5)
    return [curve_of(lambda p: (2 * p - 1, tall * math.sin(math.tau * turns * p)))]


def zigzag(r):
    path = []
    count = r.randint(3, 7)
    for k in range(count + 1):
        path.append((2 * k / count - 1, r.uniform(.25, .6) * (-1) ** k))
    return [path]


def trapezoid(r):
    top = r.uniform(.2, .6)
    tall = r.uniform(.4, .9)
    return [[(-1, tall), (-top, -tall), (top, -tall), (1, tall), (-1, tall)]]


def parallelogram(r):
    lean = r.uniform(.4, .8)
    tall = r.uniform(.5, .8)
    return [[(-1, tall), (-1 + lean, -tall), (1, -tall), (1 - lean, tall), (-1, tall)]]


def many_sides(r):
    count = r.choice([5, 5, 6])
    path = []
    for k in range(count + 1):
        path.append(around(k / count + .05))
    return [path]


def star(r):
    path = []
    for k in range(6):
        path.append(around(k * 2 / 5 - .25))
    return [path]


def cross(r):
    return [[(-1, r.uniform(-.2, .2)), (1, 0)], [(r.uniform(-.2, .2), -1), (0, 1)]]


def two_lines(r):
    apart = r.uniform(.15, .5)
    return [[(-1, -apart), (1, -apart)], [(-1, apart), (1, apart)]]


def corner(r):
    return [[(-1, r.uniform(-1, 0)), (-1, 1), (1, 1)]]


def axes(r):
    return [[(-.9, -1), (-.9, 1)], [(-1, .9), (1, .9)]]


def root_sign(r):
    return [[(-1, .3), (-.8, .1), (-.55, 1), (-.3, -.7), (1, -.7)]]


def integral_sign(r):
    hook = r.uniform(.35, .6)
    return [smooth([(hook, -.8), (hook * .6, -1), (.08, -.75), (0, 0), (-.08, .75), (-hook * .6, 1), (-hook, .8)])]


def brace(r):
    return [curve_of(lambda p: (.25 * math.sin(math.tau * p) * (1 if p < .5 else -1) - .35 * math.exp(-((p - .5) / .06) ** 2),
                                2 * p - 1))]


def heart(r):
    return [curve_of(lambda p: (math.sin(math.tau * p) ** 3,
                                -(13 * math.cos(math.tau * p) - 5 * math.cos(2 * math.tau * p)
                                  - 2 * math.cos(3 * math.tau * p) - math.cos(4 * math.tau * p)) / 17))]


def eight(r):
    return [curve_of(lambda p: (.5 * math.sin(2 * math.tau * p), math.cos(math.tau * p)))]


def scribble(r):
    path = []
    for _ in range(r.randint(8, 14)):
        path.append((r.uniform(-1, 1), r.uniform(-1, 1)))
    return [smooth(path)]


def half_moon(r):
    return [curve_of(lambda p: around(p / 2)) + [(1, 0)]]


def drop(r):
    return [[(0, -1)] + curve_of(lambda p: (.55 * math.cos(math.radians(-30 + 240 * p)),
                                            .4 + .55 * math.sin(math.radians(-30 + 240 * p)))) + [(0, -1)]]


def one_sided_arrow(r):
    return [[(-1, 0), (1, 0), (.6, -.35)]]


def crossed_circle(r):
    return [curve_of(around), [(-.7, .7), (.7, -.7)]]


OTHERS = [spiral, open_arc, wave, zigzag, trapezoid, parallelogram, many_sides, star, cross, two_lines, corner, axes,
          root_sign, integral_sign, brace, heart, eight, scribble, half_moon, drop, one_sided_arrow, crossed_circle]


# ---- Letters and digits ----
#
# Each stroke starts with ~ for a smooth curve through its places, or - for straight
# lines between them. The top of a capital is at 0, the line it stands on is at 10,
# and small letters start at 4. "/" parts the strokes.

GLYPHS = {
    "0": "~ 3,0 0,3 0,7 3,10 6,7 6,3 3,0",
    "1": "- 2,0 2,10",
    "2": "~ 0,2 3,0 6,2 5,5 2,8 0,10 3,10 6,10",
    "3": "~ 0,1 3,0 5,2 4,4 2,5 5,6 6,8 3,10 0,9",
    "4": "- 4,0 0,7 6,7 / - 4,4 4,10",
    "5": "- 1,0 1,4 / ~ 1,4 4,4 6,7 4,10 0,9 / - 1,0 6,0",
    "6": "~ 5,0 1,4 0,7 2,10 5,9 5,6 3,5 0,7",
    "7": "- 0,0 6,0 2,10",
    "8": "~ 5,1 2,0 1,2 3,5 6,8 3,10 0,8 3,5 5,2 5,1",
    "9": "~ 5,2 2,0 0,3 2,5 5,3 5,2 5,6 4,10",
    "A": "- 0,10 3,0 6,10 / - 1,6 5,6",
    "B": "- 0,0 0,10 / ~ 0,0 4,0 5,2 3,5 0,5 / ~ 0,5 4,5 6,8 4,10 0,10",
    "C": "~ 6,2 4,0 1,2 0,5 1,8 4,10 6,8",
    "D": "- 0,0 0,10 / ~ 0,0 4,1 6,5 4,9 0,10",
    "E": "- 6,0 0,0 0,10 6,10 / - 0,5 5,5",
    "F": "- 6,0 0,0 0,10 / - 0,5 5,5",
    "G": "~ 6,2 3,0 0,4 1,8 4,10 6,8 6,6 / - 3,6 6,6",
    "H": "- 0,0 0,10 / - 6,0 6,10 / - 0,5 6,5",
    "I": "- 2,0 2,10 / - 0,0 4,0 / - 0,10 4,10",
    "J": "~ 5,0 5,4 5,8 3,10 0,8",
    "K": "- 0,0 0,10 / - 6,0 0,6 6,10",
    "L": "- 0,0 0,10 6,10",
    "M": "- 0,10 0,0 4,7 8,0 8,10",
    "N": "- 0,10 0,0 6,10 6,0",
    "O": "~ 4,0 0,3 0,7 4,10 8,7 8,3 4,0",
    "P": "- 0,0 0,10 / ~ 0,0 4,0 6,2 4,5 0,5",
    "Q": "~ 4,0 0,3 0,7 4,10 8,7 8,3 4,0 / - 5,7 8,11",
    "R": "- 0,0 0,10 / ~ 0,0 4,0 6,2 4,5 0,5 / - 2,5 6,10",
    "S": "~ 6,1 3,0 0,2 3,5 6,8 3,10 0,9",
    "T": "- 0,0 7,0 / - 3.5,0 3.5,10",
    "U": "~ 0,0 0,4 1,9 3,10 5,9 6,4 6,0",
    "V": "- 0,0 3,10 6,0",
    "W": "- 0,0 2,10 4,3 6,10 8,0",
    "X": "- 0,0 6,10 / - 6,0 0,10",
    "Y": "- 0,0 3,5 / - 6,0 3,5 3,10",
    "Z": "- 0,0 6,0 0,10 6,10",
    "a": "~ 5,5 2,4 0,7 2,10 5,8 5,5 / - 5,4 5,10",
    "b": "- 0,0 0,10 / ~ 0,6 3,4 5,7 3,10 0,9",
    "c": "~ 5,5 3,4 0,7 3,10 5,9",
    "d": "~ 5,5 2,4 0,7 2,10 5,8 / - 5,0 5,10",
    "e": "~ 0,7 3,7 5,6 3,4 0,6 1,9 3,10 5,9",
    "f": "~ 5,1 3,0 2,3 2,7 2,10 / - 0,4 4,4",
    "g": "~ 5,5 2,4 0,7 2,9 5,8 5,5 5,9 5,12 2,14 0,13",
    "h": "- 0,0 0,10 / ~ 0,6 3,4 5,6 5,8 5,10",
    "i": "- 1,4 1,10 / - 1,1.5 1.1,1.7",
    "j": "~ 3,4 3,8 3,12 1,14 0,13 / - 3,1.5 3.1,1.7",
    "k": "- 0,0 0,10 / - 4,4 0,7 4,10",
    "l": "- 1,0 1,10",
    "m": "- 0,4 0,10 / ~ 0,6 2,4 3,6 3,10 / ~ 3,6 5,4 6,6 6,10",
    "n": "- 0,4 0,10 / ~ 0,6 3,4 5,6 5,8 5,10",
    "o": "~ 3,4 0,6 0,8 3,10 5,8 5,6 3,4",
    "p": "- 0,4 0,14 / ~ 0,5 3,4 5,7 3,10 0,9",
    "q": "~ 5,5 2,4 0,7 2,10 5,8 / - 5,4 5,14",
    "r": "- 0,4 0,10 / ~ 0,7 1,5 3,4 4,5",
    "s": "~ 4,5 2,4 0,5 2,7 4,8 2,10 0,9",
    "t": "~ 2,1 2,5 2,9 4,10 / - 0,4 4,4",
    "u": "~ 0,4 0,7 1,10 4,9 5,7 / - 5,4 5,10",
    "v": "- 0,4 2.5,10 5,4",
    "w": "- 0,4 2,10 4,5 6,10 8,4",
    "x": "- 0,4 5,10 / - 5,4 0,10",
    "y": "- 0,4 3,9 / - 6,4 1,14",
    "z": "- 0,4 5,4 0,10 5,10",
}

# Other ways to write some of them, which only check.jsonl uses.
OTHER_GLYPHS = {
    "0": "~ 4,0 1,2 0,6 2,10 5,8 6,4 4,0 3,.3 / - 6,0 0,10",
    "1": "- 0,3 3,0 3,10 / - 0,10 6,10",
    "2": "~ 0,3 2,0 5,1 5,4 0,10 1,8.5 3,9.5 6,9.5",
    "3": "- 0,0 5,0 2,4 / ~ 2,4 5,5 5,9 2,10 0,9",
    "4": "- 1,0 0,5 6,5 / - 5,0 5,10",
    "5": "~ 6,0 1,0 1,4 5,5 5,9 0,10",
    "7": "- 0,1 0,0 6,0 2,10 / - 1.5,5 6,5",
    "8": "~ 3,5 0,3 3,0 6,3 3,5 0,8 3,10 6,8 3,5",
    "9": "~ 5,1 2,0 0,3 2,5 5,2 / - 5,0 5,10",
    "A": "~ 0,10 2,3 3,0 4,3 6,10 / - 1,7 5,7",
    "D": "~ 0,10 0,5 0,0 4,1 6,5 4,9 0,10",
    "E": "~ 5,1 2,0 1,3 3,5 0,7 2,10 5,9",
    "G": "~ 6,2 3,0 0,5 3,10 6,7 / - 4,6 7,6 7,11",
    "I": "- 2,0 2,10",
    "J": "~ 4,0 4,5 4,9 1,10 0,8 / - 1,0 7,0",
    "M": "- 0,10 1,0 4,6 7,0 8,10",
    "Q": "~ 4,0 0,3 0,7 4,10 8,7 8,3 4,0 / ~ 3,8 6,8 9,11",
    "Y": "~ 0,0 1,4 3,5 6,3 / - 6,0 6,8 2,13",
    "Z": "- 0,0 6,0 0,10 6,10 / - 1,5 5,5",
    "a": "~ 1,5 3,4 5,5 5,8 5,10 / ~ 5,7 2,7 0,8 2,10 5,9",
    "b": "~ 0,0 0,5 0,9 3,10 5,8 3,6 0,7",
    "e": "~ 0,8 4,7 4,4 1,5 0,8 2,10 5,9",
    "f": "~ 6,1 4,0 3,4 3,10 1,14 / - 1,5 5,5",
    "k": "~ 0,0 0,5 0,10 / ~ 0,7 3,4 4,5 0,7 2,8 5,10",
    "l": "~ 0,8 3,3 2,0 1,3 1,8 3,10",
    "q": "~ 5,5 2,4 0,7 2,10 5,7 / - 5,4 5,14 7,12",
    "t": "- 2,1 2,10 / - 0,4 4,4",
    "u": "~ 0,4 0,8 2,10 4,8 5,4",
    "x": "~ 0,4 2,5 3,9 5,10 / ~ 5,4 3,5 2,9 0,10",
    "y": "~ 0,4 1,8 4,8 5,4 5,9 4,13 1,14 0,12",
    "z": "- 0,4 5,4 0,10 5,10 / - 1,7 4,7",
}

# These get extra turns, because they look most like a shape.
LOOKALIKES = "0OolI1D0OovVAL"


def smooth(path):
    """A curve through the places (Catmull-Rom)."""
    if len(path) < 3:
        return path
    out = []
    closed = distance(path[0], path[-1]) < .01
    for i in range(len(path) - 1):
        p1, p2 = path[i], path[i + 1]
        if i > 0:
            p0 = path[i - 1]
        elif closed:
            p0 = path[-2]
        else:
            p0 = p1
        if i + 2 < len(path):
            p3 = path[i + 2]
        elif closed:
            p3 = path[1]
        else:
            p3 = p2
        for k in range(12):
            t = k / 12
            spot = []
            for axis in range(2):
                a, b, c, d = p0[axis], p1[axis], p2[axis], p3[axis]
                spot.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t
                                  + (3 * b - a - 3 * c + d) * t ** 3))
            out.append(tuple(spot))
    out.append(path[-1])
    return out


def letter(r, name, other):
    """The strokes of a letter, 10 tall, leaning and a bit different each time."""
    text = GLYPHS[name]
    if other and name in OTHER_GLYPHS:
        text = OTHER_GLYPHS[name]
    if other:
        lean = r.uniform(0, .35)
    else:
        lean = r.uniform(-.1, .2)
    wide = r.uniform(.75, 1.2)
    paths = []
    for part in text.split("/"):
        style, *places = part.split()
        path = []
        for spot in places:
            x, y = spot.split(",")
            path.append((float(x), float(y)))
        closed = path[0] == path[-1]
        moved = []
        for x, y in path:
            moved.append(((x + r.gauss(0, .25)) * wide - (y - 10) * lean, y + r.gauss(0, .25)))
        if closed and r.random() < .8:
            moved[-1] = moved[0]
        if style == "~":
            moved = smooth(moved)
        paths.append(moved)
    return paths


# ---- Math signs and fractions, drawn as big as a shape. Each returns paths about 2 wide. ----

def tick(r, x, y, long):
    """A dot as a pen makes it: a very short stroke, or a small loop."""
    if r.random() < .5:
        turn = r.uniform(0, math.tau)
        return [(x, y), (x + long * math.cos(turn), y + long * math.sin(turn))]
    path = []
    for k in range(13):
        dx, dy = around(k / 12, long / 2)
        path.append((x + dx, y + dy))
    return path


def bar():
    return [(-1, 0), (1, 0)]


def division(r):
    away = r.uniform(.2, .7)
    x = r.uniform(-.2, .2)
    long = r.uniform(.04, .16)
    return [bar(), tick(r, x, -away, long), tick(r, x + r.uniform(-.1, .1), away, long)]


def written(r, name, tall, x, top):
    """A letter with its middle at x and its top at `top`."""
    paths = scaled(letter(r, name, False), tall / 10, (0, top))
    left, right = math.inf, -math.inf
    for path in paths:
        for spot in path:
            left = min(left, spot[0])
            right = max(right, spot[0])
    out = []
    for path in paths:
        moved = []
        for spot in path:
            moved.append((spot[0] + x - (left + right) / 2, spot[1]))
        out.append(moved)
    return out


def fraction(r):
    over, under = r.choice(["11", "11", "12", "xy", "xy", "12", "ab", "1x", "37", "l7", "vA", "1n"])
    tall = r.uniform(.25, 1.1)
    gap = r.uniform(.04, .3)
    lean = r.uniform(-.5, .5)  # The bar is often longer on one side.
    return [bar()] + written(r, over, tall, lean, -gap - tall) + written(r, under, tall, lean + r.uniform(-.1, .1), gap)


def marked_bar(r):
    """A bar with a short mark above and one below, anywhere along it and at any angle."""
    paths = [bar()]
    for side in [-1, 1]:
        x, y = r.uniform(-1, 1), side * r.uniform(.1, .7)
        long, turn = r.uniform(.05, .4), r.uniform(0, math.pi)
        dx, dy = long / 2 * math.cos(turn), long / 2 * math.sin(turn)
        paths.append([(x - dx, y - dy), (x + dx, y + dy)])
    return paths


def plus_minus(r):
    tall = r.uniform(.4, 1)
    low = r.uniform(.15, .5)
    return [bar(), [(0, -tall), (0, tall)], [(-1, tall + low), (1, tall + low)]]


def minus_plus(r):
    tall = r.uniform(.15, .5)
    return [bar(), [(0, .1), (0, .1 + 2 * tall)], [(-tall, .1 + tall), (tall, .1 + tall)]]


def dot_after_bar(r):
    return [bar(), tick(r, r.uniform(.98, 1.2), r.uniform(-.1, .1), r.uniform(.03, .2))]


def minus_comma(r):
    x, y, long = r.uniform(.95, 1.2), r.uniform(-.1, .15), r.uniform(.1, .5)
    return [bar(), [(x, y), (x + .1 * long, y + .5 * long), (x - .4 * long, y + long)]]


def close_lines(r):
    """An equals sign, or the two bars of a norm."""
    apart = r.uniform(.08, .3)
    return [[(-1, -apart), (1, -apart)], [(-1, apart), (1, apart)]]


def not_equal(r):
    return close_lines(r) + [[(.3, -.6), (-.3, .6)]]


def less_or_equal(r):
    return [[(.8, -.8), (-.8, -.2), (.8, .4)], [(-.8, r.uniform(.6, .8)), (.8, r.uniform(.6, .8))]]


def round_bracket(r):
    """From 5% to 20% as deep as it is tall."""
    deep = 2 * r.uniform(.05, .2)
    return [curve_of(lambda p: (deep * 4 * (p - .5) ** 2, 2 * p - 1))]


def square_bracket(r):
    hook = 2 * r.uniform(.05, .25)
    return [[(hook, -1), (0, -1), (0, 1), (hook, 1)]]


SIGNS = [division, fraction, marked_bar, plus_minus, division, fraction, minus_plus, dot_after_bar, fraction,
         minus_comma, close_lines, not_equal, less_or_equal, round_bracket, square_bracket]


# ---- The sets ----

def saved(strokes):
    """Whole numbers: the first point, then the difference from one point to the next."""
    out = []
    for points in strokes:
        numbers = []
        old = (0, 0)
        for x, y in points:
            new = (round(x), round(y))
            numbers += [new[0] - old[0], new[1] - old[1]]
            old = new
        out.append(numbers)
    return out


def drawing(hand, group, kind, what, paths, size, points=()):
    strokes = []
    for i, path in enumerate(paths):
        # The hold comes at the end of the last stroke.
        strokes.append(hand.draw(path, size, hold=i == len(paths) - 1))
    exact = []
    for x, y in points:
        exact.append([round(x), round(y)])
    return {"group": group, "kind": kind, "what": what, "strokes": saved(strokes), "points": exact}


def scaled(paths, factor, middle):
    out = []
    for path in paths:
        moved = []
        for x, y in path:
            moved.append((middle[0] + x * factor, middle[1] + y * factor))
        out.append(moved)
    return out


def shape_size(r):
    """From 15 mm to 140 mm, with small ones more common."""
    return 15 * MM * (140 / 15) ** r.random()


def make(seed, other=False, count=100):
    """Every drawing of one set. `count` is how many shapes. There are twice as many letters."""
    r = random.Random(f"shapes {seed} {other}")
    out = []
    for i in range(count):
        kind = KINDS[i % len(KINDS)]
        hand = Hand(r, other)
        size = shape_size(r)
        paths, points = MAKERS[kind](r, hand, size)
        out.append(drawing(hand, "shapes", kind, kind, paths, size, points))

    names = (list(GLYPHS) * 3 + list(LOOKALIKES)) * math.ceil(count / 100)
    for group, low, high in [("letters", 3.5, 12), ("big-letters", 12, 60)]:
        for name in names[:count * 2]:
            hand = Hand(r, other)
            tall = r.uniform(low, high) * MM
            paths = scaled(letter(r, name, other), tall / 10, place(r))
            out.append(drawing(hand, group, "none", name, paths, tall))

    for i in range(count):
        maker = OTHERS[i % len(OTHERS)]
        hand = Hand(r, other)
        size = shape_size(r)
        middle = place(r)
        paths = []
        angle = r.gauss(0, .1)
        for path in scaled(maker(r), size / 2, middle):
            paths.append(turned(path, angle, middle))
        out.append(drawing(hand, "others", "none", maker.__name__.replace("_", " "), paths, size))

    for i in range(count // 5):
        kind = KINDS[i % len(KINDS)]
        hand = Hand(r, other)
        size = r.uniform(1, 9) * MM
        paths, _ = MAKERS[kind](r, hand, size)
        out.append(drawing(hand, "tiny", "none", kind, paths, size))

    for i in range(count * 2):
        maker = SIGNS[i % len(SIGNS)]
        hand = Hand(r, other)
        size = r.uniform(13, 60) * MM
        middle = place(r)
        angle = r.choice([0, 0, math.pi / 2, math.pi]) + r.gauss(0, .1)
        paths = []
        for path in scaled(maker(r), size / 2, middle):
            if r.random() < .3:
                path = path[::-1]
            paths.append(turned(path, angle, middle))
        r.shuffle(paths)
        out.append(drawing(hand, "signs", "none", maker.__name__.replace("_", " "), paths, size))
    return out


def write(folder, name, drawings):
    folder.mkdir(parents=True, exist_ok=True)
    with open(folder / name, "w", encoding="utf-8", newline="\n") as file:
        for record in drawings:
            file.write(json.dumps(record, separators=(",", ":")) + "\n")


def main():
    parser = argparse.ArgumentParser(description="Makes drawings for testing shape snapping.")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--count", type=int, default=100, help="how many shapes; there are twice as many letters")
    parser.add_argument("--shake", type=float, default=1, help="2 is a hand that shakes twice as much")
    parser.add_argument("--out", type=pathlib.Path, default=OUT)
    args = parser.parse_args()
    Hand.shakier = args.shake
    write(args.out, "tune.jsonl", make(args.seed, False, args.count))
    write(args.out, "check.jsonl", make(args.seed + 1, True, args.count))


if __name__ == "__main__":
    main()
