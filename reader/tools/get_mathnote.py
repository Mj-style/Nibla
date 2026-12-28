"""Downloads MathNote OCR's trained weights and turns them into one file for Nibla.

    python3 tools/get_mathnote.py             # weights only
    python3 tools/get_mathnote.py --samples   # and its handwriting, as Nibla pages

Needs only Python itself. It runs once on a developer's computer; the app never runs
Python. Everything goes into data/, which git ignores, because the weights
are easy to download again and handwriting stays out of git.
"""

import argparse
import collections
import hashlib
import http.client
import io
import json
import pickle
import struct
import time
import urllib.request
import uuid
import zipfile
from pathlib import Path

SOURCE = "https://raw.githubusercontent.com/YonatanNemtsov/mathnote-ocr/410741ec0b377cc45bd87f0aef3e2d30d8dfbc2c/"
WEIGHTS = SOURCE + "src/mathnote_ocr/weights/"
SAMPLES = SOURCE + "data/shared/tree_handwritten/"
DATA = Path(__file__).resolve().parent.parent / "data"

# Each model, its file, and the file's fingerprint. A changed download is refused.
MODELS = {
    "classifier": ("classifier/v9_combined/checkpoint.pth", "e22865f6a81b230867c43dcbe624c8f6ef91258f731aa998756d73b07f1a942c"),
    "subset": ("tree_subset/mixed_v10/checkpoint.pth", "19c867d19f33652865130b134db527e913739a1cc75fa219c925e5b7130292dc"),
    "whole": ("tree_gnn/mixed_v10/checkpoint.pth", "ee3ddb496fc6f2ccdad00a72f6b3a52671e978a228e0e9f040f068430cf0a638"),
}
RUNS = {
    "run_001": "b48362bb69c25c1590c879e825e28509c8c88886ee11ead9b97dd13da0356da8",
    "run_002": "809254aa9e9757606ab4663649bf409c6e28c6953948026c07b12ce63835414f",
    "run_003": "f48ca56094d285b364e323279a4006939422aa521c310376c18356c7c61c7d67",
}
# Parts of the whole-line model that the reader never asks for.
UNUSED = ("whole.seq_scorer.", "whole.root_edge_mlp.")

# MathNote's samples are 600 pixels wide. A US Letter page is 61200 wide in Nibla.
UNITS_PER_PIXEL = 100


def fetch(url):
    """Tries again after 2, 4, 8 and 16 seconds if the server is busy or the line drops."""
    for wait in (2, 4, 8, 16, None):
        try:
            with urllib.request.urlopen(url, timeout=60) as reply:
                return reply.read()
        except (OSError, http.client.HTTPException) as problem:
            code = getattr(problem, "code", 503)
            if wait is None or (code < 500 and code != 429):
                raise
            print(f"{problem}. Trying again in {wait} seconds.")
            time.sleep(wait)


def download(url, fingerprint):
    data = fetch(url)
    if hashlib.sha256(data).hexdigest() != fingerprint:
        raise SystemExit(f"{url} isn't the file we checked")
    return data


class Tensors(pickle.Unpickler):
    """Reads PyTorch's file format. Pickle files can run code, so this allows only the
    few names that a plain table of numbers needs."""

    def __init__(self, archive):
        self.archive = archive
        self.folder = next(n for n in archive.namelist() if n.endswith("/data.pkl"))[: -len("data.pkl")]
        super().__init__(io.BytesIO(archive.read(self.folder + "data.pkl")))

    def find_class(self, module, name):
        if (module, name) == ("collections", "OrderedDict"):
            return collections.OrderedDict
        if (module, name) == ("torch._utils", "_rebuild_tensor_v2"):
            return self.tensor
        if module == "torch" and name.endswith("Storage"):
            return name
        raise pickle.UnpicklingError(f"{module}.{name} is not allowed")

    def persistent_load(self, key):
        _, kind, number, _, _ = key
        return kind, number

    def tensor(self, storage, offset, shape, strides, *_):
        kind, number = storage
        if kind != "FloatStorage":
            return None
        usual, step = [], 1
        for size in reversed(shape):
            usual.insert(0, step)
            step *= size
        if any(have != want for have, want, size in zip(strides, usual, shape) if size > 1):
            raise ValueError("the numbers aren't stored in order")
        raw = self.archive.read(f"{self.folder}data/{number}")
        return tuple(shape), raw[offset * 4 : (offset + step) * 4]


