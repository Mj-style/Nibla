//! Finds the strokes under an eraser, and cuts them.
//!
//! A stroke is the path of the pen's center, and its ink reaches half its width to each
//! side. The eraser takes the parts of that path where the ink would touch it. What is
//! left becomes new strokes, so ink that the eraser didn't touch stays where it was.
//!
//! A cut can fall between two measured points. Then a point is added at the cut, or else
//! erasing the middle of a long line with two points would take all of it.

use std::ops::RangeInclusive;

use serde_json::value::RawValue;

use crate::{Change, Channel, Entry, Error, List, Place, Result, Stroke, Uuid, page};

/// How deep the eraser must reach into a stroke to touch it, in hundredths of a point.
/// Cuts are rounded to whole hundredths, which moves the ink's edge by less than this.
/// So pressing twice in the same spot doesn't shave off a little more each time.
const GRAZE: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Takes away every stroke it touches.
    Stroke,
    /// Takes away only the part of a stroke that it touches.
    Precise,
}

/// The ink of one page, ready to be erased.
///
/// Making one reads every stroke, so keep it while the eraser is the chosen tool. Make a
/// new one if anything else changes the page, such as undo.
#[derive(Debug, Clone)]
pub struct Eraser {
    inks: Vec<Ink>,
}

/// A stroke that was erased, and what is left of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erased {
    pub was: Uuid,
    /// The pieces, in the order they were drawn. Empty if nothing is left.
    pub left: Vec<Entry>,
}

impl Erased {
    /// Puts the pieces where the stroke was. Lines and hints that used the stroke need
    /// changes too. Send all of them together, so that undo and saving never see half.
    pub fn changes(&self) -> Vec<Change> {
        let mut changes = vec![];
        let mut before = self.was;
        for entry in &self.left {
            changes.push(Change::Add { list: List::Items, entry: entry.clone(), place: Place::After(before) });
            before = entry.id().unwrap_or(before);
        }
        changes.push(Change::Remove { list: List::Items, id: self.was });
        changes
    }
}

impl Eraser {
    /// Takes the items of a page. Only strokes can be erased. Other items are skipped, and
    /// so are strokes too broken to draw.
    pub fn new(items: &[Entry]) -> Eraser {
        let mut inks = vec![];
        for entry in items {
            if let Some(ink) = Ink::new(entry) {
                inks.push(ink);
            }
        }
        Eraser { inks }
    }

    /// Moves a round eraser, `width` across, in a straight line. For a tap, `from` and `to`
    /// are the same. Gives the strokes that lost ink, which must be drawn again.
    pub fn rub(&mut self, kind: Kind, width: i64, from: (i64, i64), to: (i64, i64)) -> Vec<Uuid> {
        let tip = Tip {
            from: (from.0 as f64, from.1 as f64),
            to: (to.0 as f64, to.1 as f64),
            reach: width.max(0) as f64 / 2.0,
        };
        let mut changed = vec![];
        for ink in &mut self.inks {
            if ink.rub(kind, &tip) {
                changed.push(ink.id);
            }
        }
        changed
    }

    /// What to draw for a stroke while the eraser is still down. These pieces are only for
    /// showing: [`Eraser::lift`] gives them other ids.
    pub fn left_of(&self, id: Uuid) -> Result<Vec<Stroke>> {
        for ink in &self.inks {
            if ink.id == id {
                return ink.pieces();
            }
        }
        Err(Error::NoSuchEntry(id))
    }

    /// Call this when the eraser leaves the page. Gives every stroke that lost ink since the
    /// last time. The next rub works on the pieces.
    ///
    /// After an error nothing is erased, and the page and this eraser still agree.
    pub fn lift(&mut self) -> Result<Vec<Erased>> {
        let result = self.cut();
        match &result {
            Ok(all) => {
                let mut done = all.iter().peekable();
                let mut inks = vec![];
                for ink in std::mem::take(&mut self.inks) {
                    match done.next_if(|erased| erased.was == ink.id) {
                        Some(erased) => inks.extend(Eraser::new(&erased.left).inks),
                        None => inks.push(ink),
                    }
                }
                self.inks = inks;
            }
            Err(_) => {
                for ink in &mut self.inks {
                    ink.left = vec![ink.whole()];
                }
            }
        }
        result
    }

