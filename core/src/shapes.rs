//! Finds the shape somebody meant to draw, or says there is none.
//!
//! The app decides when to ask, such as when the pen is held still at the end of a stroke.
//! It gives [`snap`] the strokes of one drawing. The strokes are never changed.
//!
//! A wrong snap ruins what was written, and a missed one costs only another try. So every
//! step below asks for clear evidence, and answers "no shape" when two shapes fit about
//! equally well. Writing is mostly kept safe by [`SMALLEST`], because a big round O and a
//! circle are the same drawing.
//!
//! Every device must find the same shape. So, as in `smooth.rs`, this uses only `+ - * /`,
//! `sqrt` and rounding, and never `sin`, `atan2`, `hypot`, `powi` or `mul_add`.

use crate::{Channel, Stroke};

/// Drawings shorter than this never snap. It's half an inch (12.7 mm), taller than most writing.
pub const SMALLEST: i64 = 3600;

/// No shape here needs more strokes. A rectangle with a side drawn twice has 5.
const MOST_STROKES: usize = 6;

/// The ink is looked at in about this many evenly spaced points.
const SAMPLES: usize = 120;

// The next two are parts of the drawing's width or height, whichever is larger. That is quick to
// find for any amount of ink, unlike the longest distance across.

/// Longer ink than this is a scribble. A square drawn once is 4.0 when upright, and 2.8 on its corner.
const LONGEST_INK: f64 = 5.0;

/// Points closer together than this say nothing about the shape, such as while the pen is held still.
const STILL: f64 = 0.01;

// The limits below are parts of the drawing's size: the longest distance across it.

/// How far the ink may be from the shape on average (as a root mean square), and at worst.
const USUAL_MISS: f64 = 0.028;
const WORST_MISS: f64 = 0.09;

/// The same for a line. A line is the easiest to mistake for a bracket, so it's stricter.
const LINE_USUAL_MISS: f64 = 0.018;
const LINE_WORST_MISS: f64 = 0.045;

/// If both ends of a line turn off to the same side by this much, it's a shallow bracket.
const BOTH_ENDS_TURN: f64 = 0.035;

/// A line can be drawn in pieces, but one shorter than this is a dot or a comma beside it.
const SHORTEST_PIECE: f64 = 0.25;

/// Two strokes whose ends are this close continue each other.
const JOIN: f64 = 0.15;

/// The biggest opening at the corner of a triangle or rectangle.
const CORNER_OPENING: f64 = 0.13;

/// The biggest opening of a circle or ellipse, as a part of the length of its ink. About 45 degrees.
const ROUND_OPENING: f64 = 0.13;

/// Ink may go past where it should have ended by this part of its length.
const OVERSHOOT: f64 = 0.15;

/// The best shape has to fit this many times better than the next one.
const CLEARLY_BETTER: f64 = 1.25;

/// If one more side fits this many times better than a triangle, or 5 or 6 sides better than a
/// circle, then it was drawn with those sides.
const MORE_SIDES_BETTER: f64 = 1.7;

/// Ink this close to its shape needs no other explanation.
const HARDLY_MISSED: f64 = 0.01;

/// An ellipse at least this round is a circle. One flatter than the other limit could be a line.
const ROUND: f64 = 0.85;
const FLATTEST: f64 = 0.1;

/// The shortest side of a rectangle and the lowest height of a triangle.
const THINNEST: f64 = 0.1;

/// How far the drawn corners may be from the corners of the rectangle.
const CORNER_MISS: f64 = 0.06;

/// Each side needs ink this close to its middle, as a part of the side. Otherwise two close
/// lines, such as an equals sign, would be a rectangle without its short sides.
const SIDE_INK: f64 = 0.33;

/// The biggest opening in the ink of an arrow's wing or between it and the tip, as a part of the
/// wing. Without this, any marks above and below a line would be a head, as in a division sign.
const WING_OPENING: f64 = 0.3;

/// How far the line may stop before the tip, as a part of the longer wing. A comma after a
/// minus is a small bent stroke with more space before it.
const LINE_STOPS_SHORT: f64 = 0.45;

/// One wing can be this many times longer than the other. In a head smaller than `SMALL_HEAD`
/// of the arrow they must be more alike, because a comma looks most like a small head.
const UNEVEN: f64 = 2.0;
const UNEVEN_SMALL: f64 = 1.5;
const SMALL_HEAD: f64 = 0.09;

/// A place on the page, in hundredths of a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

