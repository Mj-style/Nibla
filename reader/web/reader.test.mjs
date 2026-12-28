// Run after `cargo build --release --target wasm32-unknown-unknown` and
// `python3 tools/get_mathnote.py`:  node --test web/reader.test.mjs
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { loadReader } from "./reader.mjs";

const here = new URL("..", import.meta.url);
const wasm = await readFile(new URL("target/wasm32-unknown-unknown/release/nibla_reader.wasm", here));
const weights = await readFile(new URL("data/mathnote.safetensors", here));

// Made-up strokes, not anyone's handwriting: 1 + 1, in hundredths of a point.
const one = (id, left) => ({ id, x: [left, left + 200, left + 400, left + 400, left + 400], y: [1400, 1200, 1000, 2000, 3000] });
const onePlusOne = [
  one("a", 500),
  { id: "b", x: [2000, 2500, 3000], y: [2200, 2200, 2200] },
  { id: "c", x: [2500, 2500, 2500], y: [1700, 2200, 2700] },
  one("d", 3500),
];

test("reads a line and links each symbol to its strokes", async () => {
  const reader = await loadReader(wasm, weights);
  const { latex, symbols } = reader.read(onePlusOne);
  assert.equal(latex, "1+1");
  assert.deepEqual(symbols.map((s) => [latex.slice(...s.at), s.strokes]), [["1", ["a"]], ["+", ["b", "c"]], ["1", ["d"]]]);
  reader.close();
});

test("returns nothing for no strokes or broken strokes, and keeps working", async () => {
  const reader = await loadReader(wasm, weights);
  assert.equal(reader.read([]), null);
  assert.equal(reader.read([{ id: "a", x: [], y: [] }]), null);
  assert.equal(reader.read([{ id: "a", x: [1, 2], y: [1] }]), null);
  assert.equal(reader.read([{ id: "a", x: ["one"], y: [1] }]), null);
  assert.equal(reader.read(onePlusOne).latex, "1+1");
  reader.close();
  assert.throws(() => reader.read(onePlusOne));
});

test("refuses broken weights", async () => {
  await assert.rejects(loadReader(wasm, weights.subarray(0, 1000)));
  await assert.rejects(loadReader(wasm, new Uint8Array()));
});
