"""The drawings the core is tested on are the ones this program makes."""
import json
from collections import Counter

import pytest

import make_shapes


def saved(name):
    drawings = []
    with open(make_shapes.OUT / name, encoding="utf-8") as file:
        for line in file:
            drawings.append(json.loads(line))
    return drawings


@pytest.mark.parametrize("name, seed, other", [("tune.jsonl", 1, False), ("check.jsonl", 2, True)])
def test_saved_drawings_can_be_made_again(name, seed, other):
    old = saved(name)
    new = make_shapes.make(seed, other)
    assert len(old) == len(new)
    for i in range(len(old)):
        assert old[i] == new[i], f"drawing {i} of {name}"


@pytest.mark.parametrize("name", ["tune.jsonl", "check.jsonl"])
def test_each_set_has_the_promised_drawings(name):
    drawings = saved(name)
    groups = Counter()
    kinds = Counter()
    written = set()
    for drawing in drawings:
        groups[drawing["group"]] += 1
        if drawing["group"] == "shapes":
            kinds[drawing["kind"]] += 1
        else:
            assert drawing["kind"] == "none"
        if drawing["group"] == "letters":
            written.add(drawing["what"])
    assert groups == {"shapes": 100, "letters": 200, "big-letters": 200, "others": 100, "tiny": 20, "signs": 200}
    assert set(kinds) == set(make_shapes.KINDS)
    assert min(kinds.values()) >= 16
    assert written == set("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz")


def test_the_two_sets_share_no_drawing():
    first = set()
    for drawing in saved("tune.jsonl"):
        first.add(json.dumps(drawing["strokes"]))
    for drawing in saved("check.jsonl"):
        assert json.dumps(drawing["strokes"]) not in first


def test_a_shakier_hand_strays_farther(monkeypatch):
    path = [(0, 0), (10000, 0)]
    strayed = []
    for shake in [1, 3]:
        monkeypatch.setattr(make_shapes.Hand, "shakier", shake)
        hand = make_shapes.Hand(make_shapes.random.Random("one hand"), False)
        farthest = 0
        for x, y in hand.draw(path, 10000):
            farthest = max(farthest, abs(y))
        strayed.append(farthest)
    assert strayed[1] > strayed[0] * 2