/// A perfect shape, close to where it was drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Line {
        from: Point,
        to: Point,
    },
    Circle {
        center: Point,
        radius: i64,
    },
    /// `long` and `short` are where one end of each axis is.
    Ellipse {
        center: Point,
        long: Point,
        short: Point,
    },
    /// The corners in order around the shape. It can be at any angle.
    Rectangle {
        corners: [Point; 4],
    },
    Triangle {
        corners: [Point; 3],
    },
    /// `wings` are the two back ends of its head.
    Arrow {
        tail: Point,
        tip: Point,
        wings: [Point; 2],
    },
}

/// The shape that all these strokes draw together, or `None` if there isn't clearly one.
pub fn snap(strokes: &[Stroke]) -> Option<Shape> {
    if strokes.is_empty() || strokes.len() > MOST_STROKES {
        return None;
    }
    let mut paths = vec![];
    for stroke in strokes {
        paths.push(places(stroke)?);
    }

    // Work close to 0, so that nothing is lost to rounding on a far corner of a whiteboard.
    let origin = paths[0][0];
    let mut width = Range::new();
    let mut height = Range::new();
    for path in &mut paths {
        for place in path {
            *place = place.minus(origin);
            width.add(place.x);
            height.add(place.y);
        }
    }
    let box_size = width.length().max(height.length());
    if box_size <= 0.0 {
        return None;
    }

    let mut total = 0.0;
    for path in &mut paths {
        *path = without_rests(path, box_size * STILL);
        // A dot isn't part of any shape.
        if path.len() < 2 {
            return None;
        }
        total += length(path);
    }
    if total > box_size * LONGEST_INK {
        return None;
    }
    let spacing = total / SAMPLES as f64;
    for path in &mut paths {
        *path = evenly_spaced(path, spacing);
    }
    let size = longest_distance(&paths);
    if size < SMALLEST as f64 {
        return None;
    }

    let found = match joined(&paths, size) {
        Some(path) => lone_line(&paths, &path, size)
            .or_else(|| closed_shape(&path, size))
            .filter(|found| found.explains(&paths, size))
            .or_else(|| arrow(&paths, size, spacing)),
        None => arrow(&paths, size, spacing),
    };
    Some(found?.placed(origin))
}

// ---- Places and paths ----

/// A place, or the step from one place to another, that needn't be whole numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    x: f64,
    y: f64,
}

impl Place {
    fn plus(self, other: Place) -> Place {
        Place { x: self.x + other.x, y: self.y + other.y }
    }

    fn minus(self, other: Place) -> Place {
        Place { x: self.x - other.x, y: self.y - other.y }
    }

    fn times(self, factor: f64) -> Place {
        Place { x: self.x * factor, y: self.y * factor }
    }

    /// How far this step goes along another, times the other's length.
    fn dot(self, other: Place) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// How far this step goes to the side of another, times the other's length.
    fn cross(self, other: Place) -> f64 {
        self.x * other.y - self.y * other.x
    }

    fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    fn distance(self, other: Place) -> f64 {
        self.minus(other).length()
    }

    /// The same step turned a quarter.
    fn sideways(self) -> Place {
        Place { x: -self.y, y: self.x }
    }

    fn rounded(self) -> Point {
        Point { x: self.x.round() as i64, y: self.y.round() as i64 }
    }
}

/// The smallest and largest of some numbers.
struct Range {
    low: f64,
    high: f64,
}

impl Range {
    fn new() -> Range {
        Range { low: f64::INFINITY, high: f64::NEG_INFINITY }
    }

    fn add(&mut self, value: f64) {
        self.low = self.low.min(value);
        self.high = self.high.max(value);
    }

    fn length(&self) -> f64 {
        self.high - self.low
    }
}

/// How far some ink is from a shape.
#[derive(Clone, Copy)]
struct Miss {
    squares: f64,
    count: f64,
    worst: f64,
}

impl Miss {
    fn new() -> Miss {
        Miss { squares: 0.0, count: 0.0, worst: 0.0 }
    }

    fn add(&mut self, distance: f64) {
        self.squares += distance * distance;
        self.count += 1.0;
        self.worst = self.worst.max(distance);
    }

    /// The root mean square.
    fn usual(&self) -> f64 {
        (self.squares / self.count).sqrt()
    }

    fn is_small(&self, size: f64) -> bool {
        self.usual() <= size * USUAL_MISS && self.worst <= size * WORST_MISS
    }
}

