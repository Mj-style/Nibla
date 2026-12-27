"""Checks the test PDF against its list of pages. Usage: python tools/check_pdf.py OUT.pdf

pypdf reads the sizes and words. Then every page is drawn with pdftoppm, which is part
of Poppler, to see that the crosshairs are where the list says.
"""
import collections
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

from PIL import Image
from pypdf import PdfReader


def shown(page):
    box = page.cropbox
    w, h = float(box.width), float(box.height)
    return [h, w] if page.rotation % 180 else [w, h]


def red_near(image, x, y):
    """Whether there is a red crosshair within half a point of (x, y) at 144 dots per inch."""
    x, y = round(x * 2), round(y * 2)
    def red(p):
        if not (0 <= p[0] < image.width and 0 <= p[1] < image.height):
            return False
        r, g, b = image.getpixel(p)
        return r > 150 and g < 170 and b < 170 and r - g > 40
    return (any(red((x + 8, y + d)) for d in (-1, 0, 1)) and any(red((x + d, y + 8)) for d in (-1, 0, 1))
            and not any(red((x + 8, y + d)) for d in (-5, 5)))


def draw(path, want):
    """Draws one page and looks for its crosshairs."""
    n = str(want["page"])
    with tempfile.TemporaryDirectory() as folder:
        subprocess.run(["pdftoppm", "-cropbox", "-r", "144", "-f", n, "-l", n, "-singlefile", "-png",
                        str(path), f"{folder}/p"], check=True)
        image = Image.open(f"{folder}/p.png").convert("RGB")
    bad = [f"page {n} ({want['kind']}): no crosshair at {x}, {y}" for x, y in want["marks"] if not red_near(image, x, y)]
    if [image.width / 2, image.height / 2] != [want["width"], want["height"]]:
        bad.append(f"page {n}: drawn at the wrong size")
    return bad


def main(path):
    if not shutil.which("pdftoppm"):
        sys.exit("pdftoppm is missing. Install Poppler first.")
    path = pathlib.Path(path)
    pages = json.loads(path.with_suffix(".json").read_text(encoding="utf-8"))
    pdf = PdfReader(path)
    bad = []
    if len(pdf.pages) != len(pages) or len(pages) != 500:
        bad.append(f"{len(pdf.pages)} pages in the PDF, {len(pages)} in the list")
    found = collections.defaultdict(list)
    for want, page in zip(pages, pdf.pages):
        n = want["page"]
        if shown(page) != [want["width"], want["height"]]:
            bad.append(f"page {n}: shown at {shown(page)}")
        crop, paper = page.cropbox, page.mediabox
        if crop.left < paper.left or crop.bottom < paper.bottom or crop.right > paper.right or crop.top > paper.top:
            bad.append(f"page {n}: the crop goes past the edge of the paper")
        if len({tuple(mark) for mark in want["marks"]}) != 5:
            bad.append(f"page {n}: should have five crosshairs")
        text = page.extract_text()
        if want["code"] is None and text.strip():
            bad.append(f"page {n}: a scan with text in it")
        for word in set(text.replace(".", " ").split()):
            found[word].append(n)
    for want in pages:
        if want["code"] and found[want["code"]] != [want["page"]]:
            bad.append(f"page {want['page']}: {want['code']} is on pages {found[want['code']]}")
    with ProcessPoolExecutor() as pool:
        for found_wrong in pool.map(draw, [path] * len(pages), pages, chunksize=10):
            bad += found_wrong
    print("\n".join(bad[:40]))
    print(f"{len(pages)} pages read and drawn, {len(bad)} wrong")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main(sys.argv[1])
