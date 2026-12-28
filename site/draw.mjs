// Turns a saved page into a list of shapes to draw. It never touches the browser, so
// plain tests can check it. view.mjs puts the shapes on screen.
// The page format is explained in formats/README.md. Lengths there are hundredths of a
// point. Everything that leaves this file is in points.

export class CannotOpen extends Error {
  name = "CannotOpen";
}
const damaged = () => new CannotOpen("This page is damaged and can't be shown.");
const needsNewer = () => new CannotOpen("This page needs a newer Nibla.");

const isColor = (value) => typeof value === "string" && /^#[0-9a-f]{8}$/.test(value);
const FARTHEST = 1e9;
const isLength = (value) => Number.isInteger(value) && value > 0 && value <= FARTHEST;
const isPosition = (value) => Number.isInteger(value) && Math.abs(value) <= FARTHEST;
const points = (length) => length / 100;

// The format doesn't say how long dashes are, so these are placeholders, in stroke
// widths. The round ends of the pen cover one width of every gap.
const DASHES = { solid: null, dashed: [3, 3], dotted: [0, 2], dashdot: [3, 2.5, 0, 2.5] };
const TOOLS = ["pen", "highlighter"];
const PATTERNS = ["blank", "lined", "grid", "dotted"];

/** Reads a file's text. Only checks what the viewer can't do without, as the format asks. */
export function readPage(text) {
  let page = null;
  try {
    page = JSON.parse(text.replace(/^\uFEFF/, ""));
  } catch {
    // Reported below, like any other file that isn't a page.
  }
  if (page?.format !== "nibla.page") throw new CannotOpen("This file isn't a saved Nibla page.");
  if (!Number.isInteger(page.version) || page.version < 1) throw damaged();
  return page;
}

/**
 * Returns `box` (the part of the page to show, or null for a whiteboard, which has no
 * edges), `paper`, `items` (back to front) and `notices`, which say in plain words what the
 * viewer had to leave out.
 */
export function drawPage(page) {
  const newer = page.version > 1;
  const { size, lines, hints } = page;
  if (size !== null && !(isLength(size?.width) && isLength(size?.height))) throw newer ? needsNewer() : damaged();
  if (![page.items, lines, hints].every(Array.isArray)) throw newer ? needsNewer() : damaged();
  const paper = drawPaper(page.paper);
  if (!paper) throw newer ? needsNewer() : damaged();

  const lineById = new Map(lines.map((line) => [line?.id, line]));
  const items = [];
  const left = { unknown: 0, damaged: 0 };
  for (const item of page.items) {
    if (item?.kind !== undefined && !["stroke", "line"].includes(item.kind)) {
      left.unknown++;
      continue;
    }
    const drawn = item?.kind === "stroke" ? drawStroke(item) : drawMath(lineById.get(item?.line));
    if (drawn) items.push(drawn);
    else left[newer ? "unknown" : "damaged"]++;
  }

  // Every typed or calculated line should have an item that places it.
  const placed = new Set(page.items.map((item) => item?.line));
  left[newer ? "unknown" : "damaged"] += lines.filter((line) => line?.source !== "handwritten" && !placed.has(line?.id)).length;

  const notices = [];
  if (newer) notices.push("This page was saved by a newer Nibla, so it may look different here.");
  if (page.paper.kind === "file") {
    notices.push(`The paper is page ${page.paper.page} of a PDF or image. This viewer can't show it yet, so the paper is blank.`);
  }
  if (left.unknown) notices.push(`${count(left.unknown, "item")} can't be shown here and may need a newer Nibla.`);
  if (left.damaged) notices.push(`${count(left.damaged, "item")} ${left.damaged === 1 ? "is" : "are"} damaged and can't be shown.`);
  const waiting = hints.filter((hint) => !hint?.dismissed).length;
  if (waiting) notices.push(`This page has ${count(waiting, "hint")}. This viewer doesn't show hints yet.`);

  const conditional = lines.filter((line) => line?.assuming?.length).length;
  if (conditional) {
    notices.push(`${count(conditional, "answer")} here ${conditional === 1 ? "is" : "are"} true only under conditions that this viewer doesn't show yet.`);
  }
  if (page.bookmark) notices.push(`This page is bookmarked${page.bookmark.note ? `, with the note: ${page.bookmark.note}` : "."}`);

  const box = size ? { x: 0, y: 0, width: points(size.width), height: points(size.height) } : null;
  return { box, paper, items, notices };
}

const count = (number, word) => `${number} ${word}${number === 1 ? "" : "s"}`;

