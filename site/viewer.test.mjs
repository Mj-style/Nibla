// Opens the built site in a real Chrome and looks at what it draws.
// Set CHROME to a browser's path if Chrome isn't installed in the usual place.
import assert from "node:assert/strict";
import { mkdtemp, readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";
import { build } from "./build.mjs";

const example = (name) => fileURLToPath(new URL(`../formats/examples/${name}.json`, import.meta.url));
const types = { ".html": "text/html", ".mjs": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".txt": "text/plain" };
let browser, server, tab, address, trouble;

before(async () => {
  const folder = await mkdtemp(join(tmpdir(), "nibla-viewer-"));
  await build("0123456789abcdef0123456789abcdef01234567", folder);
  server = createServer(async (request, response) => {
    const name = request.url === "/" ? "/index.html" : request.url;
    const file = await readFile(join(folder, name)).catch(() => null);
    response.writeHead(file ? 200 : 404, { "content-type": types[extname(name)] ?? "application/octet-stream" }).end(file);
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  address = `http://127.0.0.1:${server.address().port}/`;
  browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "chrome" });
});
after(async () => {
  await browser?.close();
  server?.close();
});

async function open(...files) {
  tab = await browser.newPage({ viewport: { width: 1000, height: 1200 } });
  trouble = [];
  tab.on("pageerror", (error) => trouble.push(error.message));
  tab.on("console", (message) => message.type() === "error" && trouble.push(message.text()));
  await tab.goto(address);
  for (const file of files) {
    await tab.setInputFiles("input[type=file]", file);
    const name = typeof file === "string" ? file.split("/").pop() : file.name;
    await tab.getByRole("heading", { name }).waitFor();
  }
}
const asFile = (name, value) => ({ name, mimeType: "application/json", buffer: Buffer.from(JSON.stringify(value)) });

/** The colors in a part of the page, given in points. */
async function colorsIn(x, y, width, height) {
  const clip = await tab.locator("#page > svg").evaluate((svg, [x, y, width, height]) => {
    const { a: scale, e: left, f: top } = svg.getScreenCTM();
    return { x: Math.floor(left + x * scale), y: Math.floor(top + y * scale), width: Math.ceil(width * scale), height: Math.ceil(height * scale) };
  }, [x, y, width, height]);
  await tab.evaluate(() => document.fonts.ready.then(() => {}));
  const picture = await tab.screenshot({ clip });
  return tab.evaluate(async (data) => {
    // The site blocks image addresses, so decode the picture directly.
    const bitmap = await createImageBitmap(new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))]));
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d");
    canvas.drawImage(bitmap, 0, 0);
    const { data: bytes } = canvas.getImageData(0, 0, bitmap.width, bitmap.height);
    return Array.from({ length: bytes.length / 4 }, (_, i) => [...bytes.slice(4 * i, 4 * i + 3)]);
  }, picture.toString("base64"));
}
const dark = (color) => color.every((channel) => channel < 140);
const light = (color) => color.every((channel) => channel > 230);

test("ink lands where the page says it is", async () => {
  await open(example("handwritten-on-pdf"));
  assert.ok((await colorsIn(92.1, 91.8, 0.5, 0.5)).every(dark), "on the first stroke");
  assert.ok((await colorsIn(300, 300, 20, 20)).every(light), "on empty paper");
  assert.match(await tab.locator("#notices").innerText(), /page 12/);
  assert.deepEqual(trouble, []);
});

test("typed math can be seen", async () => {
  await open(example("typed-slip"));
  for (const [y, width] of [[90, 106], [120, 92], [150, 43], [200, 42], [230, 28]]) {
    // Look in the right half, so math cut off after its first letter fails.
    const seen = await colorsIn(72 + width / 2, y - 14, width / 2, 20);
    assert.ok(seen.filter(dark).length > 10, `the line at ${y}`);
  }
});

test("typed math sits on its baseline, whatever its height", async () => {
  await open(example("typed-slip"));
  assert.equal(await tab.locator("#page math").count(), 5);
  const places = await tab.locator("#page > svg").evaluate((svg) => {
    const scale = svg.getScreenCTM();
    return [...svg.querySelectorAll(".math")].map((math) => {
      const probe = document.createElement("span");
      probe.style.display = "inline-block";
      math.append(probe);
      const at = probe.getBoundingClientRect();
      return Math.round((at.bottom - scale.f) / scale.d);
    });
  });
  assert.deepEqual(places, [90, 120, 150, 200, 230]);
  assert.deepEqual(trouble, []);
});

