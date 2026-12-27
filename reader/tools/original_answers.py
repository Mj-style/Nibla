"""Asks the original Python MathNote to read the samples, and saves its answers.

    pip install mathnote-ocr==0.2.1       # at commit 410741e, with PyTorch
    python3 tools/get_mathnote.py --samples
    python3 tools/original_answers.py

`tests/same_as_original.rs` checks that the Rust version still gives the same answers.
Only the LaTeX is saved, never the handwriting.
"""

import itertools
import json
from pathlib import Path

from mathnote_ocr import MathOCR

HERE = Path(__file__).resolve().parent.parent


def main():
    reader, answers = MathOCR(), {}
    for path in sorted((HERE / "data/samples/mathnote").glob("*.json")):
        page = json.loads(path.read_text())
        strokes = [
            [(x / 100, y / 100) for x, y in zip(*(itertools.accumulate(item["points"][c]) for c in "xy"))]
            for item in page["items"]
        ]
        answers[path.stem] = reader.detect(strokes).latex
    (HERE / "tests/original_answers.json").write_text(json.dumps(answers, indent=1) + "\n")
    print(f"{len(answers)} answers")


if __name__ == "__main__":
    main()