/// Where a stroke went, or `None` if its points are broken.
fn places(stroke: &Stroke) -> Option<Vec<Place>> {
    let (xs, ys) = (stroke.points.get(&Channel::X)?, stroke.points.get(&Channel::Y)?);
    if xs.is_empty() || xs.len() != ys.len() {
        return None;
    }
    let mut places = vec![];
    for (&x, &y) in xs.iter().zip(ys) {
        places.push(Place { x: x as f64, y: y as f64 });
    }
    Some(places)
}

/// The path without points that are hardly any distance from the last one kept.
/// While the pen is held still it trembles, and that would look like a lot of ink.
fn without_rests(path: &[Place], least: f64) -> Vec<Place> {
    let mut kept = vec![path[0]];
    for &place in path {
        if place.distance(kept[kept.len() - 1]) >= least {
            kept.push(place);
        }
    }
    kept
}

fn length(path: &[Place]) -> f64 {
    let mut total = 0.0;
    for pair in path.windows(2) {
        total += pair[0].distance(pair[1]);
    }
    total
}

/// The same path with points about `step` apart, so slow parts don't count for more than fast ones.
fn evenly_spaced(path: &[Place], step: f64) -> Vec<Place> {
    let total = length(path);
    let pieces = (total / step).ceil().max(2.0);
    let mut out = vec![path[0]];
    let mut before = 0.0;
    for pair in path.windows(2) {
        let piece = pair[0].distance(pair[1]);
        while (out.len() as f64) < pieces && total * out.len() as f64 / pieces <= before + piece {
            let part = (total * out.len() as f64 / pieces - before) / piece;
            out.push(pair[0].plus(pair[1].minus(pair[0]).times(part)));
        }
        before += piece;
    }
    out.push(path[path.len() - 1]);
    out
}

fn longest_distance(paths: &[Vec<Place>]) -> f64 {
    let mut all = vec![];
    for path in paths {
        all.extend_from_slice(path);
    }
    let mut longest: f64 = 0.0;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            longest = longest.max(a.distance(*b));
        }
    }
    longest
}

// ---- Putting strokes together ----

/// All the strokes as one path, if each continues from an end of the others.
fn joined(paths: &[Vec<Place>], size: f64) -> Option<Vec<Place>> {
    let mut chain = paths[0].clone();
    let mut left = paths[1..].to_vec();
    while !left.is_empty() {
        // Find the closest pair of ends. The chain or the next path is turned round if need be.
        let mut best = f64::INFINITY;
        let mut choice = (0, false, false);
        for (i, path) in left.iter().enumerate() {
            for turn_chain in [false, true] {
                for turn_path in [false, true] {
                    let gap = end(&chain, !turn_chain).distance(end(path, turn_path));
                    if gap < best {
                        best = gap;
                        choice = (i, turn_chain, turn_path);
                    }
                }
            }
        }
        if best > size * JOIN {
            return None;
        }
        let (i, turn_chain, turn_path) = choice;
        let mut next = left.remove(i);
        if turn_chain {
            chain.reverse();
        }
        if turn_path {
            next.reverse();
        }
        let (stop, start) = meeting(&chain, &next);
        chain.truncate(stop + 1);
        chain.extend_from_slice(&next[start..]);
    }
    Some(chain)
}

fn end(path: &[Place], last: bool) -> Place {
    if last { path[path.len() - 1] } else { path[0] }
}

/// Where the end of one path meets the start of another, as a point of each.
/// Ink past there went too far.
fn meeting(before: &[Place], after: &[Place]) -> (usize, usize) {
    let from = before.len() - 1 - (before.len() as f64 * OVERSHOOT) as usize;
    let to = (after.len() as f64 * OVERSHOOT) as usize;
    let mut best = f64::INFINITY;
    let mut found = (before.len() - 1, 0);
    for i in (from..before.len()).rev() {
        for (k, place) in after.iter().enumerate().take(to + 1) {
            let gap = before[i].distance(*place);
            if gap < best {
                best = gap;
                found = (i, k);
            }
        }
    }
    found
}

// ---- Lines ----

/// The straight line that fits some points best: its middle, and a direction of length 1.
fn best_line(points: &[Place]) -> (Place, Place) {
    let mut sums = Sums::new();
    for point in points {
        sums.add(*point);
    }
    let (middle, xx, xy, yy) = sums.spread();
    (middle, main_direction(xx, xy, yy))
}

/// Running totals, for finding how points are spread out.
#[derive(Clone, Copy)]
struct Sums {
    count: f64,
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    yy: f64,
}

impl Sums {
    fn new() -> Sums {
        Sums { count: 0.0, x: 0.0, y: 0.0, xx: 0.0, xy: 0.0, yy: 0.0 }
    }