def load(data):
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        return Tensors(archive).load()


def save_weights():
    tables, labels = {}, None
    for model, (path, fingerprint) in MODELS.items():
        saved = load(download(WEIGHTS + path, fingerprint))
        labels = labels or saved["label_names"]
        for name, table in saved["model_state_dict"].items():
            if not f"{model}.{name}".startswith(UNUSED):
                tables[f"{model}.{name}"] = table
    header, body = {"__metadata__": {"labels": json.dumps(labels), "source": SOURCE}}, b""
    for name, (shape, raw) in tables.items():
        header[name] = {"dtype": "F32", "shape": shape, "data_offsets": [len(body), len(body) + len(raw)]}
        body += raw
    head = json.dumps(header).encode()
    head += b" " * (-len(head) % 8)
    path = DATA / "mathnote.safetensors"
    path.write_bytes(struct.pack("<Q", len(head)) + head + body)
    print(f"{path}: {path.stat().st_size / 1e6:.1f} MB")


def changes(values):
    whole = [round(v * UNITS_PER_PIXEL) for v in values]
    return [whole[0]] + [b - a for a, b in zip(whole, whole[1:])]


def page(sample, name):
    def new_id(what):
        return str(uuid.uuid5(uuid.NAMESPACE_URL, f"{SAMPLES}{name}/{what}"))

    items, times = [], [p["t"] for symbol in sample["symbols"] for s in symbol["strokes"] for p in s]
    for symbol in sample["symbols"]:
        for stroke in filter(None, symbol["strokes"]):
            start = round(stroke[0]["t"])
            t = [max(0, round(p["t"]) - start) for p in stroke]
            points = {"x": changes([p["x"] for p in stroke]), "y": changes([p["y"] for p in stroke])}
            points["t"] = [0] + [max(0, b - a) for a, b in zip(t, t[1:])]
            items.append({
                "kind": "stroke", "id": new_id(f"stroke/{len(items)}"), "tool": "pen", "color": "#1a1a1aff",
                "width": 2 * UNITS_PER_PIXEL, "dash": "solid", "start": start, "points": points,
            })
    line = {
        "id": new_id("line"), "source": "handwritten", "strokes": [i["id"] for i in items],
        "reading": {"latex": sample["latex"]}, "follows": [],
    }
    return {
        "format": "nibla.page", "version": 1, "id": new_id("page"),
        "created": round(min(times)), "changed": round(max(times)),
        "size": {"width": 61200, "height": 79200},
        "paper": {"kind": "plain", "color": "#ffffffff", "pattern": "blank"},
        "items": items, "lines": [line], "hints": [],
    }


def save_samples():
    folder = DATA / "samples" / "mathnote"
    folder.mkdir(parents=True, exist_ok=True)
    count = 0
    for run, fingerprint in RUNS.items():
        lines = download(f"{SAMPLES}{run}/train_strokes.jsonl", fingerprint).decode().splitlines()
        for i, line in enumerate(filter(str.strip, lines)):
            name = f"{run}-{i:03}"
            (folder / f"{name}.json").write_text(json.dumps(page(json.loads(line), name)))
            count += 1
    print(f"{folder}: {count} pages")


if __name__ == "__main__":
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--samples", action="store_true", help="also save MathNote's handwriting as Nibla pages")
    args = options.parse_args()
    DATA.mkdir(exist_ok=True)
    save_weights()
    if args.samples:
        save_samples()
