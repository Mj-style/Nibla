//! Scribble to erase: tells a quick scribble over ink from writing, and names the ink under it.
//!
//! The app asks [`erased_by`] once, when the pen lifts. Nothing is changed here. If strokes
//! are named, the app removes them and throws the scribble away, in one undo step. Lines and
//! hints that used those strokes need changes too, as they do with the eraser. If none are
//! named, the stroke is ordinary ink.
//!
//! **This must be off until the writer turns it on.** The switch belongs to the app, among its
//! pen settings. While it is off, the app doesn't call this. It isn't saved in a page, because
//! it says how one person writes, not what is on the paper.
//!
//! Losing ink is far worse than having to scribble again. So every step asks for clear
//! evidence, and any doubt keeps everything. A scribble
//!
//! 1. is quick, so slow shading stays;
//! 2. goes back and forth at least six times over nearly the same path, so m, w, a capital
//!    sigma, circles and crossing out with a line or two stay;
//! 3. covers more than half of each stroke it takes, so an axis, a box around an answer or a long
//!    fraction bar stays;
//! 4. crosses one of them twice or several once, and not just with the ends of its passes, so
//!    hatching up to a line doesn't take the line;
//! 5. is largely on or near the ink it takes, and that is most of the ink in its way. So hatching
//!    a region doesn't take the label in it, and a wavy line through a word takes nothing.
//!
//! It can still be wrong. Quick shading in one stroke right over writing looks the same as a
//! scribble, and small ink beside the target goes too if the scribble covers it. So undo must
//! bring everything back. The limits come from made-up strokes and must be tried with a real pen.
//!
//! Every device must decide the same. So, as in `smooth.rs`, this uses only `+ - * /`, `sqrt`
//! and rounding.

use crate::erase::{Eraser, Kind};
use crate::{Channel, Entry, Stroke, Uuid};

/// The longest that a scribble takes, in milliseconds.
const LONGEST: f64 = 5000.0;

/// The longest that a pass takes on average, and how much more for each hundredth of a point of
/// its length. The same hand needs longer to cross a wide word than a letter.
const LONGEST_PASS: f64 = 200.0;
const MORE_FOR_LENGTH: f64 = 0.007;

/// The slowest scribble, in hundredths of a point for each millisecond. It's 60 points a second.
const SLOWEST: f64 = 6.0;

/// The longest pass is at least this long, in hundredths of a point (3.5 mm). Filling in a dot takes less.
const SMALLEST: f64 = 1000.0;

/// How often the pen must turn back. An m turns back 4 times, whatever its size.
const TURNS: usize = 5;

/// After a turn the pen must go back by this part of the longest pass, or it isn't a turn.
const FULL_PASS: f64 = 0.4;

/// The most the pen may move sideways for each step back or forth. A circle has 1, and an m about 0.3.
/// An m with a curl at each end turns back 6 times. So with few turns the passes must be closer
/// together, and each further turn allows a little more.
const SIDEWAYS: f64 = 0.6;
const SIDEWAYS_WITH_FEW_TURNS: f64 = 0.2;
const MORE_FOR_EACH_TURN: f64 = 0.05;

/// How much of a stroke must be in the scribbled area.
const COVERED: f64 = 0.6;

/// The middle of a pass is all but this part at both ends, and at least so much of the ink that it
/// takes must be there. Hatching often runs just past the line that it ends at, and that line stays.
const EDGE: f64 = 0.2;
const IN_THE_MIDDLE: f64 = 0.25;

/// One pen stroke through another happens all the time. Through this many at once, it's on purpose.
const SEVERAL: usize = 3;

/// How much of the scribble must be on or near the ink that it takes, and what is near.
const AIMED: f64 = 0.35;
const NEAR: f64 = 600.0;

/// How much of the ink in the scribbled area must belong to the strokes that it takes.
const MOST_OF_THE_INK: f64 = 0.5;