test("brackets grow to fit a matrix, whatever fonts the computer has", async () => {
  const page = JSON.parse(await readFile(example("typed-slip"), "utf8"));
  page.lines[0].reading.latex = "\\begin{pmatrix}1&2\\\\3&4\\end{pmatrix}";
  await open(asFile("matrix.json", page));
  const missing = await tab.evaluate(async () => {
    await document.fonts.ready;
    return [...document.fonts].filter((font) => font.status === "error").map((font) => font.family);
  });
  assert.deepEqual(missing, []);
  const seen = await colorsIn(72, 70, 10, 36);
  const rows = Array.from({ length: seen.length / 14 }, (_, i) => seen.slice(i * 14, (i + 1) * 14));
  assert.ok(rows.filter((row) => row.some(dark)).length > 36, "the first bracket is about as tall as two rows");
});

test("math that can't be read shows as its LaTeX", async () => {
  const page = JSON.parse(await readFile(example("typed-slip"), "utf8"));
  page.hints = [];
  page.lines[0].reading.latex = "\\notacommand{x}";
  page.lines[1].reading.latex = "\\href{javascript:alert(1)}{x}";
  await open(asFile("odd.json", page));
  assert.match(await tab.locator("#page").innerText(), /\\notacommand\{x\}/);
  assert.equal(await tab.locator("#page a, #page [href]").count(), 0);
  assert.deepEqual(trouble, []);
});

