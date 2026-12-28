import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { around, drawPage, readPage } from "./draw.mjs";

const example = (name) => readFile(new URL(`../formats/examples/${name}.json`, import.meta.url), "utf8");
const drawExample = async (name) => drawPage(readPage(await example(name)));

const id = (n) => `00000000-0000-4000-8000-${String(n).padStart(12, "0")}`;
const stroke = (points, more = {}) => ({
  kind: "stroke", id: id(1), tool: "pen", color: "#1a1a1aff", width: 200, dash: "solid", start: 0, points, ...more,
});
const page = (items, more = {}) => ({
  format: "nibla.page", version: 1, id: id(0), created: 0, changed: 0,
  size: { width: 10000, height: 20000 }, paper: { kind: "plain", color: "#ffffffff", pattern: "blank" },
  items, lines: [], hints: [], ...more,
});
const wiggle = { x: [1000, 500, 500], y: [2000, 0, -100], t: [0, 4, 4] };

test("a file that isn't a saved page is refused in plain words", async () => {
  assert.throws(() => readPage("not json"), { name: "CannotOpen", message: /isn't a saved Nibla page/ });
  for (const text of ["null", "[]", "3", '{"format":"something.else","version":1}', await example("latex")]) {
    assert.throws(() => readPage(text), { name: "CannotOpen", message: /isn't a saved Nibla page/ });
  }
});

test("a page with a part missing is called damaged", () => {
  for (const part of ["size", "paper", "items", "lines", "hints", "version"]) {
    const broken = page([]);
    delete broken[part];
    assert.throws(() => drawPage(readPage(JSON.stringify(broken))), { name: "CannotOpen", message: /damaged/ }, part);
  }
});

test("a file that starts with a byte order mark still opens", () => {
  assert.equal(readPage(`\uFEFF${JSON.stringify(page([]))}`).version, 1);
});

test("a stroke's differences become positions, in points", () => {
  const { items, box } = drawPage(page([stroke(wiggle)]));
  assert.deepEqual(box, { x: 0, y: 0, width: 100, height: 200 });
  assert.equal(items[0].tag, "path");
  assert.equal(items[0].attributes.d, "M10 20L15 20L20 19");
  assert.equal(items[0].attributes.stroke, "#1a1a1aff");
  assert.equal(items[0].attributes["stroke-width"], 2);
});

test("a dot, which has one point, still draws", () => {
  const { items } = drawPage(page([stroke({ x: [1000], y: [2000], t: [0] })]));
  assert.equal(items[0].attributes.d, "M10 20L10 20");
  assert.equal(items[0].attributes["stroke-linecap"], "round");
});

test("a stroke whose width varies is one filled shape, not many", () => {
  const { items } = drawPage(page([stroke({ ...wiggle, width: [100, 100, 200] }, { color: "#ff000080" })]));
  assert.equal(items.length, 1);
  assert.equal(items[0].attributes.fill, "#ff000080");
  assert.equal(items[0].attributes.stroke, undefined);
});

test("only solid strokes have no dashes", () => {
  const dashes = (dash) => drawPage(page([stroke(wiggle, { dash })])).items[0].attributes["stroke-dasharray"];
  assert.equal(dashes("solid"), undefined);
  assert.equal(new Set(["dashed", "dotted", "dashdot"].map(dashes)).size, 3);
});

test("items keep their order, back to front", async () => {
  const typed = await drawExample("typed-slip");
  assert.deepEqual(typed.items.map((item) => item.math), ["2(x-3)=10", "2x+6=10", "x=2", "\\frac{1}{4}+\\frac{1}{8}", "=\\frac{3}{8}"]);
  assert.deepEqual([typed.items[0].x, typed.items[0].y, typed.items[0].size], [72, 90, 18]);
});

test("the person is told about everything the viewer leaves out", async () => {
  assert.deepEqual((await drawExample("empty-whiteboard")).notices, []);
  assert.match((await drawExample("typed-slip")).notices.join(), /1 hint/);
  assert.match((await drawExample("handwritten-on-pdf")).notices.join(), /page 12 of a PDF or image/);
  const newer = await drawExample("from-a-newer-app");
  assert.equal(newer.items.length, 2);
  assert.match(newer.notices.join(), /1 item.*newer Nibla/);
});

test("an answer's conditions, a bookmark and lines nothing places are all mentioned", async () => {
  const typed = readPage(await example("typed-slip"));
  assert.match(drawPage(typed).notices.join("\n"), /bookmarked, with the note: Homework 3, question 2/);
  typed.lines[2].assuming = ["x-1\\ne0"];
  typed.items.pop();
  const notices = drawPage(typed).notices.join("\n");
  assert.match(notices, /1 answer .*only under conditions/);
  assert.match(notices, /1 item is damaged/);
});

test("a dismissed hint isn't mentioned", async () => {
  const slip = readPage(await example("typed-slip"));
  slip.hints[0].dismissed = true;
  delete slip.bookmark;
  assert.deepEqual(drawPage(slip).notices, []);
});

test("one damaged item doesn't hide the rest", () => {
  const damaged = [
    stroke({ x: [1000, 5], y: [1000], t: [0, 4] }),
    stroke({ x: [], y: [], t: [] }),
    stroke({ x: ["1000"], y: [1000], t: [0] }),
    stroke({ x: [1e9, 1e9], y: [0, 0], t: [0, 0] }),
    stroke({ ...wiggle, width: [100, -300, 0] }),
    stroke(wiggle, { color: "url(https://example.com)" }),
    stroke(wiggle, { color: ["#1a1a1aff"] }),
    stroke(wiggle, { width: -1 }),
    stroke(undefined),
    { kind: "line", line: id(9) },
    null,
  ];
  for (const item of damaged) {
    const { items, notices } = drawPage(page([item, stroke(wiggle)]));
    assert.equal(items.length, 1, JSON.stringify(item));
    assert.match(notices.join(), /1 item is damaged/);
  }
});

test("a newer version is shown as far as possible, and says so", () => {
  const { items, notices } = drawPage(page([stroke(wiggle), stroke(wiggle, { tool: "airbrush" })], { version: 2 }));
  assert.equal(items.length, 1);
  assert.match(notices.join(), /newer Nibla/);
  assert.throws(() => drawPage(page([], { version: 2, paper: { kind: "scroll" } })), { name: "CannotOpen", message: /needs a newer Nibla/ });
});

test("a whiteboard is cropped to its ink, including negative positions", () => {
  const { box, items } = drawPage(page([stroke({ x: [-50000, 100000], y: [-30000, 10000], t: [0, 4] })], { size: null }));
  assert.equal(box, null);
  assert.deepEqual(around(items.map((item) => item.bounds)), { x: -537, y: -337, width: 1074, height: 174 });
});

test("an empty whiteboard still has a size", () => {
  assert.ok(around([]).width > 0 && around([]).height > 0);
});

test("lined, grid and dotted paper keep their color, and their spacing in points", () => {
  const paper = (pattern) => drawPage(page([], {
    paper: { kind: "plain", color: "#000000ff", pattern, patternColor: "#c8c4bcff", spacing: 2400 },
  })).paper;
  assert.deepEqual(paper("lined"), { color: "#000000ff", pattern: "lined", patternColor: "#c8c4bcff", spacing: 24 });
  assert.equal(paper("grid").pattern, "grid");
  assert.equal(paper("dotted").pattern, "dotted");
});
