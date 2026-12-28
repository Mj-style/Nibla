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
  const clip = await tab.locator("#page svg").evaluate((svg, [x, y, width, height]) => {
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
  const places = await tab.locator("#page svg").evaluate((svg) => {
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

test("a file that can't be opened says why, and clears the page before it", async () => {
  await open(example("typed-slip"), asFile("notes.json", { hello: 1 }));
  assert.match(await tab.locator("#notices").innerText(), /isn't a saved Nibla page/);
  assert.equal(await tab.locator("#page svg").count(), 0);
});

test("the same file can be opened again after it changes", async () => {
  await open(example("typed-slip"), asFile("other.json", {}), example("typed-slip"));
  assert.equal(await tab.locator("#page math").count(), 5);
});

test("a page can be dropped onto the window", async () => {
  await open();
  const text = await readFile(example("typed-slip"), "utf8");
  await tab.evaluate((text) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File([text], "dropped.json"));
    window.dispatchEvent(new DragEvent("drop", { dataTransfer, bubbles: true, cancelable: true }));
  }, text);
  await tab.getByRole("heading", { name: "dropped.json" }).waitFor();
  assert.equal(await tab.locator("#page math").count(), 5);
});

test("the site can't send a page anywhere", async () => {
  await open(example("typed-slip"));
  const sent = await tab.evaluate(() => fetch("/", { method: "POST", body: "x" }).then(() => true, () => false));
  assert.equal(sent, false);
});
