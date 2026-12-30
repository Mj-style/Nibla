//! Turns raw ink into the curve to draw, so the iPad and Chrome draw the same ink.
//!
//! Each point is replaced by an average of the ink a short way before and after it. That
//! evens out shaking and rounds bends. Sharp corners and both ends of a stroke stay put.
//! The stroke itself is never changed.
//!
//! Every device must get the same bytes. So this uses only `+ - * /`, `sqrt` and rounding
//! to whole numbers, which give the same answer on every device. Don't add `sin`, `atan2`,
//! `hypot`, `powi` or `mul_add` here, because those can differ in the last digit.

use crate::{Channel, Stroke};

/// The amount to use until the writer picks another. It's very light.
pub const DEFAULT_AMOUNT: f64 = 0.25;

/// The furthest the curve can be from the raw ink, at amount 1. Half a point.
/// Smaller amounts have a smaller limit: at 0.25, about an eighth of a point.
pub const MAX_STRAY: i64 = 50;

/// How far the average reaches each way along the ink, at amount 1.
const REACH: f64 = 600.0;

/// A reach shorter than this, a hundredth of a point, can't move anything.
const SHORTEST_REACH: f64 = 1.0;

/// Extra points closer together than this would make no difference you can see.
const SHORTEST_STEP: f64 = 20.0;

/// A corner is found by comparing the direction of the ink this far before and after it.
const CORNER_REACH: f64 = 150.0;

/// A turn sharper than 60 degrees is a corner. This is the cosine of 60 degrees.
const CORNER_COSINE: f64 = 0.5;

/// One point of the curve, in hundredths of a point like the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurvePoint {
    pub x: i64,
    pub y: i64,
    pub width: i64,
}

/// The curve to draw for a stroke. Join its points with straight lines that have round
/// ends, and let the width change evenly from one point to the next.
///
/// `amount` runs from 0, the exact ink, to 1. Above 0, points on the same spot become one
/// point with the widest width, and long pieces get extra points where they bend.
pub fn curve(stroke: &Stroke, amount: f64) -> Vec<CurvePoint> {
    let raw = raw_points(stroke);
    if amount.is_nan() || amount <= 0.0 || raw.is_empty() {
        return raw;
    }
    let amount = amount.min(1.0);
    let reach = REACH * amount;
    // Rounding to whole numbers can move a point by up to 1 more.
    let stray = (MAX_STRAY - 1) as f64 * amount;

    let path = Path::new(&raw);
    let fixed = path.fixed_spots();
    let last = path.spots.len() - 1;
    let mut drawn = vec![];

    // Smooth the ink between each fixed spot and the next, without looking past them.
    for pair in fixed.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let piece = Piece { path: &path, start: path.spots[from].along, end: path.spots[to].along, reach, stray };
        for i in from..to {
            let here = path.spots[i].along;
            let next = path.spots[i + 1].along;
            let half = (next - here) / 2.0;
            drawn.push(piece.smooth(i, here));

            // The curve bends only within reach of a spot, so that's where extra points help:
            // up to two after this spot and two before the next, which may share the middle.
            // Beside a fixed spot it doesn't bend.
            let near = reach.min(half);
            if near / 2.0 < SHORTEST_STEP {
                continue;
            }
            if i != from {
                drawn.push(piece.smooth(i, here + near / 2.0));
                drawn.push(piece.smooth(i, here + near));
            }
            if i + 1 != to {
                if i == from || near < half {
                    drawn.push(piece.smooth(i, next - near));
                }
                drawn.push(piece.smooth(i, next - near / 2.0));
            }
        }
    }
    drawn.push(path.spots[last].place.rounded());
    drawn
}

/// The stroke's own points. A stroke without a width at each point has one width throughout.
fn raw_points(stroke: &Stroke) -> Vec<CurvePoint> {
    let (Some(xs), Some(ys)) = (stroke.points.get(&Channel::X), stroke.points.get(&Channel::Y)) else {
        return vec![];
    };
    let widths = stroke.points.get(&Channel::Width);
    let mut points = vec![];
    for (i, (&x, &y)) in xs.iter().zip(ys).enumerate() {
        let mut width = stroke.width;
        if let Some(widths) = widths
            && let Some(&own) = widths.get(i)
        {
            width = own;
        }
        points.push(CurvePoint { x, y, width });
    }
    points
}

/// A position and width that needn't be whole numbers.
#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
    width: f64,
}

impl Place {
    /// The place a `part` of the way to another: 0 is here and 1 is there.
    fn toward(self, other: Place, part: f64) -> Place {
        Place {
            x: self.x + (other.x - self.x) * part,
            y: self.y + (other.y - self.y) * part,
            width: self.width + (other.width - self.width) * part,
        }
    }

    fn distance(self, other: Place) -> f64 {
        let (x, y) = (other.x - self.x, other.y - self.y);
        (x * x + y * y).sqrt()
    }

    fn rounded(self) -> CurvePoint {
        CurvePoint { x: self.x.round() as i64, y: self.y.round() as i64, width: self.width.round() as i64 }
    }
}

/// A place the pen went, and how far along the ink it is.
struct Spot {
    place: Place,
    along: f64,
}

/// The raw ink as spots joined by straight lines. No spot is in the same place as the next.
/// So each is at least 1 further along, which limits how many can be within reach.
struct Path {
    spots: Vec<Spot>,
}

