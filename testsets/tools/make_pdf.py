"""Makes the 500-page PDF for versions 8, 9 and 24. Usage: python tools/make_pdf.py OUT.pdf

It is laid out like a real textbook, with the kinds of page that go wrong in PDF
readers: full-page scans, dense graphs, sideways, rotated and cropped pages, and
several paper sizes. OUT.json lists what each page should look like:

- "width" and "height" as a reader shows the page, in points (1/72 inch), after cropping and rotating
- "code", a word found on no other page, for testing search. Scans have no text, so theirs is null
- "marks", the centers of the printed crosshairs, from the top left of the page as shown.
  Ink drawn on them must still be on them after export

The PDF is 32 MB, so it isn't kept in the repository. The same command always makes the same file.
"""
import hashlib
import io
import json
import math
import pathlib
import random
import sys

from PIL import Image, ImageDraw, ImageFont
from reportlab import rl_config
from reportlab.lib.utils import ImageReader
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

PAGES = 500
VERA = next(p for folder in rl_config.TTFSearchPath if (p := pathlib.Path(folder) / "Vera.ttf").exists())
LETTER, A4, A5, A3 = (612, 792), (595, 842), (420, 595), (842, 1191)
CHAPTERS = ["Lines and slopes", "Quadratics", "Systems of equations", "Matrices", "Limits", "Derivatives", "Integrals",
            "Series", "Vectors", "Surfaces", "Double integrals", "First order equations", "Second order equations",
            "Motion", "Forces", "Energy", "Waves", "Circuits", "Light", "Heat"]
WORDS = ("the slope of a line tells us how fast one value changes when another one does so we move along "
         "it in small steps and add up what we find until only one answer is left to check against the first "
         "equation which should still be true if every sign was carried across with care").split()
CROP = 36


def kind_of(n):
    """Which kind of page number n is. Scans come first, because they are the slowest to draw."""
    if n == 1:
        return "cover"
    if n <= 3:
        return "contents"
    for step, kind in ((10, "scan"), (25, "landscape"), (33, "rotated"), (47, "cropped"), (7, "graph")):
        if n % step == 0:
            return kind
    return "text"