/// The scribble's ink counts as no wider than this. Otherwise a broad pen crosses what it only passes.
const WIDEST: i64 = 200;

/// No real scribble or letter has more points. This and the next two keep the time short.
const MOST_POINTS: usize = 10_000;
const PATH_STEPS: f64 = 1000.0;
const INK_STEPS: f64 = 200.0;

/// The strokes that `stroke` scribbles out, in the order of `items`. Empty if it's ordinary ink.
///
/// `items` are the items of the page. It doesn't matter if `stroke` is already one of them.
pub fn erased_by(stroke: &Stroke, items: &[Entry]) -> Vec<Uuid> {
    // The shape is looked at first, so ordinary writing costs next to nothing.
    let Some(path) = Path::new(stroke) else {
        return vec![];
    };
    let Some(area) = scribbled(&path) else {
        return vec![];
    };

    let mut covered = vec![];
    let mut entries = vec![];
    let mut ink_in_the_way = 0.0;
    for entry in items {
        let Some(ink) = Ink::new(entry, &path, &area) else {
            continue;
        };
        if ink.id == stroke.id {
            continue;
        }
        ink_in_the_way += ink.inside;
        if ink.inside >= ink.length * COVERED {
            covered.push(ink);
            entries.push(entry.clone());
        }
    }

    // Only the ink that the pen really went over shows what the writer meant.
    let touched = touched(stroke, &path, &covered, &entries);
    let (mut ink_touched, mut ink_in_the_middle) = (0.0, 0.0);
    for ink in &touched {
        ink_touched += ink.inside;
        ink_in_the_middle += ink.in_the_middle;
    }
    if touched.is_empty()
        || ink_touched < ink_in_the_way * MOST_OF_THE_INK
        || ink_in_the_middle < ink_touched * IN_THE_MIDDLE
        || !is_aimed_at(&path, &touched)
    {
        return vec![];
    }
    // Once that is clear, a 1 or a dot that fits between two passes goes as well.
    let mut ids = vec![];
    for ink in covered {
        ids.push(ink.id);
    }
    ids
}

/// The covered strokes that the scribble's own ink touches. Empty unless it
/// crosses one of them twice, or several once.
fn touched<'a>(stroke: &Stroke, path: &Path, covered: &'a [Ink], entries: &[Entry]) -> Vec<&'a Ink> {
    // An eraser as narrow as that ink shows where it crosses each stroke.
    let mut eraser = Eraser::new(entries);
    let width = stroke.width.clamp(1, WIDEST);
    for pair in path.places.windows(2) {
        eraser.rub(Kind::Precise, width, path.on_page(pair[0]), path.on_page(pair[1]));
    }

    let mut touched = vec![];
    let mut is_crossed_twice = false;
    for ink in covered {
        let Ok(left) = eraser.left_of(ink.id) else {
            continue;
        };
        let mut left_length = 0.0;
        for piece in &left {
            left_length += length(&places_of(piece));
        }
        // Three pieces mean two crossings. A tight scribble can also leave just crumbs.
        if left.len() >= 3 || left_length <= ink.length / 2.0 {
            is_crossed_twice = true;
        }
        if left.len() != 1 || left_length < ink.length * 0.99 {
            touched.push(ink);
        }
    }
    if !is_crossed_twice && touched.len() < SEVERAL {
        return vec![];
    }
    touched
}

/// Is most of the scribble on or near these strokes?
fn is_aimed_at(path: &Path, touched: &[&Ink]) -> bool {
    let places = spread(&path.places, (path.length / PATH_STEPS).max(1.0));
    let mut near = 0;
    for place in &places {
        for ink in touched {
            if ink.bounds.is_within(NEAR, *place) {
                near += 1;
                break;
            }
        }
    }
    near as f64 >= places.len() as f64 * AIMED
}

/// A place, in hundredths of a point from the start of the scribble. Far out on a whiteboard,
/// that loses less to rounding than places on the page do.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spot {
    x: f64,
    y: f64,
}

