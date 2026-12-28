// Opens a file the reader picks or drops, and puts the page on screen.
// Shapes are SVG and math is text in KaTeX's own fonts, so both stay sharp at any zoom.
import katex from "./katex.mjs";
import { CannotOpen, drawPage, readPage } from "./draw.mjs";

const heading = document.querySelector("#name");
const notices = document.querySelector("#notices");
const holder = document.querySelector("#page");
const picker = document.querySelector("input[type=file]");

function svg(tag, attributes = {}, ...children) {
  const element = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  element.append(...children);
  return element;
}

/** Lines and dots sit at every multiple of the spacing, leaving out the page's own edges. */
function patternShapes({ x, y, width, height }, { pattern, patternColor, spacing }, endless) {
  if (pattern === "blank") return [];
  const [right, bottom] = [x + width, y + height];
  // Half a space in from an edge there is nothing to draw, so the area can stop there.
  const from = (edge) => (endless ? edge : edge + spacing / 2);
  const to = (edge) => (endless ? edge : (Math.ceil(edge / spacing - 1e-9) - 0.5) * spacing);
  const area = (id, tile, [left, top, end, low]) => [
    svg("pattern", { id, x: -spacing / 2, y: -spacing / 2, width: spacing, height: spacing, patternUnits: "userSpaceOnUse" }, tile),
    svg("rect", { x: left, y: top, width: Math.max(0, end - left), height: Math.max(0, low - top), fill: `url(#${id})` }),
  ];
  const middle = spacing / 2;
  const rule = (d) => svg("path", { d, stroke: patternColor, "stroke-width": 0.5 });
  const across = () => area("across", rule(`M0 ${middle}H${spacing}`), [x, from(y), right, to(bottom)]);
  const down = () => area("down", rule(`M${middle} 0V${spacing}`), [from(x), y, to(right), bottom]);
  if (pattern === "lined") return across();
  if (pattern === "grid") return [...across(), ...down()];
  const dot = svg("circle", { cx: middle, cy: middle, r: 0.75, fill: patternColor });
  return area("dots", dot, [from(x), from(y), to(right), to(bottom)]);
}

function mathShape({ math, x, y, size, color }) {
  // An empty block this tall stands on the same baseline as the math. It pushes that
  // baseline to the bottom of the box, which is where the page says it goes.
  const above = size * 20;
  const text = document.createElement("div");
  text.className = "math";
  text.style.fontSize = `${size}px`;
  text.style.color = color;
  const block = document.createElement("span");
  block.className = "above";
  block.style.height = `${above}px`;
  const formula = document.createElement("span");
  try {
    katex.render(math, formula, { strict: false, trust: false });
  } catch {
    formula.textContent = math;
  }
  text.append(block, formula);
  return svg("foreignObject", { x, y: y - above, width: 1, height: above }, text);
}

function show(page) {
  const { box, paper, items, notices: words } = drawPage(page);
  const { x, y, width, height } = box;
  const picture = svg("svg", { viewBox: `${x} ${y} ${width} ${height}`, role: "group", "aria-label": "Page" });
  picture.style.width = `${width}pt`;
  picture.style.height = `${height}pt`;
  picture.append(
    svg("rect", { x, y, width, height, fill: paper.color }),
    ...patternShapes(box, paper, page.size === null),
    ...items.map((item) => (item.tag ? svg(item.tag, item.attributes) : mathShape(item))),
  );
  holder.replaceChildren(picture);
  return words;
}

let latest = 0;
async function open(file) {
  const turn = ++latest;
  let words;
  const text = await file.text().catch(() => null);
  // A slow file must not replace one that was picked after it.
  if (turn !== latest) return;
  try {
    if (text === null) throw new CannotOpen("Chrome couldn't read this file.");
    words = show(readPage(text));
  } catch (error) {
    holder.replaceChildren();
    words = [error instanceof CannotOpen ? error.message : "Something went wrong while showing this page."];
    if (!(error instanceof CannotOpen)) console.error(error);
  }
  notices.replaceChildren(...words.map((word) => Object.assign(document.createElement("p"), { textContent: word })));
  heading.textContent = file.name;
}

picker.addEventListener("change", () => {
  const [file] = picker.files;
  if (file) open(file);
});
// Emptied so that picking the same file again counts as a change.
picker.addEventListener("click", () => (picker.value = ""));
// Without this, Chrome leaves the site and shows the dropped file as text.
window.addEventListener("dragover", (event) => event.preventDefault());
window.addEventListener("drop", (event) => {
  event.preventDefault();
  const [file] = event.dataTransfer.files;
  if (!file) return;
  picker.value = "";
  open(file);
});