impl Path {
    fn new(raw: &[CurvePoint]) -> Path {
        let mut spots: Vec<Spot> = vec![];
        for point in raw {
            let place = Place { x: point.x as f64, y: point.y as f64, width: point.width as f64 };
            let mut along = 0.0;
            if let Some(before) = spots.last_mut() {
                let step = before.place.distance(place);
                if step == 0.0 {
                    before.place.width = before.place.width.max(place.width);
                    continue;
                }
                along = before.along + step;
            }
            spots.push(Spot { place, along });
        }
        Path { spots }
    }

    /// The place at `along`, which must lie between spot `i` and the next.
    fn at(&self, i: usize, along: f64) -> Place {
        let (a, b) = (&self.spots[i], &self.spots[i + 1]);
        a.place.toward(b.place, (along - a.along) / (b.along - a.along))
    }

    /// The spots that smoothing must not move: both ends, and the corners between them.
    fn fixed_spots(&self) -> Vec<usize> {
        let last = self.spots.len() - 1;
        let mut fixed = vec![0];
        // The latest corner and its cosine. A smaller cosine is a sharper turn.
        let mut corner: Option<(usize, f64)> = None;
        for i in 1..last {
            let Some(cosine) = self.turn(i) else {
                continue;
            };
            if cosine >= CORNER_COSINE {
                continue;
            }
            // Spots around a corner also seem to turn, so keep only the sharpest.
            if let Some((best, best_cosine)) = corner {
                if self.spots[i].along - self.spots[best].along > CORNER_REACH {
                    fixed.push(best);
                } else if cosine >= best_cosine {
                    continue;
                }
            }
            corner = Some((i, cosine));
        }
        if let Some((best, _)) = corner {
            fixed.push(best);
        }
        if last > 0 {
            fixed.push(last);
        }
        fixed
    }

    /// The cosine of how far the ink turns at spot `i`: 1 is straight on and -1 is straight
    /// back. `None` if it's too near an end to tell.
    fn turn(&self, i: usize) -> Option<f64> {
        let here = &self.spots[i];
        let (start, end) = (here.along - CORNER_REACH, here.along + CORNER_REACH);
        if start < 0.0 || end > self.spots[self.spots.len() - 1].along {
            return None;
        }
        let mut before = i - 1;
        while self.spots[before].along > start {
            before -= 1;
        }
        let mut after = i;
        while self.spots[after + 1].along < end {
            after += 1;
        }
        let (a, b, c) = (self.at(before, start), here.place, self.at(after, end));
        let lengths = a.distance(b) * b.distance(c);
        if lengths == 0.0 {
            return None;
        }
        Some(((b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y)) / lengths)
    }
}

/// The ink between two fixed spots, and how strongly to smooth it.
struct Piece<'a> {
    path: &'a Path,
    start: f64,
    end: f64,
    reach: f64,
    stray: f64,
}

impl Piece<'_> {
    /// The drawn point for the place at `along`, which lies between spot `i` and the next.
    fn smooth(&self, i: usize, along: f64) -> CurvePoint {
        let raw = self.path.at(i, along);
        // Reach equally far both ways, or points near the ends would be pulled inward.
        let reach = self.reach.min(along - self.start).min(self.end - along);
        if reach < SHORTEST_REACH {
            return raw.rounded();
        }
        let average = self.average(i, along, reach);
        let mut drawn = average;
        let moved = raw.distance(average);
        if moved > self.stray {
            drawn = raw.toward(average, self.stray / moved);
            drawn.width = average.width;
        }
        drawn.rounded()
    }

    /// The average of the ink up to `reach` either side of `along`, which lies between spot
    /// `i` and the next.
    ///
    /// A plain average would pull a round loop inward and make it smaller. So for the
    /// position, the middle counts for more and the far ends count slightly against it.
    /// That keeps the shape of any gentle bend. (It's the middle of the parabola that fits
    /// the ink best, also called a Savitzky-Golay filter.) The width uses a plain average,
    /// so it's never wider or narrower than the pen was.
    fn average(&self, i: usize, along: f64, reach: f64) -> Place {
        let spots = &self.path.spots;
        let (start, end) = (along - reach, along + reach);
        let mut first = i;
        while first > 0 && spots[first].along > start {
            first -= 1;
        }
        // Adding up differences from one spot keeps the numbers small and exact.
        let origin = spots[i].place;
        let mut total = Place { x: 0.0, y: 0.0, width: 0.0 };
        let mut segment = first;
        while segment + 1 < spots.len() && spots[segment].along < end {
            let from = start.max(spots[segment].along);
            let to = end.min(spots[segment + 1].along);
            // Simpson's rule: the two ends once and the middle four times, divided by 6.
            // For a straight line with these weights, it's the exact total.
            for (place, times) in [(from, 1.0), ((from + to) / 2.0, 4.0), (to, 1.0)] {
                let ink = self.path.at(segment, place);
                let share = times * (to - from) / 6.0;
                let away = (place - along) / reach;
                let weight = (9.0 - 15.0 * away * away) / 4.0;
                total.x += (ink.x - origin.x) * weight * share;
                total.y += (ink.y - origin.y) * weight * share;
                total.width += (ink.width - origin.width) * share;
            }
            segment += 1;
        }
        let length = 2.0 * reach;
        Place {
            x: origin.x + total.x / length,
            y: origin.y + total.y / length,
            width: origin.width + total.width / length,
        }
    }
}