function drawPaper(paper) {
  if (paper?.kind === "file") {
    return Number.isInteger(paper.page) && paper.page > 0 ? { color: "#ffffffff", pattern: "blank" } : null;
  }
  if (paper?.kind !== "plain" || !isColor(paper.color) || !PATTERNS.includes(paper.pattern)) return null;
  const { color, pattern, patternColor, spacing, margin } = paper;
  const drawn = { color, pattern };
  if (margin !== undefined) {
    if (!isPosition(margin?.x) || !isColor(margin.color)) return null;
    drawn.margin = { x: points(margin.x), color: margin.color };
  }
  if (pattern === "blank") return drawn;
  if (!isColor(patternColor) || !isLength(spacing)) return null;
  return { ...drawn, patternColor, spacing: points(spacing) };
}

/** Turns a first value plus differences into plain values, or null if any of it is wrong. */
function decode(channel, isValid) {
  if (!Array.isArray(channel) || channel.length === 0) return null;
  let sum = 0;
  const values = channel.map((step) => (sum = typeof step === "number" ? sum + step : NaN));
  return values.every(isValid) ? values : null;
}

function drawStroke({ tool, color, width, dash, points: channels }) {
  const x = decode(channels?.x, isPosition)?.map(points);
  const y = decode(channels?.y, isPosition)?.map(points);
  if (!x || !y || x.length !== y.length) return null;
  if (!TOOLS.includes(tool) || !isColor(color) || !isLength(width) || !Object.hasOwn(DASHES, dash)) return null;

  let widest = points(width);
  let attributes;
  if (channels.width === undefined || dash !== "solid") {
    // A dashed stroke uses its one overall width, even if its width varies.
    attributes = {
      d: x.map((_, i) => `${i ? "L" : "M"}${x[i]} ${y[i]}`).join("") + (x.length === 1 ? `L${x[0]} ${y[0]}` : ""),
      fill: "none",
      stroke: color,
      "stroke-width": widest,
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
    };
    if (DASHES[dash]) attributes["stroke-dasharray"] = DASHES[dash].map((length) => length * widest).join(" ");
  } else {
    const widths = decode(channels.width, (value) => value === 0 || isLength(value))?.map(points);
    if (widths?.length !== x.length) return null;
    widest = widths.reduce((a, b) => Math.max(a, b));
    attributes = { d: outline(x, y, widths), fill: color };
  }
  return { tag: "path", attributes, bounds: boundsOf(x, y, widest / 2) };
}

/**
 * The shape of a stroke whose width varies: a circle at each point, joined by straight
 * sides. Every piece runs the same way round, so overlaps stay filled instead of
 * cancelling out, and being one shape keeps see-through ink even.
 */
function outline(x, y, widths) {
  const n = (value) => +value.toFixed(3);
  let d = "";
  for (let i = 0; i < x.length; i++) {
    const r = widths[i] / 2;
    if (r > 0) d += `M${n(x[i] - r)} ${n(y[i])}a${n(r)} ${n(r)} 0 1 0 ${n(2 * r)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-2 * r)} 0Z`;
    if (i === 0) continue;
    const long = Math.hypot(x[i] - x[i - 1], y[i] - y[i - 1]);
    if (long === 0) continue;
    const [sideX, sideY] = [-(y[i] - y[i - 1]) / long / 2, (x[i] - x[i - 1]) / long / 2];
    const corner = (at, side) => `${n(x[at] + side * sideX * widths[at])} ${n(y[at] + side * sideY * widths[at])}`;
    d += `M${corner(i - 1, 1)}L${corner(i, 1)}L${corner(i, -1)}L${corner(i - 1, -1)}Z`;
  }
  return d;
}

function drawMath(line) {
  const { place, reading } = line ?? {};
  if (!isPosition(place?.x) || !isPosition(place.y) || !isLength(place.size) || !isColor(place.color)) return null;
  if (typeof reading?.latex !== "string") return null;
  const [x, y, size] = [place.x, place.y, place.size].map(points);
  return { math: reading.latex, x, y, size, color: place.color };
}

function boundsOf(x, y, extra) {
  const least = (values) => values.reduce((a, b) => Math.min(a, b));
  const most = (values) => values.reduce((a, b) => Math.max(a, b));
  return { left: least(x) - extra, right: most(x) + extra, top: least(y) - extra, bottom: most(y) + extra };
}

/** The part of a whiteboard to show: everything drawn, plus a margin. */
export function around(bounds) {
  if (bounds.length === 0) return { x: 0, y: 0, width: 612, height: 792 };
  const margin = 36;
  const edge = (name, pick) => bounds.reduce((so, one) => pick(so, one[name]), bounds[0][name]);
  const x = edge("left", Math.min) - margin;
  const y = edge("top", Math.min) - margin;
  return { x, y, width: edge("right", Math.max) + margin - x, height: edge("bottom", Math.max) + margin - y };
}
