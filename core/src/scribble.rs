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
//! Losing ink is far worse than having to scribble again. So this misses many real scribbles on
//! purpose, and a miss only leaves one more stroke to undo. A scribble
//!
//! 1. is quick, so slow shading stays;
//! 2. goes back and forth at least six times, with its passes packed tightly together: on average
//!    no further apart than about a ninth of their length, however many there are. Joined letters
//!    such as mm and ww, waves and coils are looser than that unless they are very narrow;
//! 3. is tighter still if one straight stroke runs through nearly all of its passes, because that is
//!    how a wave crosses its axis;
//! 4. is at least 6 points wide across its passes, so going over an underline again keeps it;
//! 5. is mostly on or near the ink it takes, and takes most of the ink between its passes.
//!
//! Only strokes that lie almost wholly between the passes go, and a good part of each must be away
//! from the edge of the scribble. So a scribble can also leave pieces of a word behind.
//!
//! Ink can still be lost by mistake:
//!
//! - Quick, close shading or hatching in one stroke right over writing looks the same as a scribble.
//! - Small ink beside the target, such as a full stop, an exponent or a 1, goes if the scribble runs
//!   over it or around it.
//! - Joined letters that are much narrower than usual, with arches less than about a third as wide as
//!   they are tall, sometimes erase older ink under them.
//! - So do waves, coils and springs whose passes are less than about a ninth of their height apart. Over
//!   a straight axis that runs through nearly all of them, it's about a sixteenth.
//! - A thick bar drawn back and forth over writing, or an underline gone over so loosely, erases
//!   what it covers once it's about 6 points wide.
//!
//! So undo must bring everything back. The limits come from made-up strokes and must be tried with a
//! real pen.
//!
//! Every device must decide the same. So, as in `smooth.rs`, this uses only `+ - * /`, `sqrt`
//! and rounding.

use crate::{Channel, Entry, Stroke, Uuid};

/// The longest that a scribble takes, in milliseconds.
const LONGEST: f64 = 5000.0;

/// The longest that a pass takes on average, in milliseconds, and how much more for each hundredth
/// of a point of its length. The same hand needs longer to cross a wide word than a letter.
const LONGEST_PASS: f64 = 160.0;
const MORE_FOR_LENGTH: f64 = 0.006;

/// The longest pass is at least this long, in hundredths of a point (3.5 mm). Filling in a dot takes less.
const SMALLEST: f64 = 1000.0;

/// The fewest and the most passes. An m has 4 or 5. Hardly anyone makes 100 in 5 seconds, and the limit
/// keeps the time short.
const FEWEST_PASSES: usize = 6;
const MOST_PASSES: usize = 100;

/// After a turn the pen must go back by this part of the longest pass, or it isn't a turn.
const FULL_PASS: f64 = 0.4;

/// How far apart neighboring passes may be on average, as a part of their length. In a joined mm with
/// arches half as wide as tall it's about a quarter.
const TIGHT: f64 = 0.11;

/// The same if a straight stroke runs through nearly every pass, as an axis runs through a wave. A stroke
/// counts as straight if it's at most this many times as long as the way from its start to its end.
const TIGHT_OVER_AN_AXIS: f64 = 0.06;
const NEARLY_EVERY_PASS: f64 = 0.8;
const STRAIGHT: f64 = 1.05;

/// However long they are, passes are never further apart than this, in hundredths of a point.
const WIDEST_GAP: f64 = 700.0;

/// The scribble is at least this wide across its passes, in hundredths of a point.
const NARROWEST: f64 = 600.0;

/// How much of a stroke must lie between the passes.
const COVERED: f64 = 0.8;

/// How much of it must also lie well inside: with this many passes on both sides, and at least this
/// far from where the longest passes end, in hundredths of a point.
const WELL_INSIDE: f64 = 0.4;
const DEEP: usize = 2;
const EDGE: f64 = 200.0;

/// How much of the scribble must be on or near the ink that it takes, and what is near.
const AIMED: f64 = 0.5;
const NEAR: f64 = 600.0;

/// How much of the ink between the passes must belong to the strokes that it takes.
const MOST_OF_THE_INK: f64 = 0.5;

/// On a page whose strokes take more bytes than this, nothing is erased, because reading them all would
/// take too long. It's about 250 strokes of 10,000 points, or 40,000 of 40 points.
const MOST_TO_READ: usize = 20_000_000;

