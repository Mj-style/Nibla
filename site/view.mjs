// Opens a file someone picks or drops, and puts the page on screen.
// Shapes are SVG and math is text in KaTeX's own fonts, so both stay sharp at any zoom.
import katex from "./katex.mjs";
import { CannotOpen, around, drawPage, readPage } from "./draw.mjs";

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

const PAPER_LINE = 0.5;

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
  const rule = (d) => svg("path", { d, stroke: patternColor, "stroke-width": PAPER_LINE });
  const across = () => area("across", rule(`M0 ${middle}H${spacing}`), [x, from(y), right, to(bottom)]);
  const down = () => area("down", rule(`M${middle} 0V${spacing}`), [from(x), y, to(right), bottom]);
  if (pattern === "lined") return across();
  if (pattern === "grid") return [...across(), ...down()];
  const dot = svg("circle", { cx: middle, cy: middle, r: 0.75, fill: patternColor });
  return area("dots", dot, [from(x), from(y), to(right), to(bottom)]);
}

/** KaTeX crashes the whole tab on very deep math and freezes it on very long math. */
function isTooMuch(latex) {
  let depth = 0;
  let deepest = 0;
  for (const [token] of latex.matchAll(/\\(?:[a-zA-Z]+|.)|[{}]/g)) {
    if (["{", "\\left", "\\begin"].includes(token)) deepest = Math.max(deepest, ++depth);
    if (["}", "\\right", "\\end"].includes(token)) depth--;
  }
  return deepest > 50 || latex.length > 5000;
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
    if (isTooMuch(math)) throw new Error("Too long or too deep");
    katex.render(math, formula, { strict: false, trust: false });
  } catch {
    text.classList.add("code");
    formula.textContent = math;
  }
  text.append(block, formula);
  return svg("foreignObject", { x, y: y - above, width: 1, height: above }, text);
}

/** Where a formula landed, in points. Only the browser knows how big math is. */
function measure(text, picture) {
  const { a: scale, e: left, f: top } = picture.getScreenCTM();
  const pieces = [...text.querySelectorAll(".katex-base")];
  return (pieces.length ? pieces : [text.lastChild]).map((piece) => {
    const at = piece.getBoundingClientRect();
    return { left: (at.left - left) / scale, right: (at.right - left) / scale, top: (at.top - top) / scale, bottom: (at.bottom - top) / scale };
  });
}

async function show(page, isCurrent) {
  const { box, paper, items, notices: words } = drawPage(page);
  const shapes = items.map((item) => (item.tag ? svg(item.tag, item.attributes) : mathShape(item)));
  const picture = svg("svg", { role: "group", "aria-label": "Page" }, ...shapes);
  const crop = ({ x, y, width, height }) => {
    picture.setAttribute("viewBox", `${x} ${y} ${width} ${height}`);
    picture.style.width = `${width}pt`;
    picture.style.height = `${height}pt`;
  };
  const code = picture.querySelectorAll(".code").length;
  if (code) words.push(`${code} ${code === 1 ? "line" : "lines"} of math can't be laid out, so the LaTeX code is shown instead.`);

  let part = box;
  if (!part) {
    // A whiteboard is as big as what's on it, so lay the math out before choosing its edges.
    picture.style.visibility = "hidden";
    crop(around([]));
    holder.replaceChildren(picture);
    picture.getBoundingClientRect(); // Makes Chrome start loading the fonts it needs.
    await document.fonts.ready;
    if (!isCurrent()) return null;
    part = around(items.flatMap((item, i) => item.bounds ?? measure(shapes[i].firstChild, picture)));
    picture.style.visibility = "";
  }
  crop(part);
  const { x, y, width, height } = part;
  const { margin } = paper;
  picture.prepend(
    svg("rect", { x, y, width, height, fill: paper.color }),
    ...patternShapes(part, paper, !box),
    // A margin is measured from the page's left edge, and a whiteboard has none.
    ...(margin && box ? [svg("path", { d: `M${margin.x} 0V${height}`, stroke: margin.color, "stroke-width": PAPER_LINE })] : []),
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
    words = await show(readPage(text), () => turn === latest);
    if (!words) return;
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