impl Spot {
    fn distance(self, other: Spot) -> f64 {
        let (x, y) = (other.x - self.x, other.y - self.y);
        (x * x + y * y).sqrt()
    }

    /// This place on a page that is turned until `direction`, which is 1 long, points right.
    fn seen_along(self, direction: (f64, f64)) -> Spot {
        let (x, y) = direction;
        Spot { x: self.x * x + self.y * y, y: self.y * x - self.x * y }
    }
}

/// A box: left, top, right, bottom.
#[derive(Debug, Clone, Copy)]
struct Bounds([f64; 4]);

impl Bounds {
    fn around(places: &[Spot]) -> Bounds {
        let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for place in places {
            bounds[0] = bounds[0].min(place.x);
            bounds[1] = bounds[1].min(place.y);
            bounds[2] = bounds[2].max(place.x);
            bounds[3] = bounds[3].max(place.y);
        }
        Bounds(bounds)
    }

    fn is_within(&self, distance: f64, place: Spot) -> bool {
        let [left, top, right, bottom] = self.0;
        place.x >= left - distance
            && place.x <= right + distance
            && place.y >= top - distance
            && place.y <= bottom + distance
    }

    fn touches(&self, other: &Bounds) -> bool {
        self.0[0] <= other.0[2] && other.0[0] <= self.0[2] && self.0[1] <= other.0[3] && other.0[1] <= self.0[3]
    }
}

/// The path of a stroke that may be a scribble.
struct Path {
    places: Vec<Spot>,
    length: f64,
    /// How long it took, in milliseconds.
    time: f64,
    /// Where the page's own (0, 0) is.
    origin: (i64, i64),
}

impl Path {
    /// `None` if the stroke is broken, too slow, or not made with a pen.
    fn new(stroke: &Stroke) -> Option<Path> {
        // Going back and forth is how people highlight.
        if stroke.tool != "pen" {
            return None;
        }
        let x = stroke.points.get(&Channel::X)?;
        let y = stroke.points.get(&Channel::Y)?;
        let t = stroke.points.get(&Channel::T)?;
        if x.is_empty() || x.len() > MOST_POINTS || y.len() != x.len() || t.len() != x.len() || !t.is_sorted() {
            return None;
        }
        for value in x.iter().chain(y) {
            if !(-1_000_000_000..=1_000_000_000).contains(value) {
                return None;
            }
        }
        // Without times nobody can tell a scribble from careful shading.
        let time = t[t.len() - 1].checked_sub(t[0])? as f64;
        if time <= 0.0 || time > LONGEST {
            return None;
        }

        let origin = (x[0], y[0]);
        let mut all = vec![];
        for i in 0..x.len() {
            all.push(Spot { x: (x[i] - origin.0) as f64, y: (y[i] - origin.1) as f64 });
        }
        // Tiny steps are the pen trembling. They add length and sideways movement that isn't there.
        let step = (length(&all) / PATH_STEPS).max(50.0);
        let mut places = vec![all[0]];
        let mut last = all[0];
        for place in all {
            if place.distance(last) >= step {
                places.push(place);
                last = place;
            }
        }
        let length = length(&places);
        if length < time * SLOWEST {
            return None;
        }
        Some(Path { places, length, time, origin })
    }

    fn on_page(&self, place: Spot) -> (i64, i64) {
        (self.origin.0 + place.x as i64, self.origin.1 + place.y as i64)
    }
}

/// What a stroke has in the scribbled area.
struct Ink {
    id: Uuid,
    bounds: Bounds,
    length: f64,
    /// How much of that length is in the area.
    inside: f64,
    /// How much is there and not near the ends of the passes.
    in_the_middle: f64,
}