/// How finely paths are measured: the steps along a scribble and along a stroke, and the columns in
/// which the heights of the passes are noted.
const PATH_STEPS: f64 = 1000.0;
const INK_STEPS: f64 = 1000.0;
const COLUMNS: usize = 64;

/// The strokes that `stroke` scribbles out, in the order of `items`. Empty if it's ordinary ink.
///
/// `items` are the items of the page. It doesn't matter if `stroke` is already one of them.
pub fn erased_by(stroke: &Stroke, items: &[Entry]) -> Vec<Uuid> {
    // The shape is looked at first, so ordinary writing costs next to nothing.
    let Some(path) = Path::new(stroke) else {
        return vec![];
    };
    let Some(passes) = Passes::of(&path) else {
        return vec![];
    };
    let mut to_read = 0;
    for entry in items {
        if entry.kind() == Some("stroke") {
            to_read += entry.json().len();
        }
    }
    if to_read > MOST_TO_READ {
        return vec![];
    }

    let mut taken = vec![];
    let mut ink_in_the_way = 0.0;
    let mut ink_taken = 0.0;
    for entry in items {
        let Some(ink) = Ink::new(entry, &path, &passes) else {
            continue;
        };
        if ink.id == stroke.id {
            continue;
        }
        // An axis keeps everything, even its tick marks.
        let nearly_every_pass = passes.count as f64 * NEARLY_EVERY_PASS;
        if ink.is_straight && ink.passes_crossed as f64 >= nearly_every_pass && passes.gap > TIGHT_OVER_AN_AXIS {
            return vec![];
        }
        ink_in_the_way += ink.inside;
        if ink.inside >= ink.length * COVERED && ink.well_inside >= ink.length * WELL_INSIDE {
            ink_taken += ink.inside;
            taken.push(ink);
        }
    }
    if taken.is_empty() || ink_taken < ink_in_the_way * MOST_OF_THE_INK || !is_aimed_at(&path, &taken) {
        return vec![];
    }
    let mut ids = vec![];
    for ink in taken {
        ids.push(ink.id);
    }
    ids
}

