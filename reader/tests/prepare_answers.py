"""Writes the answers that prepare.rs is compared with, by running the Python original.

    python prepare_answers.py INK.PY --out prepare_answers.json
    python prepare_answers.py INK.PY --out FILE --invented 5000
    python prepare_answers.py INK.PY --out FILE --lines LINES.JSONL

INK.PY is the file with the original prepare(). It isn't in this repository.

The first form makes the committed file. A program invents all of its ink, so nobody's
handwriting is in it. The other two make bigger files for checking on your own computer:

    PREPARE_ANSWERS=FILE cargo test --release --test prepare python -- --nocapture

Never commit a file made with --lines. It holds real handwriting.
"""

import argparse
import importlib.util
import json
import math
import os
import random

import numpy as np


def load_original(path):
    spec = importlib.util.spec_from_file_location("original_ink", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def zigzag(left, top, legs, width=1.0, height=1.0):
    """A stroke that crosses its box `legs` times, going down a little at the end only."""
    points = [[left, top]]
    for leg in range(legs):
        if leg % 2 == 0:
            points.append([left + width, top])
        else:
            points.append([left, top])
    points[-1][1] = top + height
    return points


def shaky_circle(chance, x, y, radius, points, amount):
    """A circle with many points, each moved a little by a hand that shakes."""
    stroke = []
    for place in range(points):
        angle = 2 * math.pi * place / (points - 1)
        stroke.append([round(x + radius * math.cos(angle) + chance.gauss(0, amount), 3),
                       round(y + radius * math.sin(angle) + chance.gauss(0, amount), 3)])
    return stroke


def unlucky_limit():
    """Sizes that are 15% on paper, but just under 0.15 * largest on a computer."""
    for part in range(1, 1000):
        small = 3 * part / 100
        largest = 20 * part / 100
        if small < 0.15 * largest:
            return small, largest
    raise RuntimeError("no such size")


def edge_cases():
    cases = []

    def add(name, strokes, copies=None):
        case = {"name": name, "strokes": strokes}
        if copies is not None:
            case["copies"] = copies
        cases.append(case)

    add("a dot", [[[7, 3]]])
    add("a dot that was held", [[[7, 3], [7, 3], [7, 3]]])
    add("only dots", [[[0, 0]], [[3, 1]], [[1, 9]]])
    add("one stroke", [[[0, 0], [30, 12], [44, 51], [10, 70]]])
    add("a letter with a dot", [[[5, 20], [5, 50], [9, 54]], [[5, 8], [6, 8]]])

    # The size is the median of 100, small and small + 5. Without the smallest it's another number.
    for name, small in [("just under", 14.999999), ("exactly", 15), ("just over", 15.000001)]:
        add(name + " 15% of the largest",
            [[[0, 0], [100, 0]], [[0, 9], [small, 9]], [[0, 20], [0, 20 + small + 5]]])
    small, largest = unlucky_limit()
    add("15% on paper, but not on a computer",
        [[[0, 0], [largest, 0]], [[0, 9], [small, 9]], [[0, 20], [0, 25 + small]]])
    add("an even number of sizes", [[[0, 0], [10, 0]], [[0, 5], [0, 25]], [[4, 4], [34, 4]], [[1, 1], [41, 8]]])

    add("repeated points", [[[0, 0], [0, 0], [10, 0], [10, 0], [10, 0], [0, 0], [10, 0], [10, 7], [10, 7]]])
    add("a dot between repeated points of two strokes", [[[1, 1], [5, 5]], [[5, 5], [5, 5]], [[5, 5], [9, 1]]])
    add("empty strokes", [[], [[0, 0], [9, 4]], [], [], [[12, 0], [12, 9]], []])
    add("no strokes", [])
    add("only empty strokes", [[], []])

    # Crowded points. The limit is 2.9% of the size, and the size is 100 here.
    for name, far in [("just nearer than the limit", 2.8999999), ("exactly at the limit", 2.9), ("just past the limit", 2.9000001)]:
        add(name, [[[0, 0], [far, 0], [50, 40], [100, 0]]])
    add("crowded near the end", [[[0, 0], [99, 1], [99.5, 0.5], [100, 0]], [[7, 9], [7, 10], [8, 9]], [[3, 3]]])
    add("drifting away slowly", [[[0, 0], [1, 1], [2, 2], [3, 3], [4, 4], [5, 5], [90, 100]]])
    # Every digit is under 15% of the bar, so it looks like a dot to the normal size.
    bar = [[[0, 50], [2000, 50]]]
    for place in range(8):
        bar.append(shaky_circle(random.Random(place), place * 200, 0, 40, 60, 0))
    add("a long bar over digits", bar)
    for name, digits in [("a long bar hides a line that is too long", 60), ("a long bar over a line that fits", 30)]:
        strokes = [[[0, 60], [6000, 60]]]
        for place in range(digits):
            strokes.append(shaky_circle(random.Random(place), place * 100, 0, 40, 12, 0))
        add(name, strokes)
    for count, left_out in [(4, "a quarter"), (5, "under a quarter")]:
        sizes = [[[0, 0], [1000, 0]]]
        for place in range(count - 1):
            sizes.append([[0, 20 * place], [1, 20 * place], [60, 20 * place]])
        add("one long stroke that is " + left_out + " of them", sizes)
    add("mostly dots", [[[0, 0], [1, 0], [60, 0]], [[70, 0]], [[80, 0]], [[90, 0]], [[95, 0]], [[99, 0]]])
    for name, seed, amount in [("no shake", 1, 0), ("a small shake", 2, 0.5), ("a large shake", 3, 1)]:
        chance = random.Random(seed)
        strokes = []
        for place in range(2):
            strokes.append(shaky_circle(chance, place * 100, 0, 40, 160, amount))
        add("dense ink with " + name, strokes)
    chance = random.Random(4)
    rested = [[0, 0], [40, 80]]
    for _ in range(60):
        rested.append([round(40 + chance.gauss(0, 0.5), 3), round(80 + chance.gauss(0, 0.5), 3)])
    add("a resting pen", [rested])
    for unit in [0.01, 1, 100]:
        line = []
        for place in range(1001):
            line.append([place * unit, 0])
        for place in range(1, 101):
            line.append([1000 * unit, place * unit])
        add("29 steps are exactly the limit, in units of " + str(unit), [line])

    # A stroke 1 wide and 2 long wants exactly 25 steps of 0.08. Under 1e-9 of a step is forgiven.
    for name, extra in [("exactly 25 steps", 0), ("25 steps and a forgiven bit", 4e-11), ("just over 25 steps", 1.6e-10)]:
        add(name, [[[0, 0], [1, 0], [0, 0], [extra, 0]]])
    # 95 steps of 0.08 are 7.6 long, which is 96 points: the most one stroke may have.
    for name, end in [("one below the cap", 0.52), ("exactly at the cap", 0.6), ("one over the cap", 0.61), ("far over the cap", 0.99)]:
        points = [[0, 0]]
        for leg in range(7):
            points.append([(leg + 1) % 2, 0])
        points.append([1 - end, 0])
        add(name, [points])

    # Limits at 4. Steps, sideways and down: a stroke so long that 96 points are far apart.
    sideways = []
    down = []
    for leg in range(61):
        sideways.append([10 * (leg % 2), 0])
        down.append([0, 10 * (leg % 2)])
    add("steps over 4 sideways", [sideways])
    add("steps over 4 down", [down])
    add("jumps just inside 4", [[[0, 0], [1, 0]], [[4.99, 3.99], [5.99, 3.99]], [[2, 0], [3, 0]]])
    add("jumps just over 4", [[[0, 0], [1, 0]], [[5.01, 4.01], [6.01, 4.01]], [[2, 0], [3, 0]]])
    add("height just inside 4", [[[0, 0], [1, 0]], [[0, 7.99], [1, 7.99]]])
    add("height just over 4", [[[0, 0], [1, 0]], [[0, 8.01], [1, 8.01]]])
    # Strokes under 15% are left out of the size, so a stroke's edge is never more than
    # 1 / 0.15 / 2 = 3.33 from its middle, and that limit can't be reached.
    wide = [[[0, 0], [20, 0]]]
    tall = [[[0, 0], [0, 20]]]
    for place in range(4):
        wide.append([[place * 4, 5], [place * 4 + 3, 5]])
        tall.append([[5, place * 4], [5, place * 4 + 3]])
    add("as far from the middle as it gets, sideways", wide)
    add("as far from the middle as it gets, down", tall)

    # 21 strokes at the cap are 2,016 points. Dots add one each.
    full = []
    for place in range(21):
        full.append(zigzag(place * 1.5, 0, 9))
    for name, dots in [("exactly 2,048 points", 32), ("2,049 points", 33)]:
        strokes = list(full)
        for place in range(dots):
            strokes.append([[place * 0.7, 3]])
        add(name, strokes)
    add("widened many times", [zigzag(0, 0, 40)], [80, 1.5, 0.25])
    add("as many dots as fit", [[[0, 0]]], [2048, 1, 2])
    add("one dot too many", [[[0, 0]]], [2049, 1, 2])
    add("as many strokes as fit", [[[0, 0], [1, 1]]], [1024, 1.5, 0])
    add("one stroke too many", [[[0, 0], [1, 1]]], [1025, 1.5, 0])
    # At a spacing of 80.8 each has 3 points, and at 101 each has 2. That fits, but over 100 is refused.
    add("fits only when it is too wide", [zigzag(0, 0, 90)], [1000, 1.5, 0])

    # Numbers, but the 32-bit answer wouldn't be one.
    add("too wide for the network", [[[0, 0], [1, 0]], [[1e39, 0]]])
    add("too high for the network", [[[0, 0], [1, 0]], [[0, 1e300]]])
    add("wider than any number", [[[-1.7e308, 0], [1.7e308, 0]]])
    add("so small that its place is endless", [[[1e300, 0], [1e300, 1e-100], [1e300, 2e-100]]])
    return cases


def invented_dense_line(chance):
    """Circles drawn slowly by a hand that shakes, sometimes with a long bar."""
    unit = chance.choice([0.01, 1, 1, 37.5])
    amount = chance.choice([0, 0.25, 0.5, 1, 2])
    strokes = []
    for place in range(chance.randint(1, 8)):
        circle = shaky_circle(chance, place * 90, chance.randint(-30, 30), chance.randint(5, 50),
                              chance.randint(2, 300), amount)
        stroke = []
        for x, y in circle:
            stroke.append([x * unit, y * unit])
        strokes.append(stroke)
    if chance.random() < 0.3:
        strokes.append([[0, 60 * unit], [chance.randint(100, 3000) * unit, 60 * unit]])
    return strokes


def invented_line(chance):
    """Ink that means nothing. Whole numbers, so that exact ties happen often."""
    if chance.random() < 0.3:
        return invented_dense_line(chance)
    strokes = []
    unit = chance.choice([1, 1, 5, 0.1, 0.37])
    left = chance.randint(-500, 500)
    for _ in range(chance.randint(1, 14)):
        kind = chance.random()
        size = chance.choice([3, 10, 20, 20, 40, 100])
        x = left + chance.randint(-10, 10)
        y = chance.randint(-60, 60)
        stroke = [[x * unit, y * unit]]
        if kind < 0.05:
            stroke = []
        elif kind > 0.15:
            for _ in range(chance.randint(1, chance.choice([2, 8, 60]))):
                if chance.random() < 0.8:
                    x += chance.randint(-size, size)
                    y += chance.randint(-size, size)
                stroke.append([x * unit, y * unit])
        strokes.append(stroke)
        left += chance.randint(0, 60)
    return strokes


def copied(case):
    """The strokes, or many copies of them, each moved a step further."""
    if "copies" not in case:
        return case["strokes"]
    strokes = []
    count, across, down = case["copies"]
    for copy in range(count):
        for stroke in case["strokes"]:
            moved = []
            for x, y in stroke:
                moved.append([x + copy * across, y + copy * down])
            strokes.append(moved)
    return strokes


def numbers(rows):
    """32-bit numbers, written as short as they can be."""
    written = []
    for row in rows:
        line = []
        for number in row:
            line.append(float(str(number)))
        written.append(line)
    return written


def answer(original, case, every_row):
    try:
        features, positions = original.prepare(copied(case))
    except ValueError as problem:
        case["error"] = str(problem)
        return
    try:
        original.prepare_to_read(copied(case))
    except original.TooLong as problem:
        # Training takes this line, but a reader must refuse it.
        case["too_long"] = problem.points
    case["points"] = len(features)
    rows = []
    for row in range(len(features)):
        if every_row or len(features) <= 60 or row % 37 == 0 or row == len(features) - 1:
            rows.append(row)
        elif len(features) < 2048 and features[row][2] == 1:
            rows.append(row)
    case["rows"] = rows
    case["features"] = numbers(features[rows])
    case["positions"] = numbers(positions[rows])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("original")
    parser.add_argument("--out", required=True)
    parser.add_argument("--invented", type=int, default=0)
    parser.add_argument("--lines")
    options = parser.parse_args()

    original = load_original(options.original)
    every_row = True
    cases = []
    if options.lines:
        with open(options.lines, encoding="utf-8") as file:
            for count, line in enumerate(file):
                # The name is only a number, so that no message shows a real id.
                cases.append({"name": "line " + str(count + 1), "strokes": json.loads(line)["strokes"]})
    else:
        amount = options.invented
        if amount == 0:
            amount = 12
            every_row = False
            cases = edge_cases()
        for count in range(amount):
            cases.append({"name": "invented " + str(count), "strokes": invented_line(random.Random(count))})

    with open(options.out, "w", encoding="utf-8", newline="\n") as file:
        file.write("[\n")
        for count, case in enumerate(cases):
            answer(original, case, every_row)
            if count > 0:
                file.write(",\n")
            file.write(json.dumps(case, separators=(",", ":")))
        file.write("\n]\n")
    print("wrote", len(cases), "cases with numpy", np.__version__, "to", os.path.basename(options.out))


if __name__ == "__main__":
    main()