impl Ink {
    /// `None` if the item isn't a whole stroke, or is nowhere near.
    fn new(entry: &Entry, path: &Path, area: &Area) -> Option<Ink> {
        if entry.kind() != Some("stroke") {
            return None;
        }
        let stroke = Stroke::from_entry(entry).ok()?;
        let mut places = places_of(&stroke);
        for place in &mut places {
            place.x -= path.origin.0 as f64;
            place.y -= path.origin.1 as f64;
        }
        let bounds = Bounds::around(&places);
        let mut turned = vec![];
        for place in &places {
            turned.push(place.seen_along(area.direction));
        }
        let turned_bounds = Bounds::around(&turned);
        let mut near = vec![];
        for part in &area.parts {
            if part.touches(&turned_bounds) {
                near.push(part);
            }
        }
        if near.is_empty() {
            return None;
        }

        // A dot has hardly any length, but it's still ink.
        let length = length(&places).max(1.0);
        let samples = spread(&turned, (length / INK_STEPS).max(50.0));
        let (mut count, mut middle_count) = (0, 0);
        for place in &samples {
            let (mut is_inside, mut is_in_the_middle) = (false, false);
            for part in &near {
                if part.is_within(0.0, *place) {
                    is_inside = true;
                    let [left, _, right, _] = part.0;
                    let edge = (right - left) * EDGE;
                    if place.x >= left + edge && place.x <= right - edge {
                        is_in_the_middle = true;
                        break;
                    }
                }
            }
            if is_inside {
                count += 1;
            }
            if is_in_the_middle {
                middle_count += 1;
            }
        }
        let mut inside = length * count as f64 / samples.len() as f64;
        if places.len() > MOST_POINTS {
            // Cutting this would take too long. It stays, and still counts as ink in the way.
            inside = inside.min(length * COVERED * 0.99);
        }
        let in_the_middle = length * middle_count as f64 / samples.len() as f64;
        Some(Ink { id: stroke.id, bounds, length, inside, in_the_middle })
    }
}

fn places_of(stroke: &Stroke) -> Vec<Spot> {
    let (x, y) = (&stroke.points[&Channel::X], &stroke.points[&Channel::Y]);
    let mut places = Vec::with_capacity(x.len());
    for i in 0..x.len() {
        places.push(Spot { x: x[i] as f64, y: y[i] as f64 });
    }
    places
}

fn length(places: &[Spot]) -> f64 {
    let mut length = 0.0;
    for pair in places.windows(2) {
        length += pair[0].distance(pair[1]);
    }
    length
}

/// Places along a path that are this far apart, so that every part of it counts the same.
fn spread(places: &[Spot], step: f64) -> Vec<Spot> {
    let mut all = vec![places[0]];
    let mut until_next = step;
    for pair in places.windows(2) {
        let long = pair[0].distance(pair[1]);
        let mut at = until_next;
        while at <= long {
            let part = at / long;
            all.push(Spot {
                x: pair[0].x + (pair[1].x - pair[0].x) * part,
                y: pair[0].y + (pair[1].y - pair[0].y) * part,
            });
            at += step;
        }
        until_next = at - long;
    }
    all
}

/// Directions all around a half circle, about 15 degrees apart. Their lengths don't matter.
const DIRECTIONS: [(f64, f64); 12] = [
    (1.0, 0.0),
    (4.0, 1.0),
    (7.0, 4.0),
    (1.0, 1.0),
    (4.0, 7.0),
    (1.0, 4.0),
    (0.0, 1.0),
    (-1.0, 4.0),
    (-4.0, 7.0),
    (-1.0, 1.0),
    (-7.0, 4.0),
    (-4.0, 1.0),
];

/// What a scribble goes over, as boxes on a page that is turned until the passes lie flat.
struct Area {
    direction: (f64, f64),
    parts: Vec<Bounds>,
}