    fn add(&mut self, point: Place) {
        self.count += 1.0;
        self.x += point.x;
        self.y += point.y;
        self.xx += point.x * point.x;
        self.xy += point.x * point.y;
        self.yy += point.y * point.y;
    }

    /// The middle, and the summed squares around it.
    fn spread(&self) -> (Place, f64, f64, f64) {
        let middle = Place { x: self.x / self.count, y: self.y / self.count };
        let xx = self.xx - self.x * middle.x;
        let xy = self.xy - self.x * middle.y;
        let yy = self.yy - self.y * middle.y;
        (middle, xx, xy, yy)
    }

    /// The summed squares of the distances to the best line.
    fn off_line(&self) -> f64 {
        let (_, xx, xy, yy) = self.spread();
        let half = (xx - yy) / 2.0;
        ((xx + yy) / 2.0 - (half * half + xy * xy).sqrt()).max(0.0)
    }
}

/// The direction in which points with these squares are spread out most.
fn main_direction(xx: f64, xy: f64, yy: f64) -> Place {
    let half = (xx - yy) / 2.0;
    let root = (half * half + xy * xy).sqrt();
    // Two ways to write the same direction. Take the one that isn't close to 0.
    let direction = if half >= 0.0 { Place { x: root + half, y: xy } } else { Place { x: xy, y: root - half } };
    let long = direction.length();
    if long > 0.0 { direction.times(1.0 / long) } else { Place { x: 1.0, y: 0.0 } }
}

fn line(path: &[Place], size: f64) -> Option<Found> {
    let (middle, direction) = best_line(path);
    let mut miss = Miss::new();
    for place in path {
        miss.add(place.minus(middle).cross(direction).abs());
    }
    if miss.usual() > size * LINE_USUAL_MISS || miss.worst > size * LINE_WORST_MISS {
        return None;
    }
    // Ink that turns back over itself isn't clearly one line.
    let (first, last) = (path[0], path[path.len() - 1]);
    if length(path) > first.distance(last) * 1.12 {
        return None;
    }
    let on_line = |place: Place| middle.plus(direction.times(place.minus(middle).dot(direction)));
    Some(Found::Line(on_line(first), on_line(last)))
}

/// A line that is the whole drawing, so not a bracket, or a bar with a dot after it.
fn lone_line(paths: &[Vec<Place>], path: &[Place], size: f64) -> Option<Found> {
    let found = line(path, size)?;
    if paths.len() > 1 && paths.iter().any(|piece| length(piece) < size * SHORTEST_PIECE) {
        return None;
    }
    // Measure how far both ends are from the line through the ink between them.
    let end = path.len() / 8;
    let (middle, direction) = best_line(&path[end..path.len() - end]);
    let first = path[0].minus(middle).cross(direction);
    let last = path[path.len() - 1].minus(middle).cross(direction);
    let same_side = first * last > 0.0;
    if same_side && first.abs().min(last.abs()) > size * BOTH_ENDS_TURN {
        return None;
    }
    Some(found)
}

// ---- Closed shapes ----

/// A shape before it's put back in its place on the page and rounded.
enum Found {
    Line(Place, Place),
    Circle(Place, f64),
    Ellipse(Place, Place, Place),
    Rectangle([Place; 4]),
    Triangle([Place; 3]),
    Arrow(Place, Place, [Place; 2]),
}

impl Found {
    /// True if none of the ink is far away. The parts that went too far were left out until now,
    /// and a long one can be the stem of a P.
    fn explains(&self, paths: &[Vec<Place>], size: f64) -> bool {
        let mut miss = Miss::new();
        for place in paths.iter().flatten() {
            miss.add(match self {
                Found::Circle(center, radius) => (place.distance(*center) - radius).abs(),
                Found::Ellipse(center, long, short) => {
                    let (long, short) = (long.minus(*center), short.minus(*center));
                    let step = place.minus(*center);
                    let (a, b) = (long.length(), short.length());
                    off_ellipse(step.dot(long) / a, step.dot(short) / b, a, b)
                }
                Found::Rectangle(corners) => off_corners(*place, corners),
                Found::Triangle(corners) => off_corners(*place, corners),
                Found::Line(from, to) | Found::Arrow(from, to, _) => off_side(*place, *from, *to),
            });
        }
        miss.worst <= size * WORST_MISS
    }