test("math deep or long enough to crash Chrome shows as its LaTeX, and says so", async () => {
  const page = JSON.parse(await readFile(example("typed-slip"), "utf8"));
  page.lines[0].reading.latex = "\\sqrt{".repeat(300) + "x" + "}".repeat(300);
  page.lines[1].reading.latex = "\\left(".repeat(300) + "x" + "\\right)".repeat(300);
  page.lines[3].reading.latex = "x".repeat(200000);
  await open(asFile("deep.json", page));
  assert.equal(await tab.locator("#page math").count(), 2);
  assert.match(await tab.locator("#notices").innerText(), /3 lines of math can't be laid out/);
});

const ink = (points, more) => ({
  kind: "stroke", id: "00000000-0000-4000-8000-000000000001", tool: "pen", color: "#ffffffff", width: 400, dash: "solid", start: 0, points, ...more,
});
const blackPage = (more) => ({
  format: "nibla.page", version: 1, id: "00000000-0000-4000-8000-000000000000", created: 0, changed: 0,
  size: { width: 30000, height: 30000 }, paper: { kind: "plain", color: "#000000ff", pattern: "blank" }, items: [], lines: [], hints: [], ...more,
});
const near = (color, wanted) => color.every((channel, i) => Math.abs(channel - wanted[i]) < 12);

test("paper has its color, and a pattern at every multiple of the spacing", async () => {
  for (const pattern of ["lined", "grid", "dotted"]) {
    await open(asFile("paper.json", blackPage({ paper: { kind: "plain", color: "#000000ff", pattern, patternColor: "#ff0000ff", spacing: 5000 } })));
    const marked = async (x, y) => (await colorsIn(x - 1, y - 1, 2, 2)).some(([red]) => red > 80);
    const across = pattern !== "dotted";
    const down = pattern === "grid";
    assert.equal(await marked(50, 100), true, `${pattern}: a corner`);
    assert.equal(await marked(75, 100), across, `${pattern}: along a line`);
    assert.equal(await marked(100, 75), down, `${pattern}: down a line`);
    assert.equal(await marked(75, 75), false, `${pattern}: between lines`);
    assert.equal(await marked(250, 250), true, `${pattern}: the last corner`);
    assert.equal(await marked(75, 2), false, `${pattern}: the page's own edge`);
  }
});

test("a margin is one line over the pattern and under the ink, and a whiteboard has none", async () => {
  const paper = (pattern) => ({
    kind: "plain", color: "#000000ff", margin: { x: 9000, color: "#ff0000ff" },
    ...(pattern === "blank" ? { pattern } : { pattern, patternColor: "#0000ffff", spacing: 5000 }),
  });
  const items = [ink({ x: [8000, 2000], y: [20000, 0], t: [0, 4] })];
  const red = async (x, y) => (await colorsIn(x - 1, y - 1, 2, 2)).some(([r, g]) => r > 80 && g < 40);
  for (const pattern of ["blank", "lined"]) {
    await open(asFile("margin.json", blackPage({ paper: paper(pattern), items })));
    for (const y of [2, 75, 100, 298]) assert.equal(await red(90, y), true, `${pattern}: at ${y}`);
    assert.equal(await red(90, 200), false, "ink covers it");
    assert.equal(await red(120, 75), false, "and there is only one");
  }
  await open(asFile("board.json", blackPage({ size: null, paper: paper("blank"), items })));
  assert.equal(await red(90, 190), false);
});

test("see-through ink of varying width is even, with no gaps where it turns back or crosses itself", async () => {
  // Out, back over itself, then down through the middle.
  const points = { x: [5000, 10000, -10000, 5000, 0], y: [10000, 0, 0, -5000, 10000], t: [0, 9, 9, 9, 9], width: [800, 400, 0, 0, 0] };
  await open(asFile("ink.json", blackPage({ items: [ink(points, { color: "#ffffff80" })] })));
  for (const [x, y] of [[75, 100], [120, 100], [100, 100], [100, 130], [100, 147]]) {
    const colors = await colorsIn(x, y, 1, 1);
    assert.ok(colors.every((color) => near(color, [128, 128, 128])), `at ${x}, ${y}: ${colors[0]}`);
  }
});

test("a whiteboard shows all of its ink and math, wherever they are", async () => {
  const id = "00000000-0000-4000-8000-000000000002";
  const latex = `\\begin{pmatrix}${Array(10).fill("0&1").join("\\\\")}\\end{pmatrix}`;
  await open(asFile("board.json", blackPage({
    size: null,
    items: [ink({ x: [-20000, 5000], y: [-10000, 0], t: [0, 4] }), { kind: "line", line: id }],
    lines: [{ id, source: "typed", follows: [], place: { x: 0, y: 0, size: 1800, color: "#ff0000ff" }, reading: { latex } }],
  })));
  assert.ok((await colorsIn(-180, -100.5, 1, 1)).every((color) => near(color, [255, 255, 255])));
  const seen = await colorsIn(0, -110, 90, 220);
  assert.ok(seen.some(([red, green]) => red > 200 && green < 60), "math keeps its color");
  const { inside, width } = await tab.locator("#page > svg").evaluate((svg) => {
    const [page, math] = [svg, svg.querySelector(".katex-base")].map((element) => element.getBoundingClientRect());
    return { inside: math.top > page.top && math.bottom < page.bottom && math.right < page.right, width: svg.viewBox.baseVal.width };
  });
  assert.ok(inside, "nothing is cut off");
  assert.ok(width < 400, "and little space is wasted");
});

test("a slow file doesn't replace one opened after it", async () => {
  await open();
  const text = await readFile(example("typed-slip"), "utf8");
  await tab.evaluate((text) => {
    const drop = (name, wait) => {
      const file = new File([text], name);
      const read = file.text.bind(file);
      file.text = () => new Promise((done) => setTimeout(done, wait)).then(read);
      const event = new Event("drop", { cancelable: true });
      event.dataTransfer = { files: [file] };
      window.dispatchEvent(event);
    };
    drop("slow.json", 300);
    drop("quick.json", 0);
  }, text);
  await tab.getByRole("heading", { name: "quick.json" }).waitFor();
  await tab.waitForTimeout(500);
  assert.equal(await tab.locator("#name").innerText(), "quick.json");
});

test("a file that can't be opened says why, and clears the page before it", async () => {
  await open(example("typed-slip"), asFile("notes.json", { hello: 1 }));
  assert.match(await tab.locator("#notices").innerText(), /isn't a saved Nibla page/);
  assert.equal(await tab.locator("#page > svg").count(), 0);
});

test("the same file can be opened twice in a row", async () => {
  await open(example("typed-slip"));
  const [chooser] = await Promise.all([tab.waitForEvent("filechooser"), tab.locator("input[type=file]").click()]);
  assert.equal(await tab.locator("input[type=file]").inputValue(), "", "emptied, so Chrome reports the same file as a change");
  await tab.locator("#page > svg").evaluate((svg) => svg.remove());
  await chooser.setFiles(example("typed-slip"));
  await tab.locator("#page math").first().waitFor();
});

test("a page can be dropped onto the window", async () => {
  await open();
  const text = await readFile(example("typed-slip"), "utf8");
  const allowed = await tab.evaluate((text) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File([text], "dropped.json"));
    // Chrome only drops a file on a page that says yes while the file is over it.
    const over = new DragEvent("dragover", { dataTransfer, bubbles: true, cancelable: true });
    window.dispatchEvent(over);
    window.dispatchEvent(new DragEvent("drop", { dataTransfer, bubbles: true, cancelable: true }));
    return over.defaultPrevented;
  }, text);
  assert.ok(allowed);
  await tab.getByRole("heading", { name: "dropped.json" }).waitFor();
  assert.equal(await tab.locator("#page math").count(), 5);
});

test("the site can't send a page anywhere", async () => {
  await open(example("typed-slip"));
  const sent = await tab.evaluate(() => fetch("/", { method: "POST", body: "x" }).then(() => true, () => false));
  assert.equal(sent, false);
});
