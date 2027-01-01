"""Writes the answers that src/nibla/encoder.rs is compared with, by running the original.

    python -B encoder_answers.py MODEL_FOLDER --out tests

MODEL_FOLDER holds the original net.py and ink.py. It isn't in this repository. This form
makes the two committed files: a tiny network with random numbers, and what each of its
layers answers to random input. Nothing in them was trained, and nobody's handwriting is
in them.

To compare the real network on your own computer, give its 16-bit weights and some lines:

    python -B encoder_answers.py MODEL_FOLDER --out FOLDER --weights W.safetensors --lines LINES.JSONL

    ENCODER_WEIGHTS=W.safetensors ENCODER_ANSWERS=FOLDER/encoder_answers.safetensors \\
        cargo test --release --lib same_numbers -- --nocapture

Never commit files made that way. They hold trained weights or handwriting.
"""

import argparse
import json
import os
import sys

import numpy as np
import torch
import torch.nn.functional as F
from safetensors import safe_open
from safetensors.torch import save_file

TINY = {"width": 16, "heads": 4, "encoder_layers": 6, "decoder_layers": 1, "inner": 24, "dropout": 0.1}
TOKENS = ["<pad>", "<s>", "</s>", "1", "2", "+", "x"]
# The padding touches the last frame if the line ends 0, 29, 30 or 31 points after a
# multiple of 32. 1 is the shortest line, and 2048 the longest.
TINY_LENGTHS = [1, 2, 28, 29, 30, 31, 32, 33, 64, 2048]
MOST_ROWS = 12


def tiny_network(net):
    torch.manual_seed(3)
    model = net.LineReader(TINY, len(TOKENS))
    with torch.no_grad():
        for name, table in model.named_parameters():
            if "norm" in name:
                # These start as exactly 1 and 0, which would hide mistakes.
                table.add_(torch.randn(table.shape) * 0.3)
            # The app's weights are 16-bit, so these are too.
            table.copy_(table.half().float())
    return model.eval()


def save_tiny(model, path):
    tables = {}
    for name, table in model.state_dict().items():
        if name.startswith("encoder.") or name.startswith("ctc."):
            tables[name] = table.half().contiguous()
    about = {"kind": "lines", "sizes": TINY, "names": TOKENS}
    save_file(tables, path, metadata={"nibla": json.dumps(about, sort_keys=True)})


def tiny_lines():
    random = np.random.default_rng(4)
    lines = []
    for length in TINY_LENGTHS:
        features = random.uniform(-4, 4, (length, 9))
        across = np.sort(random.uniform(0, 60, length))
        down = random.uniform(-3, 3, length)
        positions = np.stack([across, down], axis=1)
        # 16-bit numbers, to keep the file small.
        lines.append((features.astype(np.float16).astype(np.float32),
                      positions.astype(np.float16).astype(np.float32)))
    return lines


def saved_network(net, path):
    weights = {}
    with safe_open(path, "pt") as file:
        about = json.loads(file.metadata()["nibla"])
        for name in file.keys():
            weights[name] = file.get_tensor(name).float()
    model = net.LineReader(about["sizes"], len(about["names"]))
    model.load_state_dict(weights)
    return model.eval()


def real_lines(ink, path, most):
    """The shortest and longest lines, those whose last frame sees padding, and some others."""
    prepared = []
    with open(path, encoding="utf-8") as file:
        for text in file:
            record = json.loads(text)
            if record.get("split") not in ("train", "dev"):
                raise SystemExit("only lines that say train or dev may be used")
            prepared.append(ink.prepare(record["strokes"]))
    prepared.sort(key=lambda line: len(line[0]))
    chosen = {0, len(prepared) - 1}
    for rest in [0, 29, 30, 31]:
        found = 0
        for place, line in enumerate(prepared):
            if len(line[0]) % 32 == rest and found < 5:
                chosen.add(place)
                found += 1
    for place in np.linspace(0, len(prepared) - 1, most - len(chosen)).astype(int):
        chosen.add(int(place))
    lines = []
    for place in sorted(chosen):
        lines.append(prepared[place])
    return lines


def every_layer(model, features, positions):
    """What each layer answers, one row per frame (two per frame after the first convolution)."""
    kept = {}

    def keep_as(name):
        def keep(part, given, answer):
            kept[name] = answer[0]
        return keep

    encoder = model.encoder
    parts = {"conv1": encoder.conv1, "conv2": encoder.conv2, "start": encoder.drop, "norm": encoder.norm}
    for number, layer in enumerate(encoder.layers):
        parts["layer%d" % number] = layer
    hooks = []
    for name, part in parts.items():
        hooks.append(part.register_forward_hook(keep_as(name)))
    points = len(features)
    # The same padding as in training: zeros, up to a multiple of 32.
    length = (points + 31) // 32 * 32
    wide_features = np.zeros((1, length, features.shape[1]), dtype=np.float32)
    wide_positions = np.zeros((1, length, 2), dtype=np.float32)
    wide_features[0, :points] = features
    wide_positions[0, :points] = positions
    with torch.no_grad():
        encoded, _ = encoder(torch.from_numpy(wide_features), torch.from_numpy(wide_positions),
                             torch.tensor([points]))
        kept["ctc"] = model.ctc(encoded)[0]
    for hook in hooks:
        hook.remove()
    for name in ["conv1", "conv2"]:
        kept[name] = F.gelu(kept[name]).T
    return kept


def save_answers(model, lines, path, all_rows):
    tables = {}
    for number, (features, positions) in enumerate(lines):
        frames = (len(features) + 3) // 4
        if all_rows or frames <= MOST_ROWS:
            rows = torch.arange(frames)
        else:
            half = MOST_ROWS // 2
            rows = torch.cat([torch.arange(half), torch.arange(frames - half, frames)])
        case = "%d/" % number
        kind = torch.float32
        if not all_rows:
            kind = torch.float16
        tables[case + "features"] = torch.from_numpy(features).to(kind)
        tables[case + "positions"] = torch.from_numpy(positions).to(kind)
        tables[case + "rows"] = rows.float()
        for name, answer in every_layer(model, features, positions).items():
            if name == "conv1":
                answer = answer[rows * 2]
            else:
                answer = answer[rows]
            tables[case + name] = answer.contiguous().clone()
    save_file(tables, path)
    print("wrote", len(lines), "lines to", path)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("model_folder")
    parser.add_argument("--out", required=True)
    parser.add_argument("--weights")
    parser.add_argument("--lines")
    parser.add_argument("--most", type=int, default=50)
    options = parser.parse_args()
    if (options.weights is None) != (options.lines is None):
        raise SystemExit("give both --weights and --lines, or neither")
    torch.set_num_threads(2)
    sys.path.insert(0, options.model_folder)
    import ink
    import net

    answers = os.path.join(options.out, "encoder_answers.safetensors")
    if options.weights is None:
        model = tiny_network(net)
        save_tiny(model, os.path.join(options.out, "encoder_tiny.safetensors"))
        save_answers(model, tiny_lines(), answers, False)
    else:
        model = saved_network(net, options.weights)
        save_answers(model, real_lines(ink, options.lines, options.most), answers, True)


if __name__ == "__main__":
    main()