    fn cut(&self) -> Result<Vec<Erased>> {
        let mut all = vec![];
        for ink in &self.inks {
            if ink.left == [ink.whole()] {
                continue;
            }
            let mut left = vec![];
            for run in &ink.left {
                left.push(ink.entry_for(run)?);
            }
            all.push(Erased { was: ink.id, left });
        }
        Ok(all)
    }
}

/// The eraser's tip on its way from one place to another.
struct Tip {
    from: (f64, f64),
    to: (f64, f64),
    /// Half its width.
    reach: f64,
}

impl Tip {
    /// How far the ink at this point is from the eraser. Below 0, the eraser touches it.
    fn gap(&self, point: Point) -> f64 {
        let along = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        let squared = along.0 * along.0 + along.1 * along.1;
        // How far along its way the eraser comes nearest, from 0 to 1.
        let mut part = 0.0;
        if squared > 0.0 {
            part = ((point.x - self.from.0) * along.0 + (point.y - self.from.1) * along.1) / squared;
            part = part.clamp(0.0, 1.0);
        }
        let x = point.x - (self.from.0 + part * along.0);
        let y = point.y - (self.from.1 + part * along.1);
        (x * x + y * y).sqrt() - self.reach - point.reach
    }
}

#[derive(Debug, Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
    /// Half the width of the ink here.
    reach: f64,
}

impl Point {
    /// The point this far on the way to `next`, from 0 to 1.
    fn toward(self, next: Point, part: f64) -> Point {
        Point {
            x: self.x + (next.x - self.x) * part,
            y: self.y + (next.y - self.y) * part,
            reach: self.reach + (next.reach - self.reach) * part,
        }
    }
}

/// A place along a stroke. 3.0 is point 3, and 3.5 is halfway from there to point 4.
type PlaceOn = f64;

/// The part of a stroke between two places. For what is left, both ends belong to it. For
/// what the eraser takes, they don't: there the ink only just meets the eraser.
type Run = (PlaceOn, PlaceOn);

/// One stroke, with what finding it under the eraser needs. That is kept apart from the
/// saved stroke, because going through the JSON for every move would be far too slow.
#[derive(Debug, Clone)]
struct Ink {
    id: Uuid,
    entry: Entry,
    points: Vec<Point>,
    /// The box around all of its ink: left, top, right, bottom.
    bounds: [f64; 4],
    /// What the eraser hasn't taken yet, in order.
    left: Vec<Run>,
}

impl Ink {
    fn new(entry: &Entry) -> Option<Ink> {
        if entry.kind() != Some("stroke") {
            return None;
        }
        let id = entry.id()?;
        let stroke = Stroke::from_entry(entry).ok()?;
        let (x, y) = (&stroke.points[&Channel::X], &stroke.points[&Channel::Y]);
        let widths = stroke.points.get(&Channel::Width);
        let mut points = Vec::with_capacity(x.len());
        let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for i in 0..x.len() {
            let width = match widths {
                Some(widths) => widths[i],
                None => stroke.width,
            };
            let point = Point { x: x[i] as f64, y: y[i] as f64, reach: width as f64 / 2.0 };
            bounds[0] = bounds[0].min(point.x - point.reach);
            bounds[1] = bounds[1].min(point.y - point.reach);
            bounds[2] = bounds[2].max(point.x + point.reach);
            bounds[3] = bounds[3].max(point.y + point.reach);
            points.push(point);
        }
        let mut ink = Ink { id, entry: entry.clone(), points, bounds, left: vec![] };
        ink.left = vec![ink.whole()];
        Some(ink)
    }

    fn whole(&self) -> Run {
        (0.0, (self.points.len() - 1) as f64)
    }

    /// Takes away what is under the eraser. True if that was anything.
    fn rub(&mut self, kind: Kind, tip: &Tip) -> bool {
        if self.left.is_empty() || !self.is_near(tip) {
            return false;
        }
        let (taken, touched) = self.under(tip);
        if !touched {
            return false;
        }
        let mut left = self.left.clone();
        for run in taken {
            left = without(&left, run);
        }
        if left == self.left {
            return false; // It was all gone already.
        }
        if kind == Kind::Stroke {
            left = vec![];
        }
        self.left = left;
        true
    }

    /// A quick check that rules out nearly every stroke on the page.
    fn is_near(&self, tip: &Tip) -> bool {
        let [left, top, right, bottom] = self.bounds;
        tip.from.0.min(tip.to.0) - tip.reach < right
            && tip.from.0.max(tip.to.0) + tip.reach > left
            && tip.from.1.min(tip.to.1) - tip.reach < bottom
            && tip.from.1.max(tip.to.1) + tip.reach > top
    }