    fn placed(self, origin: Place) -> Shape {
        let at = |place: Place| place.plus(origin).rounded();
        match self {
            Found::Line(from, to) => Shape::Line { from: at(from), to: at(to) },
            Found::Circle(center, radius) => Shape::Circle { center: at(center), radius: radius.round() as i64 },
            Found::Ellipse(center, long, short) => {
                Shape::Ellipse { center: at(center), long: at(long), short: at(short) }
            }
            Found::Rectangle(corners) => Shape::Rectangle { corners: corners.map(at) },
            Found::Triangle(corners) => Shape::Triangle { corners: corners.map(at) },
            Found::Arrow(tail, tip, wings) => Shape::Arrow { tail: at(tail), tip: at(tip), wings: wings.map(at) },
        }
    }
}

/// A circle, ellipse, rectangle or triangle, if one of them clearly fits best.
fn closed_shape(path: &[Place], size: f64) -> Option<Found> {
    // Drop the ink that went past the place where the ends meet.
    let (stop, start) = meeting(path, path);
    let path = &path[start..=stop];
    let opening = path[0].distance(path[path.len() - 1]);

    let mut fits = vec![];
    if opening <= length(path) * ROUND_OPENING {
        fits.extend(round_shape(path, size));
    }
    if opening <= size * CORNER_OPENING {
        fits.extend(triangle(path, size));
        fits.extend(rectangle(path, size));
    }
    fits.sort_by(|a, b| a.1.usual().total_cmp(&b.1.usual()));
    if fits.len() > 1 && fits[1].1.usual() < fits[0].1.usual() * CLEARLY_BETTER {
        return None;
    }
    let (found, miss) = fits.into_iter().next()?;
    let sides: &[usize] = match found {
        Found::Circle(..) | Found::Ellipse(..) => &[5, 6],
        Found::Triangle(..) => &[4],
        _ => &[],
    };
    if miss.usual() <= size * HARDLY_MISSED {
        return Some(found);
    }
    if !miss.is_small(size) || sides.iter().any(|sides| has_more_sides(path, *sides, &miss)) {
        return None;
    }
    Some(found)
}

/// The area inside a path, as if its ends were joined. Loops the other way round count as less.
fn area(path: &[Place]) -> f64 {
    let mut twice = path[path.len() - 1].cross(path[0]);
    for pair in path.windows(2) {
        twice += pair[0].cross(pair[1]);
    }
    twice.abs() / 2.0
}

/// True if the ink goes round once: an 8 has less area than its outline, and two loops have more.
fn goes_round_once(path: &[Place], whole: f64) -> bool {
    let part = area(path) / whole;
    (0.8..=1.2).contains(&part)
}

fn round_shape(path: &[Place], size: f64) -> Option<(Found, Miss)> {
    let mut middle = Place { x: 0.0, y: 0.0 };
    for place in path {
        middle = middle.plus(place.times(1.0 / path.len() as f64));
    }

    // Find the a to e that bring axx + bxy + cyy + dx + ey closest to 1 at every point.
    let mut table = [[0.0; 6]; 5];
    for place in path {
        let at = place.minus(middle).times(2.0 / size);
        let parts = [at.x * at.x, at.x * at.y, at.y * at.y, at.x, at.y, 1.0];
        for (row, first) in table.iter_mut().zip(parts) {
            for (cell, second) in row.iter_mut().zip(parts) {
                *cell += first * second;
            }
        }
    }
    let [a, b, c, d, e] = solve(table)?;

    // Only an ellipse has this above 0. Other curves run off the page.
    let bend = 4.0 * a * c - b * b;
    if bend <= 0.0 {
        return None;
    }
    let center = Place { x: (b * e - 2.0 * c * d) / bend, y: (b * d - 2.0 * a * e) / bend };
    let level = 1.0 + a * center.x * center.x + b * center.x * center.y + c * center.y * center.y;
    let half = (a - c) / 2.0;
    let root = (half * half + b * b / 4.0).sqrt();
    let average = (a + c) / 2.0;
    let (gentle, steep) = (average - root, average + root);
    if level <= 0.0 || gentle <= 0.0 {
        return None;
    }
    let long = (level / gentle).sqrt() * size / 2.0;
    let short = (level / steep).sqrt() * size / 2.0;
    let center = middle.plus(center.times(size / 2.0));
    // The curve bends least along its long axis, so that's across the main direction.
    let axis = main_direction(a, b / 2.0, c).sideways();

    if short < long * FLATTEST || !goes_round_once(path, std::f64::consts::PI * long * short) {
        return None;
    }
    let mut miss = Miss::new();
    let mut from_center = 0.0;
    for place in path {
        let step = place.minus(center);
        from_center += step.length() / path.len() as f64;
        miss.add(off_ellipse(step.dot(axis), step.cross(axis), long, short));
    }
    if short >= long * ROUND {
        let mut miss = Miss::new();
        for place in path {
            miss.add((place.distance(center) - from_center).abs());
        }
        return Some((Found::Circle(center, from_center), miss));
    }
    let ends = (center.plus(axis.times(long)), center.plus(axis.sideways().times(short)));
    Some((Found::Ellipse(center, ends.0, ends.1), miss))
}

