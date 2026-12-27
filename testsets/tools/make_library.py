"""Makes a big library for versions 5, 15 and 24. Usage: python tools/make_library.py OUT_DIR [--pages 100000]

It writes:

- library.json: folders inside folders, notebooks, tags, stars, trash, and the order of pages
- pages-000.jsonl.gz and so on: one page per line, in the shared page format (formats/README.md)
- pdf-text.jsonl.gz: the words on each PDF page. The PDFs themselves don't exist, because
  100,000 real pages would take gigabytes, so give this text straight to the search index
- searches.json: searches, and exactly which pages they must find

Something is in the trash if it, its notebook or any folder around it was thrown away.

It covers the awkward cases too: an empty notebook, an empty folder, two notebooks with the
same name, titles in other alphabets, endless whiteboards, and a 200-page notebook full of
ink (shorter in libraries under 2,000 pages). Most other pages have only a little ink. About
1 in 100 is a full page of handwriting.

The same command always makes the same library.
"""
import argparse
import collections
import gzip
import hashlib
import itertools
import json
import math
import pathlib
import random
import re
from concurrent.futures import ProcessPoolExecutor

SEED = 7
START = 1_700_000_000_000  # milliseconds since 1970
PAGES_PER_FILE = 10_000
COURSES = ["Linear algebra", "Calculus 2", "Calculus 3", "Differential equations", "Physics", "Statics", "Chemistry"]
KINDS = ["Lecture", "Homework", "Lab", "Exam review", "Reading", "Practice", "Summary"]
ODD_TITLES = ["Ünïcode Übung", "数学ノート", "Матрицы", "حساب", "Notes 🙂", "a/b: \"quoted\" & <odd>", "   spaces   ",
              "Very long title " * 12]
TAGS = ["exam", "todo", "formula", "review", "lab", "group", "important"]
COLORS = ["#1a1a1aff", "#1f4fd8ff", "#c0392bff", "#1e8449ff", "#7d3c98ff"]
MATH = [["2(x-3)=10", "2x-6=10", "2x=16", "x=8"], ["x^{2}=9", "x=3\\lor x=-3"],
        ["\\int x^{2}\\,dx", "=\\frac{1}{3}x^{3}+C"], ["y=2x+3"]]
LETTER = {"width": 61200, "height": 79200}


def made_up_words(count):
    """Words that look real, in a fixed order. Early ones are used far more often, as in real text."""
    rng, words = random.Random(SEED), []
    seen = set()
    while len(words) < count:
        w = "".join(rng.choice("bcdfglmnprstv") + rng.choice("aeiou") for _ in range(rng.randint(2, 4)))
        if w not in seen:
            seen.add(w)
            words.append(w)
    return words


WORDS = made_up_words(20_000)
WEIGHTS = list(itertools.accumulate(1 / (k + 3) for k in range(len(WORDS))))


def text(rng, n):
    return " ".join(rng.choices(WORDS, cum_weights=WEIGHTS, k=n))


def printed(rng, n):
    """Text as a book has it: capitals, commas, full stops and now and then an accent or a hyphen."""
    out = []
    for w in text(rng, n).split():
        r = rng.random()
        if not out or out[-1].endswith("."):
            w = w.capitalize()
        elif r < 0.02:
            w = w.upper()
        elif r < 0.03:
            w = w.replace("e", "\u00e9").replace("o", "\u00f6")
        out.append(w + (rng.choice((",", ",", ".", ";")) if r > 0.85 else ""))
    return " ".join(out)


