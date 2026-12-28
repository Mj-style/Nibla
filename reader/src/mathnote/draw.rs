//! Draws strokes as the small picture MathNote's symbol model was trained on.
//!
//! The model learned from pictures made by Pillow, a Python image library, and it is
//! sensitive to single pixels. So the line, circle and shrink steps here follow
//! Pillow 13.0.0's `Draw.c` and `Resample.c` step by step (MIT-CMU license, notice in
//! `docs/licenses/pillow.txt`).

use super::geometry::{Box2, Ink};

/// Width and height of the picture the symbol model sees.
pub const SIZE: usize = 32;
/// The picture is drawn at twice that size, then shrunk.
const LARGE: usize = SIZE * 2;
const PADDING: f64 = 0.05;
const WHITE: u8 = 255;

/// Draws the strokes to fill the picture. White is 255 and ink is 0.
pub fn draw(strokes: &[&Ink]) -> [u8; SIZE * SIZE] {
    let mut canvas = Canvas([WHITE; LARGE * LARGE]);
    let bbox = Box2::around(strokes.iter().map(|s| s.bbox));
    let (w, h) = (bbox.w.max(1.0), bbox.h.max(1.0));
    let large = LARGE as f64;
    let scale = large * (1.0 - 2.0 * PADDING) / w.max(h);
    let (left, top) = ((large - w * scale) / 2.0, (large - h * scale) / 2.0);
    for stroke in strokes {
        let points: Vec<_> =
            stroke.points.iter().map(|p| ((p.0 - bbox.x) * scale + left, (p.1 - bbox.y) * scale + top)).collect();
        let width = (stroke.width * scale).round_ties_even().max(1.0);
        match points[..] {
            [] => {}
            [only] => canvas.circle(only, width),
            [first, .., last] => {
                canvas.polyline(&points, width as i32);
                canvas.circle(first, width / 2.0);
                canvas.circle(last, width / 2.0);
            }
        }
    }
    shrink(&canvas.0)
}

struct Canvas([u8; LARGE * LARGE]);

/// Rounds halves away from zero.
fn round_up(f: f64) -> i32 {
    (if f >= 0.0 { (f + 0.5).floor() } else { -(f.abs() + 0.5).floor() }) as i32
}

/// Rounds halves towards zero.
fn round_down(f: f64) -> i32 {
    (if f >= 0.0 { (f - 0.5).ceil() } else { -(f.abs() - 0.5).ceil() }) as i32
}

struct Edge {
    xmin: i32,
    xmax: i32,
    ymin: i32,
    ymax: i32,
    /// How far x moves for each row down.
    dx: f32,
    x0: i32,
    y0: i32,
}

impl Edge {
    fn new((x0, y0): (i32, i32), (x1, y1): (i32, i32)) -> Self {
        let dx = if y0 == y1 { 0.0 } else { (x1 - x0) as f32 / (y1 - y0) as f32 };
        Self { xmin: x0.min(x1), xmax: x0.max(x1), ymin: y0.min(y1), ymax: y0.max(y1), dx, x0, y0 }
    }

    fn x_at(&self, y: i32) -> f32 {
        (y - self.y0) as f32 * self.dx + self.x0 as f32
    }
}

impl Canvas {
    fn point(&mut self, x: i32, y: i32) {
        self.row(x, y, x);
    }

    /// Fills from x0 to x1, both included.
    fn row(&mut self, x0: i32, y: i32, x1: i32) {
        let edge = LARGE as i32;
        if !(0..edge).contains(&y) || x0 >= edge || x1 < 0 {
            return;
        }
        let (x0, x1) = (x0.max(0) as usize, x1.min(edge - 1) as usize);
        if x0 <= x1 {
            let start = y as usize * LARGE;
            self.0[start + x0..=start + x1].fill(0);
        }
    }