/// About how far a place is from an ellipse around 0 with its long axis along x.
fn off_ellipse(x: f64, y: f64, long: f64, short: f64) -> f64 {
    let (u, v) = (x / long, y / short);
    let value = u * u + v * v - 1.0;
    let slope = 2.0 * ((u / long) * (u / long) + (v / short) * (v / short)).sqrt();
    // The middle of the ellipse has no slope, and is `short` away from it.
    if slope * short <= value.abs() { short } else { value.abs() / slope }
}

/// Solves 5 equations with 5 unknowns. Each row ends with what it should add up to.
fn solve(mut table: [[f64; 6]; 5]) -> Option<[f64; 5]> {
    for i in 0..5 {
        let mut best = i;
        for row in i + 1..5 {
            if table[row][i].abs() > table[best][i].abs() {
                best = row;
            }
        }
        table.swap(i, best);
        let chosen = table[i];
        // The points lie on a line, or on fewer than 5 places.
        if chosen[i].abs() < 1e-9 {
            return None;
        }
        for (k, row) in table.iter_mut().enumerate() {
            if k != i {
                let factor = row[i] / chosen[i];
                for (cell, from) in row.iter_mut().zip(chosen) {
                    *cell -= from * factor;
                }
            }
        }
    }
    let mut answer = [0.0; 5];
    for i in 0..5 {
        answer[i] = table[i][5] / table[i][i];
    }
    Some(answer)
}

/// The corners of the shape with this many straight sides that fits a closed path best.
fn best_corners(path: &[Place], sides: usize) -> Option<Vec<Place>> {
    let count = path.len();
    // Every start is tried, so look at every second point only.
    let step = 2;
    let spots = count / step;
    let least = 2;

    // `cost[from][more]` is how far the ink from one spot to `more` spots later is from a straight line.
    let mut cost = vec![vec![0.0; spots + 1]; spots];
    for (from, row) in cost.iter_mut().enumerate() {
        let mut sums = Sums::new();
        sums.add(path[from * step]);
        for (more, cell) in row.iter_mut().enumerate().skip(1) {
            for k in 1..=step {
                sums.add(path[((from + more - 1) * step + k) % count]);
            }
            *cell = sums.off_line();
        }
    }

    // For each start, the cheapest way to reach each spot with one more side each time.
    let mut best = f64::INFINITY;
    let mut chosen = vec![];
    for start in 0..spots {
        let mut reached = vec![vec![(f64::INFINITY, 0); spots + 1]; sides + 1];
        reached[0][0] = (0.0, 0);
        for side in 1..=sides {
            for to in side * least..=spots {
                for from in (side - 1) * least..=to - least {
                    let total = reached[side - 1][from].0 + cost[(start + from) % spots][to - from];
                    if total < reached[side][to].0 {
                        reached[side][to] = (total, from);
                    }
                }
            }
        }
        if reached[sides][spots].0 < best {
            best = reached[sides][spots].0;
            chosen.clear();
            let mut at = spots;
            for side in (1..=sides).rev() {
                chosen.push((start + at) * step);
                at = reached[side][at].1;
            }
            chosen.reverse();
        }
    }
    if chosen.len() != sides {
        return None;
    }

    // The best line through the middle of each side. Hands round off the corners themselves.
    let mut lines = vec![];
    for i in 0..sides {
        let to = chosen[i];
        let mut from = chosen[(i + sides - 1) % sides];
        while from >= to {
            from -= spots * step;
        }
        let trim = (to - from) / 8;
        let mut points = vec![];
        for k in from + trim..=to - trim {
            points.push(path[k % count]);
        }
        lines.push(best_line(&points));
    }
    let mut corners = vec![];
    for i in 0..sides {
        corners.push(crossing(lines[i], lines[(i + 1) % sides])?);
    }
    Some(corners)
}

/// Where two lines cross, unless they are nearly parallel.
fn crossing(one: (Place, Place), other: (Place, Place)) -> Option<Place> {
    let turn = one.1.cross(other.1);
    if turn.abs() < 0.1 {
        return None;
    }
    let along = other.0.minus(one.0).cross(other.1) / turn;
    Some(one.0.plus(one.1.times(along)))
}

