//! Turns pen strokes into the numbers that Nibla's own reader takes in.
//!
//! The network learned from numbers made by a Python program, so this must give the same
//! ones. The order of the sums matters too: a rounding difference can add or remove a
//! point. `tests/prepare_answers.py` runs the original, to compare with.
//!
//! To read ink, use `prepare_to_read`. `prepare` also takes lines that are too long to read
//! well, because the network was trained on a few of them.

/// Points nearer than this to the last kept one are dropped, in writing sizes.
const THINNING: f64 = 0.029;
/// Distance between points, in typical stroke sizes.
const SPACING: f64 = 0.08;
/// A very long stroke gets wider spacing instead of more points.
const MAX_STROKE_POINTS: usize = 96;
/// The longest line the network accepts.
const MAX_POINTS: usize = 2048;
/// Points are added at the end until the length is a multiple of this.
const PADDING: usize = 32;
/// Most numbers are kept between minus this and this.
const LIMIT: f64 = 4.0;

/// How many numbers describe one point.
pub const FEATURES: usize = 9;

type Point = (f64, f64);

/// One line of ink, ready for the network. Both lists are padded with zeros at the end.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    /// For each point: the step from the point before (x, y), whether a stroke starts here,
    /// whether it ends here, the jump from the stroke before (x, y), the place seen from the
    /// middle of the stroke (x, y), and the height in the line.
    pub features: Vec<[f32; FEATURES]>,
    /// Where each point is. x starts at 0, and y is 0 halfway down the ink.
    pub positions: Vec<[f32; 2]>,
    /// How many points are real. The rest is padding.
    pub points: usize,
}

/// Why a line can't be given to the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// There are no strokes, or all of them are empty.
    NoInk,
    /// A point is not a number, or is too far away to be written as a 32-bit one.
    BadPoint,
    /// The line needs this many points, which is more than the network takes. With fewer,
    /// most of its math would be lost, so the writer should hear "couldn't read this".
    TooLong { points: usize },
    /// The strokes don't fit in the network, however few points each one gets.
    TooManyStrokes,
}

/// The smallest box around some points.
#[derive(Clone, Copy)]
struct Bounds {
    low: Point,
    high: Point,
}

impl Bounds {
    fn around(points: &[Point]) -> Self {
        let mut bounds = Self { low: points[0], high: points[0] };
        for &(x, y) in points {
            bounds.low = (bounds.low.0.min(x), bounds.low.1.min(y));
            bounds.high = (bounds.high.0.max(x), bounds.high.1.max(y));
        }
        bounds
    }

    fn longer_side(&self) -> f64 {
        (self.high.0 - self.low.0).max(self.high.1 - self.low.1)
    }

    fn middle(&self) -> Point {
        ((self.low.0 + self.high.0) / 2.0, (self.low.1 + self.high.1) / 2.0)
    }
}

/// Strokes in any unit, with y growing downward, become the network's input. A line that is
/// too long is refused. Every program that reads ink should call this one.
pub fn prepare_to_read(strokes: &[Vec<Point>]) -> Result<Prepared, Refused> {
    let strokes = lay_out(strokes)?;
    // The spacing follows `typical_size`. Beside one long bar that is far too wide for the
    // digits, which hides a long line, so this counts by `writing_size`.
    let mut size = writing_size(&strokes);
    if size <= 0.0 || size > 1.0 {
        size = 1.0;
    }
    let points = count(&resample(&strokes, SPACING * size));
    if points > MAX_POINTS {
        return Err(Refused::TooLong { points });
    }
    Ok(describe(&resample(&strokes, SPACING)))
}

/// The same, but a line that is too long gets wider spacing and loses detail, as in training.
pub fn prepare(strokes: &[Vec<Point>]) -> Result<Prepared, Refused> {
    let strokes = lay_out(strokes)?;

    let mut spacing = SPACING;
    let mut spaced = resample(&strokes, spacing);
    while count(&spaced) > MAX_POINTS {
        spacing *= 1.25;
        spaced = resample(&strokes, spacing);
        // Like the original, this refuses even if the last try fits.
        if spacing > 100.0 {
            return Err(Refused::TooManyStrokes);
        }
    }
    Ok(describe(&spaced))
}

/// Cleaned, scaled, thinned and moved strokes, before they are spaced.
fn lay_out(strokes: &[Vec<Point>]) -> Result<Vec<Vec<Point>>, Refused> {
    let mut strokes = clean(strokes)?;
    scale(&mut strokes)?;
    thin(&mut strokes);
    move_to_start(&mut strokes)?;
    Ok(strokes)
}

fn count(strokes: &[Vec<Point>]) -> usize {
    let mut points = 0;
    for stroke in strokes {
        points += stroke.len();
    }
    points
}