    /// The parts of the whole stroke under the eraser, and whether it is more than a graze.
    fn under(&self, tip: &Tip) -> (Vec<Run>, bool) {
        let mut runs = vec![];
        let mut gap = tip.gap(self.points[0]);
        let mut touched = gap < -GRAZE;
        // Where the part we are in began. A run may start before the first point, or end
        // after the last one, to show that this point is taken too.
        let mut open: Option<PlaceOn> = None;
        if gap < 0.0 {
            open = Some(-1.0);
        }
        for i in 1..self.points.len() {
            let next_gap = tip.gap(self.points[i]);
            if let Some(under) = segment_under(tip, self.points[i - 1], self.points[i], gap, next_gap) {
                let before = (i - 1) as f64;
                let start = open.take().unwrap_or(before + under.start);
                if next_gap < 0.0 {
                    open = Some(start);
                } else {
                    runs.push((start, before + under.end));
                }
                if under.deepest < -GRAZE {
                    touched = true;
                }
            }
            gap = next_gap;
        }
        if let Some(start) = open {
            runs.push((start, self.points.len() as f64));
        }
        (runs, touched)
    }

    fn pieces(&self) -> Result<Vec<Stroke>> {
        let stroke = Stroke::from_entry(&self.entry)?;
        let mut pieces = vec![];
        for run in &self.left {
            pieces.push(piece(&stroke, &places_in(&stroke, run)));
        }
        Ok(pieces)
    }

    /// One piece as an item for the page, with everything a newer Nibla added to the stroke.
    fn entry_for(&self, run: &Run) -> Result<Entry> {
        let stroke = Stroke::from_entry(&self.entry)?;
        let places = places_in(&stroke, run);
        let known = page::fields(piece(&stroke, &places).to_entry()?.json())?;
        let mut merged = page::fields(self.entry.json())?;
        let mut points = page::fields(&merged["points"])?;
        for json in points.values_mut() {
            if let Some(values) = unknown_values(json, self.points.len()) {
                *json = unknown_piece(&values, &places);
            }
        }
        points.extend(page::fields(&known["points"])?);
        merged.extend(known);
        merged.insert("points".into(), page::write(&points));
        Entry::parse(&page::write(&merged))
    }
}

/// The part of one segment that is under the eraser. 0 is its first point and 1 its second.
struct Under {
    start: f64,
    end: f64,
    /// The smallest gap in it.
    deepest: f64,
}

/// Finds what is under the eraser between points `a` and `b`, given the gap at both.
///
/// Along a straight segment the gap goes down, then up, and never down again. That stays
/// true if the eraser moves in a straight line and if the ink gets wider. So only one part
/// can be under it, and stepping toward the lowest gap always finds that part.
fn segment_under(tip: &Tip, a: Point, b: Point, gap_a: f64, gap_b: f64) -> Option<Under> {
    let length = ((b.x - a.x) * (b.x - a.x) + (b.y - a.y) * (b.y - a.y)).sqrt();
    // The gap can't change by more than this on the way.
    let change = length + (b.reach - a.reach).abs();
    // Rounding can put an end that is exactly on the edge a hair under it, so look at both ends too.
    if gap_a >= 0.0 && gap_b >= 0.0 && gap_a + gap_b >= change {
        return None; // So it can't get below 0. This is true for nearly every segment.
    }
    let gap_at = |part: f64| tip.gap(a.toward(b, part));

    let (mut lowest, mut deepest) = (0.0, gap_a);
    if gap_b < gap_a {
        (lowest, deepest) = (1.0, gap_b);
    }
    if deepest >= -GRAZE {
        // Neither end is deep. Look between them, by dropping the worse third each time.
        let (mut low, mut high) = (0.0, 1.0);
        while (high - low) * change > 0.001 {
            let third = (high - low) / 3.0;
            if gap_at(low + third) < gap_at(high - third) {
                high -= third;
            } else {
                low += third;
            }
        }
        let middle = (low + high) / 2.0;
        if gap_at(middle) < deepest {
            (lowest, deepest) = (middle, gap_at(middle));
        }
    }
    if deepest >= 0.0 {
        return None;
    }

    // Halves the way between a place outside the eraser and one under it, until they meet.
    let edge = |mut outside: f64, mut under: f64| {
        for _ in 0..50 {
            let middle = (outside + under) / 2.0;
            if gap_at(middle) < 0.0 {
                under = middle;
            } else {
                outside = middle;
            }
        }
        outside
    };
    let (mut start, mut end) = (0.0, 1.0);
    if gap_a >= 0.0 {
        start = edge(0.0, lowest);
    }
    if gap_b >= 0.0 {
        end = edge(1.0, lowest);
    }
    Some(Under { start, end, deepest })
}