fn off_side(place: Place, from: Place, to: Place) -> f64 {
    let side = to.minus(from);
    let along = (place.minus(from).dot(side) / side.dot(side)).clamp(0.0, 1.0);
    place.distance(from.plus(side.times(along)))
}

/// True if every side between these corners has ink near its middle.
fn sides_have_ink(path: &[Place], corners: &[Place]) -> bool {
    for i in 0..corners.len() {
        let (from, to) = (corners[i], corners[(i + 1) % corners.len()]);
        let middle = from.plus(to).times(0.5);
        let reach = from.distance(to) * SIDE_INK;
        if !path.iter().any(|place| place.distance(middle) <= reach) {
            return false;
        }
    }
    true
}

/// How far the ink is from the straight sides between these corners.
fn off_sides(path: &[Place], corners: &[Place]) -> Miss {
    let mut miss = Miss::new();
    for place in path {
        miss.add(off_corners(*place, corners));
    }
    miss
}

fn off_corners(place: Place, corners: &[Place]) -> f64 {
    let mut nearest = f64::INFINITY;
    for i in 0..corners.len() {
        nearest = nearest.min(off_side(place, corners[i], corners[(i + 1) % corners.len()]));
    }
    nearest
}

/// True if this many straight sides fit much better than a shape that misses by `miss`.
fn has_more_sides(path: &[Place], sides: usize, miss: &Miss) -> bool {
    match best_corners(path, sides) {
        Some(corners) => off_sides(path, &corners).usual() * MORE_SIDES_BETTER < miss.usual(),
        None => false,
    }
}

fn triangle(path: &[Place], size: f64) -> Option<(Found, Miss)> {
    let corners: [Place; 3] = best_corners(path, 3)?.try_into().ok()?;
    let whole = area(&corners);
    let mut longest: f64 = 0.0;
    for i in 0..3 {
        longest = longest.max(corners[i].distance(corners[(i + 1) % 3]));
    }
    // The lowest height is the one on the longest side.
    if 2.0 * whole < longest * size * THINNEST || longest > size * 1.3 || !goes_round_once(path, whole) {
        return None;
    }
    if !sides_have_ink(path, &corners) {
        return None;
    }
    let miss = off_sides(path, &corners);
    Some((Found::Triangle(corners), miss))
}

fn rectangle(path: &[Place], size: f64) -> Option<(Found, Miss)> {
    let drawn: [Place; 4] = best_corners(path, 4)?.try_into().ok()?;
    let middle = drawn[0].plus(drawn[1]).plus(drawn[2]).plus(drawn[3]).times(0.25);
    // Opposite sides together say which way the rectangle lies. The longer pair says more.
    let across = drawn[1].minus(drawn[0]).plus(drawn[2].minus(drawn[3])).times(0.5);
    let down = drawn[3].minus(drawn[0]).plus(drawn[2].minus(drawn[1])).times(0.5);
    let mut other = down.sideways().times(-1.0);
    if other.dot(across) < 0.0 {
        other = other.times(-1.0);
    }
    let both = across.plus(other);
    if both.length() <= 0.0 {
        return None;
    }
    let direction = both.times(1.0 / both.length());
    let upright = direction.sideways();
    let wide = across.dot(direction) / 2.0;
    let tall = down.dot(upright) / 2.0;
    let narrow = 2.0 * wide.abs().min(tall.abs());
    if narrow < size * THINNEST {
        return None;
    }
    let mut corners = drawn;
    for (corner, (x, y)) in corners.iter_mut().zip([(-wide, -tall), (wide, -tall), (wide, tall), (-wide, tall)]) {
        *corner = middle.plus(direction.times(x)).plus(upright.times(y));
    }
    // A leaning box, or one with a narrower top, is something else.
    for (corner, was) in corners.iter().zip(drawn) {
        if corner.distance(was) > (size * CORNER_MISS).min(narrow * 0.25) {
            return None;
        }
    }
    if !goes_round_once(path, area(&corners)) || !sides_have_ink(path, &corners) {
        return None;
    }
    let miss = off_sides(path, &corners);
    Some((Found::Rectangle(corners), miss))
}

// ---- Arrows ----