def code_of(n):
    """A made-up word for each page, such as zubikoma."""
    digits = [(n * 7919 + 104729) // 60**k % 60 for k in range(4)]
    return "z" + "".join("bdfgklmnprst"[d // 5] + "aeiou"[d % 5] for d in digits)


def size_of(n, kind):
    if kind == "landscape":
        return LETTER[::-1]
    return {0: A4, 1: A5, 2: A3}.get(n % 90 // 2, LETTER) if kind == "text" and n % 90 < 6 else LETTER


def shown_size(size, kind):
    w, h = size
    if kind == "cropped":
        return w - 2 * CROP, h - 2 * CROP
    return (h, w) if kind == "rotated" else (w, h)


def crosshairs(pdf, size, kind):
    """Five crosshairs. Returns where a reader shows them, measured from the top left."""
    w, h = size
    edge = CROP if kind == "cropped" else 0
    marks = []
    for x, y in [(60, 60), (w - 60, 60), (w / 2, h / 2), (60, h - 60), (w - 60, h - 60)]:
        pdf.setLineWidth(0.5)
        pdf.setStrokeColorRGB(0.8, 0.1, 0.1)
        pdf.line(x - 6, y, x + 6, y)
        pdf.line(x, y - 6, x, y + 6)
        # A page turned 90 degrees clockwise shows its bottom left corner at the top left.
        marks.append([y, x] if kind == "rotated" else [x - edge, h - y - edge])
    return marks


def sentence(rng):
    return " ".join(rng.choice(WORDS) for _ in range(rng.randint(8, 16))).capitalize() + "."


def paragraphs(pdf, rng, x, top, width, bottom, code):
    pdf.setFont("Vera", 9.5)
    pdf.setFillColorRGB(0.1, 0.1, 0.1)
    y, line = top, f"This page is about {code}. "
    while y > bottom:
        while pdfmetrics.stringWidth(line, "Vera", 9.5) < width * 1.2:
            line += sentence(rng) + " "
        cut = len(line)
        while pdfmetrics.stringWidth(line[:cut], "Vera", 9.5) > width:
            cut = line.rindex(" ", 0, cut)
        pdf.drawString(x, y, line[:cut])
        line = line[cut:].lstrip()
        y -= 14
        if rng.random() < 0.06:
            a, b, c = (rng.randint(2, 9) for _ in range(3))
            pdf.setFont("VeraIt", 11)
            pdf.drawString(x + width / 4, y - 8, f"{a}x² − {b}x + {c} = 0")
            pdf.setFont("Vera", 9.5)
            y -= 32


def graph(pdf, rng, x, y, w, h):
    """A dense drawing: 12 curves of 400 pieces each."""
    pdf.setLineWidth(0.3)
    pdf.setStrokeColorRGB(0.8, 0.8, 0.8)
    pdf.grid([x + w * k / 20 for k in range(21)], [y + h * k / 20 for k in range(21)])
    for c in range(12):
        a, b, p = rng.uniform(0.1, 0.45), rng.uniform(1, 6), rng.uniform(0, 6)
        pdf.setStrokeColorRGB(c / 12, 0.3, 1 - c / 12)
        path = pdf.beginPath()
        path.moveTo(x, y + h * (0.5 + a * math.sin(p)))
        for k in range(1, 401):
            t = k / 400
            path.lineTo(x + w * t, y + h * (0.5 + a * math.sin(b * 6.283 * t + p) * math.cos(3 * t)))
        pdf.drawPath(path)


def scan(rng, n):
    """A grainy, slightly crooked photo of a printed page at 200 dots per inch."""
    w, h = 1700, 2200
    page = Image.new("L", (w, h), 238)
    draw = ImageDraw.Draw(page)
    font = ImageFont.truetype(VERA, 27)
    for k in range(38):
        draw.text((190, 200 + k * 48), sentence(rng)[:74], fill=45, font=font)
    draw.text((760, 2090), f"scan {n}", fill=45, font=font)
    page = page.rotate(rng.uniform(-1.2, 1.2), Image.Resampling.BILINEAR, fillcolor=225)
    grain = Image.frombytes("L", (w // 2, h // 2), rng.randbytes(w * h // 4)).resize((w, h))
    out = io.BytesIO()
    Image.blend(page, grain, 0.09).save(out, "JPEG", quality=62)
    out.seek(0)
    return ImageReader(out)


def main(out):
    out = pathlib.Path(out)
    pdfmetrics.registerFont(TTFont("Vera", "Vera.ttf"))
    pdfmetrics.registerFont(TTFont("VeraIt", "VeraIt.ttf"))
    pdfmetrics.registerFont(TTFont("VeraBd", "VeraBd.ttf"))
    pdf = Canvas(str(out), pageCompression=1, invariant=1)
    pdf.setTitle("Nibla test book")
    pdf.setAuthor("Nibla test sets")
    listing = []
    per_chapter = (PAGES - 3) // len(CHAPTERS) + 1
    for n in range(1, PAGES + 1):
        rng = random.Random(n)
        kind, code = kind_of(n), code_of(n)
        size = size_of(n, kind)
        w, h = size
        # ReportLab swaps the two sides of a rotated page when it saves, so hand them over swapped.
        pdf.setPageSize(size[::-1] if kind == "rotated" else size)
        pdf.setPageRotation(90 if kind == "rotated" else 0)
        pdf.setCropBox((CROP, CROP, w - CROP, h - CROP) if kind == "cropped" else (0, 0, w, h))
        chapter, first = divmod(n - 4, per_chapter)
        if n > 3 and first == 0:
            pdf.bookmarkPage(f"chapter{chapter}")
            pdf.addOutlineEntry(f"{chapter + 1}. {CHAPTERS[chapter]}", f"chapter{chapter}", 0)
        if kind == "scan":
            pdf.drawImage(scan(rng, n), 0, 0, w, h)
            code = None
        elif kind == "contents":
            pdf.setFont("VeraBd", 16)
            pdf.drawString(90, h - 100, "Contents")
            pdf.setFont("Vera", 11)
            half = len(CHAPTERS) // 2
            for k in range((n - 2) * half, (n - 1) * half):
                y = h - 140 - (k % half) * 26
                pdf.drawString(90, y, f"{k + 1}. {CHAPTERS[k]}")
                pdf.drawRightString(w - 90, y, str(4 + k * per_chapter))
                pdf.linkRect("", f"chapter{k}", (90, y - 4, w - 90, y + 12), Border="[0 0 0]")
            pdf.drawString(90, 80, code)
        else:
            pdf.setFillColorRGB(0.1, 0.1, 0.1)
            pdf.setFont("VeraBd", 15 if kind != "cover" else 28)
            title = "Nibla test book" if kind == "cover" else CHAPTERS[chapter]
            pdf.drawString(90, h - 100, title)
            floor = 100
            if kind == "graph":
                floor = h / 2 + 10
                graph(pdf, rng, 90, 90, w - 180, h / 2 - 110)
            paragraphs(pdf, rng, 90, h - 130, w - 180, floor, code)
        marks = crosshairs(pdf, size, kind)
        pdf.setFillColorRGB(0.3, 0.3, 0.3)
        pdf.setFont("Vera", 9)
        if kind != "scan":
            pdf.drawCentredString(w / 2, 60, str(n))
        pdf.showPage()
        shown = shown_size(size, kind)
        listing.append({"page": n, "kind": kind, "width": shown[0], "height": shown[1], "code": code, "marks": marks})
    pdf.save()
    out.with_suffix(".json").write_text(
        "[\n" + ",\n".join(map(json.dumps, listing)) + "\n]\n", encoding="utf-8", newline="\n")
    data = out.read_bytes()
    print(f"{out}: {PAGES} pages, {len(data) / 1e6:.1f} MB, sha256 {hashlib.sha256(data).hexdigest()}")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else sys.exit(__doc__))
