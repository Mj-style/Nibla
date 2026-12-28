// Adds up the area under a curve with decimals, to check a definite integral.
//
// It gives up instead of guessing. For an area that has no end, such as 1/x from 0 to 1,
// the slices next to the endless part never settle, so it runs out of tries.

import { tick } from './clock.mjs';

// Gauss-Kronrod: 15 points, 7 of which (every second one) give a rougher answer to compare with.
const points = [0.9914553711208126, 0.9491079123427585, 0.8648644233597691, 0.7415311855993945, 0.5860872354676911, 0.4058451513773972, 0.2077849550078985, 0];
const fine = [0.0229353220105292, 0.0630920926299786, 0.1047900103222502, 0.1406532597159259, 0.1690047266392679, 0.1903505780647854, 0.2044329400752989, 0.2094821410847278];
const rough = [0, 0.1294849661688697, 0, 0.2797053914892767, 0, 0.3818300505051189, 0, 0.4179591836734694];

const mostSlices = 600;
const wanted = 1e-10;
// Never cut in the middle, or the two sides of 1/x around 0 would cancel out.
const cut = 0.4142135623730951;

function slice(f, from, to) {
  const half = (to - from) / 2;
  const middle = from + half;
  const sum = { from, to, area: 0, size: 0, areaError: 0, sizeError: 0 };
  let roughArea = 0;
  let roughSize = 0;
  points.forEach((point, i) => {
    for (const side of point ? [-1, 1] : [1]) {
      const height = f(middle + side * point * half) * half;
      sum.area += fine[i] * height;
      sum.size += fine[i] * Math.abs(height);
      roughArea += rough[i] * height;
      roughSize += rough[i] * Math.abs(height);
    }
  });
  sum.areaError = Math.abs(sum.area - roughArea);
  sum.sizeError = Math.abs(sum.size - roughSize);
  return sum;
}

/** Squeezes the ends of 0 to 1, so that an edge such as the one of 1/sqrt(x) at 0 becomes smooth. */
const squeezed = (s) => s ** 4 * (35 - s * (84 - s * (70 - 20 * s)));
const slope = (s) => 140 * (s * (1 - s)) ** 3;

/** f as a function on 0 to 1 with the same area. Either limit may be infinite. */
function onUnit(f, from, to) {
  if (Number.isFinite(from) && Number.isFinite(to)) {
    // Measured from the nearer end, so that no digits are lost beside it.
    return [(s) => f(s < 0.5 ? from + (to - from) * squeezed(s) : to - (to - from) * squeezed(1 - s)) * (to - from) * slope(s)];
  }
  if (Number.isFinite(from)) {
    return [
      (s) => {
        const left = squeezed(1 - s);
        return (f(from + squeezed(s) / left) * slope(s)) / left ** 2;
      },
    ];
  }
  const flipped = onUnit((x) => f(-x), Number.isFinite(to) ? -to : 0, Infinity);
  return Number.isFinite(to) ? flipped : [...flipped, ...onUnit(f, 0, Infinity)];
}

/**
 * { area, size } of f between two limits, where size counts area below the axis as positive too.
 * Null if it doesn't settle. It starts by looking at `pieces` slices, and more of them find narrower spikes.
 */
export function areaUnder(f, from, to, pieces = 2) {
  if (from === to) return Number.isFinite(f(from)) ? { area: 0, size: 0 } : null;
  if (from > to) {
    const turned = areaUnder(f, to, from, pieces);
    return turned && { ...turned, area: -turned.area };
  }
  // Shifted by the cut, so that no edge lands on a round number.
  const edges = [0, ...Array.from({ length: pieces - 1 }, (_, i) => (i + 2 * cut) / pieces), 1];
  const slices = onUnit(f, from, to).flatMap((g) => edges.slice(1).map((edge, i) => ({ g, ...slice(g, edges[i], edge) })));
  while (slices.length < mostSlices) {
    tick();
    const total = (key) => slices.reduce((sum, part) => sum + part[key], 0);
    const [area, size] = [total('area'), total('size')];
    if (!Number.isFinite(size)) return null;
    if (total('areaError') <= wanted * size && total('sizeError') <= 1e-5 * size) return { area, size };
    const badness = (part) => Math.max(part.areaError, part.sizeError * 1e-5);
    const worst = slices.reduce((most, part, i) => (badness(part) > badness(slices[most]) ? i : most), 0);
    const [{ g, from: start, to: end }] = slices.splice(worst, 1);
    const middle = start + (end - start) * cut;
    if (middle <= start || middle >= end) return null;
    slices.push({ g, ...slice(g, start, middle) }, { g, ...slice(g, middle, end) });
  }
  return null;
}

/**
 * Whether f grows too fast beside a point to have an area there: 'endless', 'unclear' or 'fine'.
 * f gives { value, error }. `side` is 1 for just above the point and -1 for just below. It looks at
 * how f changes, so that a big smooth part, as in x^3+1/(x-337), can't hide a small part that blows up.
 */
export function beside(f, point, side) {
  const change = (step) => {
    const [a, b] = [f(point + side * step), f(point + 2 * side * step)];
    return { size: step * Math.abs(a.value - b.value), noise: step * (a.error + b.error) };
  };
  const step = 1e-8 * Math.max(1, Math.abs(point));
  const [far, near] = [change(step), change(step / 10)];
  if (!Number.isFinite(far.size) || !Number.isFinite(near.size)) return 'unclear';
  // Nothing to see but rounding, as beside 0 for ln(1+x)/x.
  if (near.size <= 2 * near.noise) return near.noise < 1e-6 ? 'fine' : 'unclear';
  // For 1/x this ratio is 1, for 1/sqrt(x) it is 0.3, and for something smooth it is 0.01.
  const ratio = near.size / far.size;
  if (ratio < 0.9) return 'fine';
  return ratio > 0.9995 && near.noise < 1e-4 * near.size ? 'endless' : 'unclear';
}