/// Leaves out empty strokes, and points that equal the one before them.
fn clean(strokes: &[Vec<Point>]) -> Result<Vec<Vec<Point>>, Refused> {
    let mut cleaned = Vec::new();
    for stroke in strokes {
        if stroke.is_empty() {
            continue;
        }
        let mut kept: Vec<Point> = Vec::with_capacity(stroke.len());
        for &point in stroke {
            if !point.0.is_finite() || !point.1.is_finite() {
                return Err(Refused::BadPoint);
            }
            if kept.last() != Some(&point) {
                kept.push(point);
            }
        }
        cleaned.push(kept);
    }
    if cleaned.is_empty() {
        return Err(Refused::NoInk);
    }
    Ok(cleaned)
}

/// The usual size of one stroke, which stands in for the height of the line. Dots, under
/// 15% of the largest stroke, don't count. The size is the median of the rest.
fn typical_size(strokes: &[Vec<Point>]) -> f64 {
    let mut sizes = Vec::with_capacity(strokes.len());
    let mut largest = 0.0_f64;
    for stroke in strokes {
        let size = Bounds::around(stroke).longer_side();
        sizes.push(size);
        largest = largest.max(size);
    }
    if largest <= 0.0 {
        return 1.0;
    }
    sizes.retain(|&size| size >= 0.15 * largest);
    sizes.sort_by(f64::total_cmp);
    middle_of(&sizes)
}

/// The median of sorted sizes.
fn middle_of(sizes: &[f64]) -> f64 {
    let half = sizes.len() / 2;
    if sizes.len() % 2 == 1 {
        sizes[half]
    } else {
        (sizes[half - 1] + sizes[half]) / 2.0
    }
}

/// The stroke size that thinning follows. Never more than `typical_size`.
///
/// It is the same sum, except that dots are under 15% of the stroke a quarter of the way
/// down from the largest. One long fraction bar or root makes `typical_size` as long as the
/// bar itself, and thinning by that would take points away from every digit.
fn writing_size(strokes: &[Vec<Point>]) -> f64 {
    let mut sizes = Vec::with_capacity(strokes.len());
    for stroke in strokes {
        sizes.push(Bounds::around(stroke).longer_side());
    }
    sizes.sort_by(f64::total_cmp);
    let large = sizes[(sizes.len() - 1) * 3 / 4];
    sizes.retain(|&size| size >= 0.15 * large);
    middle_of(&sizes)
}

/// Drops points that are crowded together. Both ends of a stroke are kept.
///
/// A slow or resting pen gives many points that only shake. Every shake makes the stroke
/// longer, so it would get far more points than the thinned ink the network learned from.
fn thin(strokes: &mut [Vec<Point>]) {
    let limit = THINNING * writing_size(strokes);
    if limit <= 0.0 {
        return;
    }
    // The tiny bit forgives rounding, so the same ink in another unit keeps the same points.
    let nearest = limit * (1.0 - 1e-9);
    let nearest = nearest * nearest;
    for stroke in strokes {
        let end = stroke.len() - 1;
        let mut kept = vec![stroke[0]];
        let mut last = stroke[0];
        for (at, &point) in stroke.iter().enumerate().skip(1) {
            let across = point.0 - last.0;
            let down = point.1 - last.1;
            if at == end || across * across + down * down >= nearest {
                kept.push(point);
                last = point;
            }
        }
        *stroke = kept;
    }
}

/// Makes a typical stroke 1 long.
fn scale(strokes: &mut [Vec<Point>]) -> Result<(), Refused> {
    let size = typical_size(strokes);
    // Ink wider than the largest number has an endless size, and everything over it is 0.
    if !size.is_finite() {
        return Err(Refused::BadPoint);
    }
    for stroke in strokes.iter_mut() {
        for point in stroke.iter_mut() {
            *point = (point.0 / size, point.1 / size);
            if !point.0.is_finite() || !point.1.is_finite() {
                return Err(Refused::BadPoint);
            }
        }
    }
    Ok(())
}

/// Moves the ink so that x starts at 0 and y is 0 halfway down.
fn move_to_start(strokes: &mut [Vec<Point>]) -> Result<(), Refused> {
    let mut all = Vec::new();
    for stroke in strokes.iter() {
        all.extend_from_slice(stroke);
    }
    let bounds = Bounds::around(&all);
    let left = bounds.low.0;
    let halfway = bounds.middle().1;
    for stroke in strokes.iter_mut() {
        for point in stroke.iter_mut() {
            *point = (point.0 - left, point.1 - halfway);
            // The network gets 32-bit numbers. This also catches what overflowed above.
            if !(point.0 as f32).is_finite() || !(point.1 as f32).is_finite() {
                return Err(Refused::BadPoint);
            }
        }
    }
    Ok(())
}