/// The longest straight piece of ink, as a stroke and its first and last point.
fn longest_piece(paths: &[Vec<Place>], size: f64) -> (usize, usize, usize) {
    let mut best = 0.0;
    let mut found = (0, 0, 0);
    for (i, path) in paths.iter().enumerate() {
        // Split the path where it's farthest from straight, until every piece is nearly straight.
        let mut left = vec![(0, path.len() - 1)];
        while let Some((from, to)) = left.pop() {
            let mut farthest = size * 0.05;
            let mut split = None;
            for k in from + 1..to {
                let off = off_piece(path[k], path[from], path[to]);
                if off > farthest {
                    farthest = off;
                    split = Some(k);
                }
            }
            if let Some(k) = split {
                left.push((from, k));
                left.push((k, to));
            } else if path[from].distance(path[to]) > best {
                best = path[from].distance(path[to]);
                found = (i, from, to);
            }
        }
    }
    found
}

/// The same as `off_side`, for ink whose two ends may be the same place.
fn off_piece(place: Place, from: Place, to: Place) -> f64 {
    if from == to { place.distance(from) } else { off_side(place, from, to) }
}

/// One straight line, and at one end two wings that lean back. The strokes can be in any order.
/// `spacing` is how far apart the points of a stroke are.
fn arrow(paths: &[Vec<Place>], size: f64, spacing: f64) -> Option<Found> {
    let (stroke, from, to) = longest_piece(paths, size);
    let Some(Found::Line(start, stop)) = line(&paths[stroke][from..=to], size) else {
        return None;
    };
    let mut rest = vec![];
    for (i, path) in paths.iter().enumerate() {
        for (k, place) in path.iter().enumerate() {
            if i != stroke || k < from || k > to {
                rest.push(*place);
            }
        }
    }
    head(&rest, start, stop, spacing).or_else(|| head(&rest, stop, start, spacing))
}

/// True if there is ink all along a wing, from the tip to its end, but for small openings.
fn wing_has_ink(rest: &[Place], tip: Place, end: Place, spacing: f64) -> bool {
    let wing = end.minus(tip);
    let reach = wing.length();
    let mut along = vec![];
    for place in rest {
        if off_side(*place, tip, end) <= reach * 0.25 {
            along.push(place.minus(tip).dot(wing) / reach);
        }
    }
    along.sort_by(|a, b| a.total_cmp(b));
    let mut reached = 0.0;
    for place in along {
        // Points on one stroke are this far apart, so that much isn't an opening.
        if place - reached > reach * WING_OPENING + spacing {
            return false;
        }
        reached = place.max(reached);
    }
    true
}

/// The arrow with this tail and tip, if the rest of the ink is its two wings.
fn head(rest: &[Place], tail: Place, tip: Place, spacing: f64) -> Option<Found> {
    let long = tail.distance(tip);
    let back = tail.minus(tip).times(1.0 / long);
    let side = back.sideways();

    // The line often stops just before the point of the head. Then the head is where it points.
    let mut short: f64 = 0.0;
    for place in rest {
        short = short.max(tip.minus(*place).dot(back));
    }
    let mut tip = tip;
    if short <= long * 0.1 {
        tip = tip.minus(back.times(short));
    }

    // The end of each wing is the farthest ink on that side.
    let mut wings = [(0.0, tip); 2];
    for place in rest {
        let step = place.minus(tip);
        let which = if step.dot(side) > 0.0 { 1 } else { 0 };
        if step.length() > wings[which].0 {
            wings[which] = (step.length(), *place);
        }
    }
    let (mut behind, mut beside) = (0.0, 0.0);
    for (reach, end) in wings {
        let step = end.minus(tip);
        // A wing is 5% to 60% of the arrow, and 15 to 70 degrees from its line.
        if reach < long * 0.05 || reach > long * 0.6 {
            return None;
        }
        let cosine = step.dot(back) / reach;
        if !(0.34..=0.966).contains(&cosine) {
            return None;
        }
        behind += step.dot(back) / 2.0;
        beside += step.dot(side).abs() / 2.0;
    }
    let (shorter, longer) = (wings[0].0.min(wings[1].0), wings[0].0.max(wings[1].0));
    let mut uneven = UNEVEN;
    if shorter < long * SMALL_HEAD {
        uneven = UNEVEN_SMALL;
    }
    if longer > shorter * uneven || short > longer * LINE_STOPS_SHORT {
        return None;
    }
    for place in rest {
        let off = off_side(*place, tip, wings[0].1).min(off_side(*place, tip, wings[1].1));
        if off > longer * 0.25 {
            return None;
        }
    }
    for (_, end) in wings {
        if !wing_has_ink(rest, tip, end, spacing) {
            return None;
        }
    }
    let base = tip.plus(back.times(behind));
    Some(Found::Arrow(tail, tip, [base.minus(side.times(beside)), base.plus(side.times(beside))]))
}