/// The area of a scribble, or `None` if the pen didn't go back and forth enough.
fn scribbled(path: &Path) -> Option<Area> {
    let mut best: Option<Passes> = None;
    for direction in DIRECTIONS {
        // The pen's own direction lies between two of these, so measure again along that.
        let Some(rough) = Passes::along(path, direction) else {
            continue;
        };
        let Some(passes) = Passes::along(path, rough.average) else {
            continue;
        };
        if passes.spare < 0.0 {
            continue;
        }
        // Looking along the passes shows every turn. Looking past them hides some.
        let (turns, spare) = (passes.ends.len(), passes.spare);
        let is_better = match &best {
            Some(best) => turns > best.ends.len() || (turns == best.ends.len() && spare > best.spare),
            None => true,
        };
        if is_better {
            best = Some(passes);
        }
    }
    let best = best?;

    // Each box reaches over two passes. Together they follow a scribble that bends, and leave
    // out what lies inside the bend.
    let mut parts = vec![];
    for i in 2..best.ends.len() {
        parts.push(Bounds::around(&best.turned[best.ends[i - 2]..=best.ends[i]]));
    }
    Some(Area { direction: best.direction, parts })
}

/// How the pen goes back and forth in one direction.
struct Passes {
    /// The direction that was looked along. It's 1 long.
    direction: (f64, f64),
    /// The path on a page that is turned until that direction points right.
    turned: Vec<Spot>,
    /// Which places are the start, each turn and the end.
    ends: Vec<usize>,
    /// The average direction of a pass, which is nearly the same one.
    average: (f64, f64),
    /// How much more it could move sideways for each step back or forth. Below 0, it's no scribble.
    spare: f64,
}

impl Passes {
    /// `None` if it doesn't turn often and quickly enough in this direction.
    fn along(path: &Path, direction: (f64, f64)) -> Option<Passes> {
        let size = (direction.0 * direction.0 + direction.1 * direction.1).sqrt();
        let direction = (direction.0 / size, direction.1 / size);
        let mut turned = vec![];
        for place in &path.places {
            turned.push(place.seen_along(direction));
        }
        // First every clear turn, to find out how long the passes are. Then only the full passes.
        let rough = turns(&turned, SMALLEST * FULL_PASS);
        let mut longest: f64 = 0.0;
        for pass in rough.windows(2) {
            longest = longest.max((turned[pass[1]].x - turned[pass[0]].x).abs());
        }
        if longest < SMALLEST {
            return None;
        }
        let ends = turns(&turned, longest * FULL_PASS);
        let count = ends.len() - 1;
        if count <= TURNS || path.time > LONGEST_PASS * count as f64 + MORE_FOR_LENGTH * path.length {
            return None;
        }

        let (mut total_x, mut total_y) = (0.0, 0.0);
        for pass in ends.windows(2) {
            let (from, to) = (pass[0], pass[1]);
            let sign = (turned[to].x - turned[from].x).signum();
            total_x += (path.places[to].x - path.places[from].x) * sign;
            total_y += (path.places[to].y - path.places[from].y) * sign;
        }

        let (mut forth, mut aside) = (0.0, 0.0);
        for pair in turned.windows(2) {
            forth += (pair[1].x - pair[0].x).abs();
            aside += (pair[1].y - pair[0].y).abs();
        }
        let more_turns = (count - 1 - TURNS) as f64;
        let most = (SIDEWAYS_WITH_FEW_TURNS + MORE_FOR_EACH_TURN * more_turns).min(SIDEWAYS);
        let spare = most - aside / forth;
        Some(Passes { direction, turned, ends, average: (total_x, total_y), spare })
    }
}

/// Which places are the start, each turn from left to right or back, and the end. After a turn
/// the pen goes back by more than `least`.
fn turns(places: &[Spot], least: f64) -> Vec<usize> {
    let mut ends = vec![0];
    let mut heading = 0.0;
    let mut furthest = 0;
    for i in 1..places.len() {
        let moved = places[i].x - places[furthest].x;
        if moved * heading > 0.0 {
            furthest = i;
        } else if moved.abs() > least {
            if heading != 0.0 {
                ends.push(furthest);
            }
            heading = moved.signum();
            furthest = i;
        }
    }
    ends.push(places.len() - 1);
    ends
}
