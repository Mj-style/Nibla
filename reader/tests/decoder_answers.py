"""Writes the answers that src/nibla/decoder.rs and beam.rs are compared with, by running
the original.

    python -B decoder_answers.py MODEL_FOLDER --out tests

MODEL_FOLDER holds the original net.py, ink.py and decoding.py. It isn't in this repository.
This form makes the two committed files: a tiny network with random numbers, and how it reads
random scribbles. Nothing in them was trained, and nobody's handwriting is in them.

To compare the real network on your own computer, give its weights and some lines:

    python -B decoder_answers.py MODEL_FOLDER --out FOLDER --weights W.safetensors --lines LINES.JSONL

    DECODER_WEIGHTS=W.safetensors DECODER_ANSWERS=FOLDER/decoder_answers.json \\
        cargo test --release --lib as_pytorch -- --nocapture

Never commit files made that way. They hold trained weights or handwriting.
"""

import argparse
import json
import os
import sys

import numpy as np
import torch
from safetensors.torch import save_file

from encoder_answers import saved_network

TINY = {"width": 16, "heads": 4, "encoder_layers": 1, "decoder_layers": 2, "inner": 24, "dropout": 0.1}
TOKENS = ["<pad>", "<s>", "</s>", "1", "2", "3", "4", "5", "6", "x", "y", "+", "-", "=", "{", "}", "^", "\\frac"]
# Chosen because its readings are of many lengths.
SEED = 18
PAD = 0
START = 1
END = 2
# How many strokes each scribble has.
TINY_LINES = [1, 1, 2, 3, 4, 6, 8, 10, 12, 16, 20, 30]
# Every layer is compared only for some lines, because those numbers take much room.
TINY_WATCHED = 4
REAL_WATCHED = 50


def tiny_network(net):
    torch.manual_seed(SEED)
    model = net.LineReader(TINY, len(TOKENS))
    with torch.no_grad():
        for name, table in model.named_parameters():
            if "norm" in name:
                # These start as exactly 1 and 0, which would hide mistakes.
                table.add_(torch.randn(table.shape) * 0.3)
            elif name.endswith("weight") and not name.startswith("encoder."):
                # Otherwise all tokens are about as likely, and every reading looks the same.
                table.mul_(3)
        # Training teaches a network to never write these two. The original doesn't forbid it.
        model.out.bias[PAD] = -40
        model.out.bias[START] = -40
        for table in model.parameters():
            # Half the size, and the app's weights may be 16-bit too.
            table.copy_(table.half().float())
    return model.eval()


def save_tiny(model, path):
    tables = {}
    for name, table in model.state_dict().items():
        tables[name] = table.half().contiguous()
    about = {"kind": "lines", "sizes": TINY, "names": TOKENS}
    save_file(tables, path, metadata={"nibla": json.dumps(about, sort_keys=True)})


def scribbles():
    """Random walks, side by side."""
    random = np.random.default_rng(6)
    lines = []
    for strokes in TINY_LINES:
        line = []
        for number in range(strokes):
            steps = random.normal(0, 2, (int(random.integers(2, 12)), 2))
            walk = np.cumsum(steps, axis=0) + np.array([number * 9, 0])
            line.append(np.round(walk, 1).tolist())
        lines.append(line)
    return lines


def real_lines(path):
    lines = []
    with open(path, encoding="utf-8") as file:
        for text in file:
            record = json.loads(text)
            if record.get("split") not in ("train", "dev"):
                raise SystemExit("only lines that say train or dev may be used")
            line = []
            for stroke in record["strokes"]:
                points = []
                for point in stroke:
                    points.append([point[0], point[1]])
                line.append(points)
            lines.append(line)
    return lines


def to_tensors(ink, strokes):
    features, positions = ink.prepare(strokes)
    points = len(features)
    # Zeros up to a multiple of 32, as the original does for one line.
    length = (points + 31) // 32 * 32
    wide_features = np.zeros((1, length, features.shape[1]), dtype=np.float32)
    wide_positions = np.zeros((1, length, 2), dtype=np.float32)
    wide_features[0, :points] = features
    wide_positions[0, :points] = positions
    return torch.from_numpy(wide_features), torch.from_numpy(wide_positions), torch.tensor([points])


def short(table):
    """Rows of numbers, with as many digits as 32 bits can hold."""
    rows = []
    for row in table.tolist():
        numbers = []
        for number in row:
            numbers.append(float("%.8g" % number))
        rows.append(numbers)
    return rows


def every_layer(model, tensors, numbers):
    """What each layer of the decoder answers, one row per token, if it is given these tokens."""
    kept = {}

    def keep_as(name):
        def keep(part, given, answer):
            if isinstance(answer, tuple):
                # A layer also gives its keys and values.
                answer = answer[0]
            kept[name] = short(answer[0])
        return keep

    parts = {"start": model.drop, "norm": model.norm, "out": model.out}
    for number, layer in enumerate(model.layers):
        parts["layer%d" % number] = layer
    hooks = []
    for name, part in parts.items():
        hooks.append(part.register_forward_hook(keep_as(name)))
    model(*tensors, torch.tensor([[START] + numbers]))
    for hook in hooks:
        hook.remove()
    return kept


def answer_for(model, decoding, ink, strokes, watched):
    tensors = to_tensors(ink, strokes)
    candidates = []
    for numbers, chances, score in decoding.beam(model, *tensors):
        candidates.append({"numbers": numbers, "chances": chances, "score": score})
    answer = {"strokes": strokes, "candidates": candidates}
    if watched:
        answer["layers"] = every_layer(model, tensors, candidates[0]["numbers"])
    return answer


def tiny_answers(model, decoding, ink):
    lines = scribbles()
    answers = []
    for number, strokes in enumerate(lines):
        answers.append(answer_for(model, decoding, ink, strokes, number < TINY_WATCHED))
    # The same network, made to stop at once, and to never stop.
    usual = model.out.bias[END].item()
    for push in [1000, -1000]:
        model.out.bias[END] = push
        for strokes in [lines[0], lines[5]]:
            answer = answer_for(model, decoding, ink, strokes, False)
            answer["end_bias"] = push
            answers.append(answer)
    model.out.bias[END] = usual
    return answers


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("model_folder")
    parser.add_argument("--out", required=True)
    parser.add_argument("--weights")
    parser.add_argument("--lines")
    options = parser.parse_args()
    if (options.weights is None) != (options.lines is None):
        raise SystemExit("give both --weights and --lines, or neither")
    torch.set_num_threads(2)
    sys.path.insert(0, options.model_folder)
    import decoding
    import ink
    import net

    with torch.no_grad():
        if options.weights is None:
            model = tiny_network(net)
            save_tiny(model, os.path.join(options.out, "decoder_tiny.safetensors"))
            answers = tiny_answers(model, decoding, ink)
        else:
            model = saved_network(net, options.weights)
            lines = real_lines(options.lines)
            every = max(1, len(lines) // REAL_WATCHED)
            answers = []
            for number, strokes in enumerate(lines):
                answers.append(answer_for(model, decoding, ink, strokes, number % every == 0))
    path = os.path.join(options.out, "decoder_answers.json")
    with open(path, "w", encoding="utf-8", newline="\n") as file:
        # One line of ink per line of the file.
        rows = []
        for answer in answers:
            rows.append(json.dumps(answer, separators=(",", ":")))
        file.write("[\n" + ",\n".join(rows) + "\n]\n")
    print("wrote", len(answers), "lines to", path)


if __name__ == "__main__":
    main()