    fn polyline(&mut self, points: &[(f64, f64)], width: i32) {
        let whole: Vec<_> = points.iter().map(|p| (p.0 as i32, p.1 as i32)).collect();
        for pair in whole.windows(2) {
            if width == 1 {
                self.thin_line(pair[0], pair[1]);
            } else {
                self.wide_line(pair[0], pair[1], width);
            }
        }
        if width == 1 {
            let last = whole[whole.len() - 1];
            self.point(last.0, last.1);
        }
    }

    fn thin_line(&mut self, (mut x, mut y): (i32, i32), (x1, y1): (i32, i32)) {
        let (dx, dy) = ((x1 - x).abs(), (y1 - y).abs());
        let (step_x, step_y) = ((x1 - x).signum(), (y1 - y).signum());
        let flat = dx > dy;
        let (long, short) = if flat { (dx, dy) } else { (dy, dx) };
        let mut error = 2 * short - long;
        for _ in 0..long {
            self.point(x, y);
            let sideways = error >= 0 && short > 0;
            if sideways {
                error -= 2 * long;
            }
            error += 2 * short;
            if flat || sideways {
                x += step_x;
            }
            if !flat || sideways {
                y += step_y;
            }
        }
    }

    fn wide_line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), width: i32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        if dx == 0 && dy == 0 {
            self.point(x0, y0);
            return;
        }
        let length = f64::from(dx).hypot(f64::from(dy));
        let half = f64::from(width - 1) / 2.0;
        let more = f64::from(round_up(half)) / length;
        let less = f64::from(round_down(half)) / length;
        let (dxmin, dxmax) = (round_down(less * f64::from(dy)), round_down(more * f64::from(dy)));
        let (dymin, dymax) = (round_down(less * f64::from(dx)), round_down(more * f64::from(dx)));
        let corners =
            [(x0 - dxmin, y0 + dymax), (x1 - dxmin, y1 + dymax), (x1 + dxmax, y1 - dymin), (x0 + dxmax, y0 - dymin)];
        let edges: Vec<_> = (0..4).map(|i| Edge::new(corners[i], corners[(i + 1) % 4])).collect();
        self.polygon(&edges);
    }

    fn polygon(&mut self, edges: &[Edge]) {
        let mut top = LARGE as i32 - 1;
        let mut bottom = 0;
        let mut sloped = Vec::new();
        for e in edges {
            top = top.min(e.ymin);
            bottom = bottom.max(e.ymax);
            if e.ymin == e.ymax {
                self.row(e.xmin, e.ymin, e.xmax);
            } else {
                sloped.push(e);
            }
        }
        let bottom = bottom.min(LARGE as i32);
        for y in top.max(0)..=bottom {
            let mut xs: Vec<f32> = Vec::new();
            for (i, e) in sloped.iter().enumerate() {
                if y < e.ymin || y > e.ymax {
                    continue;
                }
                let x = e.x_at(y);
                if y == e.ymax && y < bottom {
                    xs.extend([x, x]);
                } else if (y == e.ymin || y == e.ymax) && e.dx != 0.0 {
                    xs.push(join_corner(x, e, &sloped[..i], y));
                } else {
                    xs.push(x);
                }
            }
            xs.sort_by(f32::total_cmp);
            for &[from, to] in xs.as_chunks().0 {
                self.row(round_up(f64::from(from)), y, round_down(f64::from(to)));
            }
        }
    }

    /// A filled circle, drawn a row at a time.
    fn circle(&mut self, (x, y): (f64, f64), r: f64) {
        let (x0, y0) = ((x - r) as i32, (y - r) as i32);
        let (a, b) = ((x + r) as i32 - x0, (y + r) as i32 - y0);
        let mut quarter = Some(Quarter { a: a.into(), b: b.into(), x: a.into(), y: (b % 2).into() });
        while let Some(q) = quarter {
            // The widest point of each row comes first.
            for row in [q.y, -q.y] {
                let at = |v: i64, size: i32| ((v + i64::from(size)) / 2) as i32;
                self.row(x0 + at(-q.x, a), y0 + at(row, b), x0 + at(q.x, a));
            }
            quarter = q.next();
            while quarter.as_ref().is_some_and(|n| n.y <= q.y) {
                quarter = quarter.and_then(|n| n.next());
            }
        }
    }
}