def rare_word(k):
    """A word that is on one PDF page only."""
    return "qu" + "".join("bdfgklmnpr"[int(d)] + "aeiou"[int(d) // 2] for d in str(k))


def new_id(rng):
    h = f"{rng.getrandbits(128):032x}"
    return f"{h[:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:]}"


def stroke(rng, x, y, start):
    """A short pen stroke, saved as the first value and then the differences."""
    n = rng.randint(12, 60)
    angle, xs, ys, ts, force = rng.uniform(0, 6.3), [x], [y], [0], [rng.randint(200, 500)]
    for _ in range(n):
        angle += rng.gauss(0, 0.35)
        speed = rng.uniform(60, 140)
        xs.append(round(speed * math.cos(angle)))
        ys.append(round(speed * math.sin(angle)))
        ts.append(rng.choice((4, 4, 4, 5)))
        force.append(rng.randint(-3, 3))
    return {"kind": "stroke", "id": new_id(rng), "tool": "pen", "color": rng.choice(COLORS), "width": 150,
            "dash": "solid", "start": start, "points": {"x": xs, "y": ys, "t": ts, "force": force}}


def make_page(rng, paper, dense, board):
    created = START + rng.randrange(80_000_000_000)
    items, lines = [], []
    many = rng.randint(280, 420) if dense else rng.choice((0, 0, 1, 2, 3))
    for k in range(many):
        x, y = (6000 + k % 30 * 1700, 7000 + k // 30 * 4800) if dense else (rng.randint(5000, 55000), rng.randint(5000, 73000))
        if board:
            x, y = x - 200_000, y - 150_000
        items.append(stroke(rng, x, y, created + k * 400))
    if rng.random() < 0.05:
        previous = None
        for k, latex in enumerate(rng.choice(MATH)):
            line = {"id": new_id(rng), "source": "typed",
                    "place": {"x": 7200, "y": 9000 + 3000 * k, "size": 1800, "color": COLORS[0]},
                    "reading": {"latex": latex}, "follows": [{"line": previous}] if previous else []}
            previous = line["id"]
            lines.append(line)
            items.append({"kind": "line", "line": previous})
    page = {"format": "nibla.page", "version": 1, "id": new_id(rng), "created": created,
            "changed": created + rng.randrange(10_000_000), "size": None if board else LETTER, "paper": paper}
    if rng.random() < 0.02:
        page["bookmark"] = {"note": text(rng, rng.randint(2, 8)) if rng.random() < 0.8 else ""}
    return {**page, "items": items, "lines": lines, "hints": []}


def plain_paper(rng):
    pattern = rng.choice(["blank", "lined", "grid", "dotted", "dotted"])
    dark = rng.random() < 0.2
    paper = {"kind": "plain", "color": "#000000ff" if dark else "#fffdf8ff", "pattern": pattern}
    if pattern != "blank":
        paper |= {"patternColor": "#444444ff" if dark else "#c8c4bcff", "spacing": 1417}
    return paper


def make_notebook(plan):
    """All pages of one notebook, as text ready to save."""
    rng = random.Random(f"{SEED}-{plan['id']}")
    paper = plain_paper(rng)
    pages, pdf = [], []
    for n in range(1, plan["length"] + 1):
        if plan["file"]:
            paper = {"kind": "file", "file": plan["file"], "page": n}
            pdf.append({"file": plan["file"], "page": n, "text": printed(rng, rng.randint(120, 320))})
        pages.append(make_page(rng, paper, plan["full"] or rng.random() < 0.008, plan["board"]))
    return plan, pages, pdf, [rng.random() < 0.01 for _ in pages], [rng.random() < 0.005 for _ in pages]


def plan_library(total):
    """Folders and notebooks, before any page is made."""
    rng = random.Random(SEED)
    folders = []
    for year in range(1, 5):
        top = {"id": new_id(rng), "name": f"Year {year}", "color": COLORS[year % 5], "parent": None}
        folders.append(top)
        for course in COURSES:
            parent = {"id": new_id(rng), "name": course, "color": rng.choice(COLORS), "parent": top["id"]}
            folders.append(parent)
            for week in range(1, 5):
                folders.append({"id": new_id(rng), "name": f"Unit {week}", "color": rng.choice(COLORS), "parent": parent["id"]})
    for depth in range(1, 7):  # a chain of folders, each inside the last
        folders.append({"id": new_id(rng), "name": f"Level {depth}", "color": COLORS[0],
                        "parent": folders[-1]["id"] if depth > 1 else None})
    folders.append({"id": new_id(rng), "name": "Empty folder", "color": COLORS[1], "parent": None})
    for f in folders:
        f["trashed"] = False
    # One folder with folders inside it, thrown away whole.
    next(f for f in folders if f["name"] == "Chemistry")["trashed"] = True
    homes = [f["id"] for f in folders[:-1]] + [None]

    def notebook(title, length, **more):
        return {"id": new_id(rng), "title": title, "folder": rng.choice(homes), "tags": [], "starred": False,
                "trashed": False, "file": None, "full": False, "board": False, "length": length, **more}

    books = [notebook("Empty notebook", 0), notebook("Full of ink", min(200, total // 10), full=True)]
    books += [notebook(t, 2) for t in ODD_TITLES] + [notebook("Same name", 3), notebook("Same name", 3)]
    left = total - sum(b["length"] for b in books)
    while left:
        length = min(left, rng.choice((1, 4, 12, 30, 60, 120, 250, 500)))
        left -= length
        pdf = rng.random() < 0.4
        title = f"{rng.choice(COURSES)} {rng.choice(KINDS).lower()} {rng.randint(1, 40)}"
        if rng.random() < 0.5:
            title += f": {text(rng, 2)}"
        b = notebook(title, length, tags=sorted(rng.sample(TAGS, rng.choice((0, 0, 1, 2)))), starred=rng.random() < 0.05,
                     trashed=rng.random() < 0.03, board=not pdf and length < 5)
        b["file"] = hashlib.sha256(b["id"].encode()).hexdigest() if pdf else None
        books.append(b)
    return folders, books


def words_of(s):
    return set(re.findall(r"\w+", s.lower()))


class Index:
    """The slow, obvious way to search, used to write the expected results."""

    def __init__(self):
        self.places = collections.defaultdict(list)

    def add(self, where, what, trashed):
        for w in words_of(what):
            self.places[w].append((where, trashed))

    def find(self, query):
        lists = [dict(self.places.get(w, ())) for w in query.lower().split()]
        hits = set(lists[0]).intersection(*lists[1:]) if lists else set()
        return sorted(h for h in hits if not lists[0][h]), sorted(h for h in hits if lists[0][h])


def make_searches(index, rng):
    """Searches from very common words to ones that find nothing."""
    by_count = sorted((len(v), w) for w, v in index.places.items() if w.isascii() and w.isalpha())
    picks = {"one": [w for n, w in by_count if n == 1], "some": [w for n, w in by_count if 5 <= n <= 60],
             "many": [w for n, w in by_count if 300 <= n <= 3000], "very many": [w for n, w in by_count[-20:]]}
    queries = [(kind, w) for kind, words in picks.items() for w in rng.sample(words, min(20, len(words)))]
    rare = [w for n, w in by_count if n == 1 and w.startswith("qu")]
    queries += [("one page of a PDF", w) for w in rng.sample(rare, min(20, len(rare)))]
    queries += [("two words", f"{a} {b}") for a, b in zip(rng.choices(WORDS[:300], k=20), rng.choices(WORDS[:2000], k=20))]
    queries += [("title", t) for t in ("Übung", "матрицы", "数学ノート", "FULL OF INK", "same name")]
    queries += [("nothing", w) for w in ("zzqqxx", "wxyzzy", "qqqq")]
    out = []
    for kind, q in queries:
        found, trashed = index.find(q)
        out.append({"kind": kind, "search": q, "count": len(found), "in_trash": len(trashed),
                    # A long list is checked by its fingerprint: the SHA-256 of its ids, one per line.
                    **({"finds": found} if len(found) <= 100 else
                       {"fingerprint": hashlib.sha256("\n".join(found).encode()).hexdigest()})})
    return out


def dump(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def main():
    args = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    args.add_argument("out", type=pathlib.Path)
    args.add_argument("--pages", type=int, default=100_000)
    args = args.parse_args()
    if args.pages < 100:
        raise SystemExit("--pages must be at least 100")
    args.out.mkdir(parents=True, exist_ok=True)
    for old in args.out.glob("pages-*.jsonl.gz"):  # left over from a bigger run
        old.unlink()
    folders, plans = plan_library(args.pages)
    index, books, count, out = Index(), [], 0, None
    starred, thrown, pdf_count = [], [], 0
    above = {f["id"]: f for f in folders}

    def in_trash(folder):
        return folder is not None and (above[folder]["trashed"] or in_trash(above[folder]["parent"]))

    # mtime=0 keeps the date out of the file, so the same command makes the same bytes.
    def open_file(name):
        return gzip.GzipFile(args.out / name, "wb", compresslevel=3, mtime=0)

    with ProcessPoolExecutor() as pool, open_file("pdf-text.jsonl.gz") as pdf_out:
        for plan, pages, pdf, stars, trash in pool.map(make_notebook, plans, chunksize=4):
            gone = plan["trashed"] or in_trash(plan["folder"])
            for k, page in enumerate(pages):
                starred += [page["id"]] * stars[k]
                thrown += [page["id"]] * trash[k]
                if count % PAGES_PER_FILE == 0:
                    if out:
                        out.close()
                    out = open_file(f"pages-{count // PAGES_PER_FILE:03}.jsonl.gz")
                out.write((dump(page) + "\n").encode())
                count += 1
                if pdf:
                    if pdf_count % 100 == 0:
                        pdf[k]["text"] += f" {rare_word(pdf_count)}."
                    pdf_count += 1
                    pdf_out.write((dump(pdf[k]) + "\n").encode())
                where = f"page {page['id']}"
                index.add(where, " ".join([pdf[k]["text"] if pdf else "", page.get("bookmark", {}).get("note", "")]),
                          gone or trash[k])
            index.add(f"notebook {plan['id']}", plan["title"], gone)
            books.append({k: plan[k] for k in ("id", "title", "folder", "tags", "starred", "trashed", "file")}
                         | {"pages": [p["id"] for p in pages]})
    if out:
        out.close()
    (args.out / "library.json").write_text(
        dump({"folders": folders, "notebooks": books, "starred_pages": starred, "trashed_pages": thrown}), encoding="utf-8")
    searches = make_searches(index, random.Random(SEED))
    (args.out / "searches.json").write_text(
        "[\n" + ",\n".join(map(dump, searches)) + "\n]\n", encoding="utf-8", newline="\n")
    size = sum(f.stat().st_size for f in args.out.iterdir()) / 1e6
    print(f"{args.out}: {count} pages, {len(books)} notebooks, {len(folders)} folders, {len(searches)} searches, {size:.0f} MB")


if __name__ == "__main__":
    main()