/// What stays of these runs when one part is taken out.
fn without(runs: &[Run], taken: Run) -> Vec<Run> {
    let mut left = vec![];
    for &(start, end) in runs {
        if taken.1 <= start || taken.0 >= end {
            left.push((start, end));
            continue;
        }
        if taken.0 >= start {
            left.push((start, taken.0));
        }
        if taken.1 <= end {
            left.push((taken.1, end));
        }
    }
    left
}

/// Where the points of a piece come from: every measured point in the run, and each cut.
fn places_in(stroke: &Stroke, run: &Run) -> Vec<PlaceOn> {
    let ink_at = |place| {
        let mut width = stroke.width;
        if stroke.points.contains_key(&Channel::Width) {
            width = value_at(stroke, Channel::Width, place);
        }
        (value_at(stroke, Channel::X, place), value_at(stroke, Channel::Y, place), width)
    };
    let measured: RangeInclusive<usize> = run.0.ceil() as usize..=run.1.floor() as usize;
    let mut places = vec![];
    for i in measured.clone() {
        places.push(i as f64);
    }
    // A cut that rounds to the same spot and width as the point beside it would add nothing.
    let is_cut = |place: PlaceOn| place.fract() != 0.0;
    if is_cut(run.0) && (places.is_empty() || ink_at(run.0) != ink_at(places[0])) {
        places.insert(0, run.0);
    }
    if is_cut(run.1) && (places.is_empty() || ink_at(run.1) != ink_at(places[places.len() - 1])) {
        places.push(run.1);
    }
    places
}

/// A new stroke through these places, with its own id and its real start time.
fn piece(stroke: &Stroke, places: &[PlaceOn]) -> Stroke {
    let mut piece = stroke.clone();
    piece.id = Uuid::new_v4();
    for (channel, values) in &mut piece.points {
        values.clear();
        for place in places {
            values.push(value_at(stroke, *channel, *place));
        }
    }
    if let Some(times) = piece.points.get_mut(&Channel::T) {
        let first = times[0];
        for time in times {
            *time -= first;
        }
        piece.start += first as u64;
    }
    piece
}

/// What a channel holds at a place. Measured points come back exactly as they were.
fn value_at(stroke: &Stroke, channel: Channel, place: PlaceOn) -> i64 {
    let values = &stroke.points[&channel];
    let before = values[place.floor() as usize];
    let part = place.fract();
    if part == 0.0 {
        return before;
    }
    let mut difference = values[place.floor() as usize + 1] - before;
    if channel != Channel::Azimuth && channel != Channel::Roll {
        return before + (difference as f64 * part).round() as i64;
    }
    // Directions go around in a circle, so take the short way: from 350 to 10 is 20.
    difference = difference.rem_euclid(360);
    if difference > 180 {
        difference -= 360;
    }
    let mut angle = before + (difference as f64 * part).round() as i64;
    if channel == Channel::Azimuth {
        return angle.rem_euclid(360);
    }
    if angle > 180 {
        angle -= 360;
    } else if angle < -180 {
        angle += 360;
    }
    angle
}

/// The plain values of a channel this version doesn't know. `None` if it isn't one whole
/// number for each point. Then it can't be cut, and every piece keeps it as it is.
fn unknown_values(json: &str, count: usize) -> Option<Vec<i64>> {
    let saved: Vec<&RawValue> = serde_json::from_str(json).ok()?;
    if saved.len() != count {
        return None;
    }
    let mut values = vec![];
    let mut sum: i128 = 0;
    for difference in saved {
        sum = sum.checked_add(page::whole(difference.get())?)?;
        values.push(i64::try_from(sum).ok()?);
    }
    Some(values)
}

/// An unknown channel for one piece, as differences. We can't know what lies between two
/// points, so a cut takes the value of the nearest one.
fn unknown_piece(values: &[i64], places: &[PlaceOn]) -> String {
    let mut differences = vec![];
    let mut before = 0;
    for place in places {
        let value = i128::from(values[place.round() as usize]);
        differences.push((value - before).to_string());
        before = value;
    }
    format!("[{}]", differences.join(","))
}