/// Puts points at even distances along every stroke. Both ends are kept.
///
/// The original looks up all strokes in one long list of distances, so this does too. Doing
/// each stroke by itself would round differently.
fn resample(strokes: &[Vec<Point>], spacing: f64) -> Vec<Vec<Point>> {
    let mut points = Vec::new();
    // How far the pen has gone when it reaches each point, plus 1 for every stroke before.
    // That gap stops the lookup from mixing two strokes.
    let mut reached = Vec::new();
    // Where each stroke starts and ends, without the gaps.
    let mut spans = Vec::with_capacity(strokes.len());
    let mut travelled = 0.0;
    for (number, stroke) in strokes.iter().enumerate() {
        let start = travelled;
        for (at, &point) in stroke.iter().enumerate() {
            if at > 0 {
                let before = stroke[at - 1];
                // From libm, so that every device gives the same answer.
                travelled += libm::hypot(point.0 - before.0, point.1 - before.1);
            }
            points.push(point);
            reached.push(travelled + number as f64);
        }
        spans.push((start, travelled));
    }

    let mut spaced = Vec::with_capacity(strokes.len());
    // The places looked up almost always grow, so the search goes on from the last one.
    let mut near = 0;
    for (number, &(start, end)) in spans.iter().enumerate() {
        let length = end - start;
        // The tiny bit forgives rounding, so a length of exactly 25 steps gets 26 points.
        // Turning a negative number into usize gives 0.
        let steps = (length / spacing - 1e-9).ceil() as usize;
        let amount = steps.saturating_add(1).min(MAX_STROKE_POINTS);
        let mut stroke = Vec::with_capacity(amount);
        for place in 0..amount {
            let share = place as f64 / (amount - 1).max(1) as f64;
            let wanted = start + number as f64 + share * length;
            near = last_reached(&reached, wanted, near);
            stroke.push(between(&points, &reached, wanted, near));
        }
        spaced.push(stroke);
    }
    spaced
}

/// The last point that the pen reached at or before this distance.
fn last_reached(reached: &[f64], wanted: f64, near: usize) -> usize {
    let mut at = near;
    while at > 0 && reached[at] > wanted {
        at -= 1;
    }
    while at + 1 < reached.len() && reached[at + 1] <= wanted {
        at += 1;
    }
    at
}

/// The place at this distance, on the straight piece that starts at point `at`.
fn between(points: &[Point], reached: &[f64], wanted: f64, at: usize) -> Point {
    let from = points[at];
    if at + 1 == points.len() || wanted <= reached[at] {
        return from;
    }
    let to = points[at + 1];
    let piece = reached[at + 1] - reached[at];
    let further = wanted - reached[at];
    ((to.0 - from.0) / piece * further + from.0, (to.1 - from.1) / piece * further + from.1)
}

/// Writes the nine numbers for every point, and adds the padding.
fn describe(strokes: &[Vec<Point>]) -> Prepared {
    let points = count(strokes);
    let length = points.div_ceil(PADDING) * PADDING;
    let mut features = Vec::with_capacity(length);
    let mut positions = Vec::with_capacity(length);
    let mut before: Option<Point> = None;
    for stroke in strokes {
        let middle = Bounds::around(stroke).middle();
        for (at, &point) in stroke.iter().enumerate() {
            let mut row = [0.0; FEATURES];
            let mut moved = (0.0, 0.0);
            if let Some(before) = before {
                moved = (point.0 - before.0, point.1 - before.1);
            }
            if at == 0 {
                row[2] = 1.0;
                row[4] = limited(moved.0);
                row[5] = limited(moved.1);
            } else {
                // Always the normal spacing, even if this line got a wider one.
                row[0] = limited(moved.0 / SPACING);
                row[1] = limited(moved.1 / SPACING);
            }
            if at + 1 == stroke.len() {
                row[3] = 1.0;
            }
            row[6] = limited(point.0 - middle.0);
            row[7] = limited(point.1 - middle.1);
            row[8] = limited(point.1);
            features.push(row);
            positions.push([point.0 as f32, point.1 as f32]);
            before = Some(point);
        }
    }
    features.resize(length, [0.0; FEATURES]);
    positions.resize(length, [0.0; 2]);
    Prepared { features, positions, points }
}

fn limited(number: f64) -> f32 {
    number.clamp(-LIMIT, LIMIT) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `prepare` leaves strokes under 15% out of the size, so no point is ever further than
    /// 3.33 from the middle of its stroke. This limit can only be tested from in here.
    #[test]
    fn the_place_in_a_stroke_is_limited_to_4() {
        let across = describe(&[vec![(0.0, 0.0), (7.98, 0.0)], vec![(0.0, 0.0), (8.02, 0.0)]]);
        assert_eq!([across.features[0][6], across.features[1][6]], [-3.99, 3.99]);
        assert_eq!([across.features[2][6], across.features[3][6]], [-4.0, 4.0]);
        let down = describe(&[vec![(0.0, 0.0), (0.0, 7.98)], vec![(0.0, 0.0), (0.0, 8.02)]]);
        assert_eq!([down.features[0][7], down.features[1][7]], [-3.99, 3.99]);
        assert_eq!([down.features[2][7], down.features[3][7]], [-4.0, 4.0]);
    }
}