/// Is most of the scribble on or near these strokes?
fn is_aimed_at(path: &Path, taken: &[Ink]) -> bool {
    let places = spread(&path.places, (path.length / PATH_STEPS).max(1.0));
    let mut near = 0;
    for place in &places {
        for ink in taken {
            let [left, top, right, bottom] = ink.bounds;
            if place.x >= left - NEAR && place.x <= right + NEAR && place.y >= top - NEAR && place.y <= bottom + NEAR {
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
    /// `None` if the stroke is broken, takes too long, or isn't made with a pen.
    fn new(stroke: &Stroke) -> Option<Path> {
        // Going back and forth is how people highlight.
        if stroke.tool != "pen" {
            return None;
        }
        let x = stroke.points.get(&Channel::X)?;
        let y = stroke.points.get(&Channel::Y)?;
        let t = stroke.points.get(&Channel::T)?;
        if x.is_empty() || y.len() != x.len() || t.len() != x.len() || !t.is_sorted() {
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
        // Tiny steps are the pen trembling. They add length and turns that aren't there.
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
        Some(Path { places, length, time, origin })
    }
}

/// What a stroke has between the passes of a scribble.
struct Ink {
    id: Uuid,
    /// The box around it: left, top, right, bottom.
    bounds: [f64; 4],
    length: f64,
    /// How much of that length is between the passes, and how much of it is well inside.
    inside: f64,
    well_inside: f64,
    /// How many of the passes it crosses away from their ends.
    passes_crossed: usize,
    is_straight: bool,
}

impl Ink {
    /// `None` if the item isn't a stroke, or is a broken one.
    fn new(entry: &Entry, path: &Path, passes: &Passes) -> Option<Ink> {
        if entry.kind() != Some("stroke") {
            return None;
        }
        let stroke = Stroke::from_entry(entry).ok()?;
        let (x, y) = (&stroke.points[&Channel::X], &stroke.points[&Channel::Y]);
        let mut places = vec![];
        let mut turned = vec![];
        let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for i in 0..x.len() {
            let place = Spot { x: (x[i] - path.origin.0) as f64, y: (y[i] - path.origin.1) as f64 };
            bounds[0] = bounds[0].min(place.x);
            bounds[1] = bounds[1].min(place.y);
            bounds[2] = bounds[2].max(place.x);
            bounds[3] = bounds[3].max(place.y);
            places.push(place);
            turned.push(place.seen_along(passes.direction));
        }

        // A dot has hardly any length, but it's still ink.
        let length = length(&places).max(1.0);
        let samples = spread(&turned, (length / INK_STEPS).max(50.0));
        let (mut inside, mut well_inside) = (0, 0);
        let mut is_crossed = vec![false; passes.count];
        let mut before = vec![];
        for place in &samples {
            let sides = passes.sides(*place);
            let (is_inside, is_well_inside) = passes.holds(*place, &sides);
            if is_inside {
                inside += 1;
            }
            if is_well_inside {
                well_inside += 1;
            }
            // A line near the ends of the passes isn't an axis.
            if !passes.is_near_ends(*place) {
                for i in 0..before.len() {
                    if let (Some(one), Some(other)) = (before[i], sides[i])
                        && (one < 0.0) != (other < 0.0)
                    {
                        is_crossed[i] = true;
                    }
                }
            }
            before = sides;
        }
        let mut passes_crossed = 0;
        for one in is_crossed {
            if one {
                passes_crossed += 1;
            }
        }
        let share = length / samples.len() as f64;
        let straight = places[0].distance(places[places.len() - 1]) * STRAIGHT;
        Some(Ink {
            id: stroke.id,
            bounds,
            length,
            inside: inside as f64 * share,
            well_inside: well_inside as f64 * share,
            passes_crossed,
            is_straight: length <= straight,
        })
    }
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

/// The passes of a scribble, on a page that is turned until they lie flat.
struct Passes {
    /// The direction of the passes. It's 1 long.
    direction: (f64, f64),
    count: usize,
    /// How far apart neighboring passes are on average, as a part of their length.
    gap: f64,
    /// Where the first column is, and how far apart the columns are.
    left: f64,
    step: f64,
    /// How high each pass is in each column. `None` where it doesn't reach.
    heights: Vec<[Option<f64>; COLUMNS]>,
}

impl Passes {
    /// `None` if the pen didn't go back and forth often, quickly and tightly enough.
    fn of(path: &Path) -> Option<Passes> {
        // The direction that shows the longest way back and forth is the one along the passes.
        let mut best: Option<Turned> = None;
        for direction in DIRECTIONS {
            // The pen's own direction lies between two of these, so measure again along that.
            let Some(rough) = Turned::along(path, direction) else {
                continue;
            };
            let Some(turned) = Turned::along(path, rough.average) else {
                continue;
            };
            let is_better = match &best {
                Some(best) => turned.forth > best.forth,
                None => true,
            };
            if is_better {
                best = Some(turned);
            }
        }
        let turned = best?;
        let count = turned.ends.len() - 1;
        if !(FEWEST_PASSES..=MOST_PASSES).contains(&count) {
            return None;
        }
        if path.time > LONGEST_PASS * count as f64 + MORE_FOR_LENGTH * path.length {
            return None;
        }

        let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
        for place in &turned.places {
            left = left.min(place.x);
            right = right.max(place.x);
        }
        let step = (right - left) / (COLUMNS - 1) as f64;
        let mut heights = vec![];
        for pass in turned.ends.windows(2) {
            heights.push(heights_of(&turned.places[pass[0]..=pass[1]], left, step));
        }
        let mut passes = Passes { direction: turned.direction, count, gap: 0.0, left, step, heights };

        // The area between each pass and the next, and how far they run beside each other.
        let (mut area, mut beside) = (0.0, 0.0);
        for pair in passes.heights.windows(2) {
            for column in 0..COLUMNS {
                if let (Some(one), Some(other)) = (pair[0][column], pair[1][column]) {
                    area += (one - other).abs();
                    beside += 1.0;
                }
            }
        }
        if beside == 0.0 {
            return None;
        }
        let gap = area / beside;
        passes.gap = gap / (beside * step / (count - 1) as f64);
        if passes.gap > TIGHT || gap > WIDEST_GAP || passes.width() < NARROWEST {
            return None;
        }
        Some(passes)
    }

    /// How wide the scribble is across its passes: the average over the columns.
    fn width(&self) -> f64 {
        let (mut total, mut columns) = (0.0, 0.0);
        for column in 0..COLUMNS {
            let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
            for pass in &self.heights {
                if let Some(height) = pass[column] {
                    lowest = lowest.min(height);
                    highest = highest.max(height);
                }
            }
            if highest >= lowest {
                total += highest - lowest;
                columns += 1.0;
            }
        }
        total / columns
    }

    /// How far this place is above or below each pass. `None` beyond its ends.
    fn sides(&self, place: Spot) -> Vec<Option<f64>> {
        let at = (place.x - self.left) / self.step;
        let mut sides = vec![None; self.count];
        if at < 0.0 || at >= (COLUMNS - 1) as f64 {
            return sides;
        }
        let column = at as usize;
        let part = at - column as f64;
        for i in 0..self.count {
            if let (Some(one), Some(other)) = (self.heights[i][column], self.heights[i][column + 1]) {
                sides[i] = Some(place.y - one - (other - one) * part);
            }
        }
        sides
    }

    /// Is this place close to where the longest passes end?
    fn is_near_ends(&self, place: Spot) -> bool {
        let right = self.left + self.step * (COLUMNS - 1) as f64;
        place.x < self.left + EDGE || place.x > right - EDGE
    }

    /// Is this place between two neighboring passes, and is it well inside?
    fn holds(&self, place: Spot, sides: &[Option<f64>]) -> (bool, bool) {
        let mut is_inside = false;
        for pair in sides.windows(2) {
            if let (Some(one), Some(other)) = (pair[0], pair[1])
                && (one < 0.0) != (other < 0.0)
            {
                is_inside = true;
                break;
            }
        }
        let (mut above, mut below) = (0, 0);
        for side in sides.iter().flatten() {
            if *side < 0.0 {
                above += 1;
            } else {
                below += 1;
            }
        }
        (is_inside, is_inside && above.min(below) >= DEEP && !self.is_near_ends(place))
    }
}

/// How high a pass is in each column.
fn heights_of(places: &[Spot], left: f64, step: f64) -> [Option<f64>; COLUMNS] {
    let mut heights = [None; COLUMNS];
    for pair in places.windows(2) {
        let (mut from, mut to) = (pair[0], pair[1]);
        if from.x > to.x {
            (from, to) = (to, from);
        }
        let mut column = ((from.x - left) / step).ceil() as usize;
        while column < COLUMNS && left + column as f64 * step <= to.x {
            let mut part = 0.0;
            if to.x > from.x {
                part = (left + column as f64 * step - from.x) / (to.x - from.x);
            }
            heights[column] = Some(from.y + (to.y - from.y) * part);
            column += 1;
        }
    }
    heights
}

/// A path on a page that is turned, and where it turns back there.
struct Turned {
    direction: (f64, f64),
    places: Vec<Spot>,
    /// Which places are the start, each turn and the end.
    ends: Vec<usize>,
    /// How far the pen went back and forth in all.
    forth: f64,
    /// The average direction of a pass, which is nearly the one looked along.
    average: (f64, f64),
}

impl Turned {
    /// `None` if the pen never goes far enough in this direction.
    fn along(path: &Path, direction: (f64, f64)) -> Option<Turned> {
        let size = (direction.0 * direction.0 + direction.1 * direction.1).sqrt();
        let direction = (direction.0 / size, direction.1 / size);
        let mut places = vec![];
        for place in &path.places {
            places.push(place.seen_along(direction));
        }
        // First every clear turn, to find out how long the passes are. Then only the full passes.
        let rough = turns(&places, SMALLEST * FULL_PASS);
        let mut longest: f64 = 0.0;
        for pass in rough.windows(2) {
            longest = longest.max((places[pass[1]].x - places[pass[0]].x).abs());
        }
        if longest < SMALLEST {
            return None;
        }
        let ends = turns(&places, longest * FULL_PASS);

        let (mut total_x, mut total_y, mut forth) = (0.0, 0.0, 0.0);
        for pass in ends.windows(2) {
            let (from, to) = (pass[0], pass[1]);
            let far = places[to].x - places[from].x;
            total_x += (path.places[to].x - path.places[from].x) * far.signum();
            total_y += (path.places[to].y - path.places[from].y) * far.signum();
            forth += far.abs();
        }
        Some(Turned { direction, places, ends, forth, average: (total_x, total_y) })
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