/// Moves a corner so that two edges that meet don't leave a gap.
fn join_corner(x: f32, e: &Edge, earlier: &[&Edge], y: i32) -> f32 {
    for other in earlier {
        if (y != other.ymin && y != other.ymax) || other.dx == 0.0 || x.round() != other.x_at(y).round() {
            continue;
        }
        let next = y + if y == e.ymax { -1 } else { 1 };
        if next < other.ymin || next > other.ymax {
            continue;
        }
        let (mine, theirs) = (e.x_at(next), other.x_at(next));
        if x > mine + 1.0 && x > theirs + 1.0 {
            return mine.max(theirs).round() + 1.0;
        }
        if x < mine - 1.0 && x < theirs - 1.0 {
            return mine.min(theirs).round() - 1.0;
        }
        return x;
    }
    x
}

/// Walks the top right quarter of a circle from its side to its top.
struct Quarter {
    a: i64,
    b: i64,
    x: i64,
    y: i64,
}

impl Quarter {
    fn off_by(&self, x: i64, y: i64) -> i64 {
        let (a2, b2) = (self.a * self.a, self.b * self.b);
        (a2 * y * y + b2 * x * x - a2 * b2).abs()
    }

    fn next(&self) -> Option<Self> {
        if self.x == self.a % 2 && self.y == self.b {
            return None;
        }
        let mut best = (self.x, self.y + 2);
        if self.x > 1 {
            for other in [(self.x - 2, self.y + 2), (self.x - 2, self.y)] {
                if self.off_by(best.0, best.1) > self.off_by(other.0, other.1) {
                    best = other;
                }
            }
        }
        Some(Self { x: best.0, y: best.1, ..*self })
    }
}

/// Halves the picture with a Lanczos filter, columns after rows.
fn shrink(large: &[u8; LARGE * LARGE]) -> [u8; SIZE * SIZE] {
    const BITS: u32 = 32 - 8 - 2;
    let sinc = |x: f64| {
        if x == 0.0 {
            1.0
        } else {
            (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI)
        }
    };
    let scale = (LARGE / SIZE) as f64;
    let reach = 3.0 * scale;
    let filters: Vec<(usize, Vec<i32>)> = (0..SIZE)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            let start = ((center - reach + 0.5) as i32).max(0) as usize;
            let end = ((center + reach + 0.5) as usize).min(LARGE);
            let raw: Vec<f64> = (start..end)
                .map(|x| (x as f64 - center + 0.5) / scale)
                .map(|x| if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 })
                .collect();
            let sum: f64 = raw.iter().sum();
            let whole = raw.iter().map(|w| w / sum * f64::from(1 << BITS));
            (start, whole.map(|w| (if w < 0.0 { w - 0.5 } else { w + 0.5 }) as i32).collect())
        })
        .collect();
    let pixel = |(start, weights): &(usize, Vec<i32>), at: &dyn Fn(usize) -> u8| {
        let sum = weights.iter().enumerate().fold(1 << (BITS - 1), |s, (k, w)| s + w * i32::from(at(start + k)));
        (sum >> BITS).clamp(0, 255) as u8
    };
    let mut narrow = vec![0; SIZE * LARGE];
    for y in 0..LARGE {
        for (x, f) in filters.iter().enumerate() {
            narrow[y * SIZE + x] = pixel(f, &|at| large[y * LARGE + at]);
        }
    }
    let mut out = [0; SIZE * SIZE];
    for (y, f) in filters.iter().enumerate() {
        for x in 0..SIZE {
            out[y * SIZE + x] = pixel(f, &|at| narrow[at * SIZE + x]);
        }
    }
    out
}
