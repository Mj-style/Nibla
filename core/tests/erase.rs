//! Erasing through the public interface.

use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use nibla_core::erase::{Erased, Eraser, Kind};
use nibla_core::{Change, Channel, Entry, Error, Library, List, Page, Place, Stroke, Uuid};
use serde_json::{Value, json};

const START: u64 = 1_798_390_832_800;

fn stroke(width: i64, channels: &[(Channel, &[i64])]) -> Stroke {
    let mut points = BTreeMap::new();
    for (channel, values) in channels {
        points.insert(*channel, values.to_vec());
    }
    let (tool, color, dash) = ("pen".into(), "#1a1a1aff".into(), "solid".into());
    Stroke { id: Uuid::new_v4(), tool, color, width, dash, start: START, points }
}

/// A stroke through these places, with 10 ms from each to the next.
fn through(width: i64, places: &[(i64, i64)]) -> Stroke {
    let (mut x, mut y, mut t) = (vec![], vec![], vec![]);
    for (i, place) in places.iter().enumerate() {
        x.push(place.0);
        y.push(place.1);
        t.push(i as i64 * 10);
    }
    stroke(width, &[(Channel::X, &x), (Channel::Y, &y), (Channel::T, &t)])
}

/// Presses the eraser on one spot and lifts it. Gives the pieces left of each stroke it changed.
fn tap(strokes: &[&Stroke], kind: Kind, width: i64, spot: (i64, i64)) -> Vec<(Uuid, Vec<Stroke>)> {
    let mut items = vec![];
    for stroke in strokes {
        items.push(stroke.to_entry().unwrap());
    }
    let mut eraser = Eraser::new(&items);
    eraser.rub(kind, width, spot, spot);
    let mut found = vec![];
    for erased in eraser.lift().unwrap() {
        found.push((erased.was, pieces(&erased)));
    }
    found
}

fn pieces(erased: &Erased) -> Vec<Stroke> {
    let mut pieces = vec![];
    for entry in &erased.left {
        pieces.push(Stroke::from_entry(entry).unwrap());
    }
    pieces
}

fn places(stroke: &Stroke) -> Vec<(i64, i64)> {
    let mut places = vec![];
    for i in 0..stroke.points[&Channel::X].len() {
        places.push((stroke.points[&Channel::X][i], stroke.points[&Channel::Y][i]));
    }
    places
}

#[test]
fn erasing_the_middle_leaves_two_pieces_with_pressure_time_and_tilt() {
    let whole = stroke(
        140,
        &[
            (Channel::X, &[0, 1000, 2000, 3000]),
            (Channel::Y, &[500, 500, 500, 500]),
            (Channel::T, &[0, 100, 200, 300]),
            (Channel::Force, &[100, 200, 300, 400]),
            (Channel::Altitude, &[50, 60, 70, 80]),
            (Channel::Azimuth, &[10, 20, 30, 40]),
            (Channel::Roll, &[-5, 5, 15, 25]),
        ],
    );
    // The eraser reaches 430, and the ink 70 more, so 1000 to 2000 goes.
    let found = tap(&[&whole], Kind::Precise, 860, (1500, 500));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, whole.id);
    let [left, right] = &found[0].1[..] else { panic!("two pieces") };
    assert_eq!(places(left), [(0, 500), (1000, 500)]);
    assert_eq!(places(right), [(2000, 500), (3000, 500)]);
    assert_eq!((left.start, right.start), (START, START + 200));
    assert_eq!(left.points[&Channel::T], [0, 100]);
    assert_eq!(right.points[&Channel::T], [0, 100]);
    assert_eq!(left.points[&Channel::Force], [100, 200]);
    assert_eq!(right.points[&Channel::Force], [300, 400]);
    assert_eq!(right.points[&Channel::Altitude], [70, 80]);
    assert_eq!(right.points[&Channel::Azimuth], [30, 40]);
    assert_eq!(right.points[&Channel::Roll], [15, 25]);
    let ids = HashSet::from([whole.id, left.id, right.id]);
    assert_eq!(ids.len(), 3, "each piece needs a new id");
    for piece in [left, right] {
        assert_eq!((&piece.tool, &piece.color, &piece.dash), (&whole.tool, &whole.color, &whole.dash));
        assert_eq!(piece.width, whole.width);
    }
}

#[test]
fn a_long_line_with_two_points_is_cut_between_them() {
    let bar = stroke(
        140,
        &[
            (Channel::X, &[0, 10_000]),
            (Channel::Y, &[0, 0]),
            (Channel::T, &[0, 1000]),
            (Channel::Force, &[0, 1000]),
            // The short way from 350 to 10 degrees goes through 0.
            (Channel::Azimuth, &[350, 10]),
            (Channel::Roll, &[170, -170]),
        ],
    );
    let found = tap(&[&bar], Kind::Precise, 1860, (5000, 0));
    let [left, right] = &found[0].1[..] else { panic!("two pieces") };
    assert_eq!(places(left), [(0, 0), (4000, 0)]);
    assert_eq!(places(right), [(6000, 0), (10_000, 0)]);
    assert_eq!(left.points[&Channel::T], [0, 400]);
    assert_eq!((right.start, &right.points[&Channel::T][..]), (START + 600, &[0, 400][..]));
    assert_eq!(left.points[&Channel::Force], [0, 400]);
    assert_eq!(right.points[&Channel::Force], [600, 1000]);
    assert_eq!(left.points[&Channel::Azimuth], [350, 358]);
    assert_eq!(right.points[&Channel::Azimuth], [2, 10]);
    assert_eq!(left.points[&Channel::Roll], [170, 178]);
    assert_eq!(right.points[&Channel::Roll], [-178, -170]);
}

#[test]
fn erasing_an_end_leaves_one_piece() {
    let line = through(140, &[(0, 0), (1000, 0), (2000, 0)]);
    let start = tap(&[&line], Kind::Precise, 860, (0, 0));
    assert_eq!(places(&start[0].1[0]), [(500, 0), (1000, 0), (2000, 0)]);
    assert_eq!(start[0].1[0].start, START + 5);
    let end = tap(&[&line], Kind::Precise, 860, (2000, 0));
    assert_eq!(places(&end[0].1[0]), [(0, 0), (1000, 0), (1500, 0)]);
    assert_eq!((start[0].1.len(), end[0].1.len()), (1, 1));
}

#[test]
fn erasing_all_leaves_nothing() {
    let line = through(140, &[(0, 0), (1000, 0), (2000, 0)]);
    let dot = through(140, &[(1000, 100)]);
    let found = tap(&[&line, &dot], Kind::Precise, 5000, (1000, 0));
    assert_eq!(found, [(line.id, vec![]), (dot.id, vec![])]);
}

#[test]
fn the_stroke_eraser_takes_whole_strokes_and_only_those_it_touches() {
    let touched = through(140, &[(0, 0), (10_000, 0)]);
    let beside = through(140, &[(0, 1000), (10_000, 1000)]);
    let found = tap(&[&touched, &beside], Kind::Stroke, 200, (5000, 100));
    assert_eq!(found, [(touched.id, vec![])]);
}

#[test]
fn a_stroke_that_crosses_itself_is_cut_on_both_passes() {
    // Right along y = 0, around, then down through x = 5000.
    let line = through(140, &[(0, 0), (9000, 0), (9000, 5000), (5000, 5000), (5000, -5000)]);
    let found = tap(&[&line], Kind::Precise, 860, (5000, 0));
    let [first, loop_, last] = &found[0].1[..] else { panic!("three pieces") };
    assert_eq!(places(first), [(0, 0), (4500, 0)]);
    assert_eq!(places(loop_), [(5500, 0), (9000, 0), (9000, 5000), (5000, 5000), (5000, 500)]);
    assert_eq!(places(last), [(5000, -500), (5000, -5000)]);
}

#[test]
fn a_leftover_of_one_point_is_kept_as_a_dot() {
    // The two taps reach exactly to the middle point, and don't touch it.
    let line = through(140, &[(100, 0), (1000, 0), (1900, 0)]);
    let mut eraser = Eraser::new(&[line.to_entry().unwrap()]);
    eraser.rub(Kind::Precise, 860, (500, 0), (500, 0));
    eraser.rub(Kind::Precise, 860, (1500, 0), (1500, 0));
    let erased = eraser.lift().unwrap();
    let left = pieces(&erased[0]);
    assert_eq!(left.len(), 1);
    assert_eq!(places(&left[0]), [(1000, 0)]);
    assert_eq!((left[0].start, &left[0].points[&Channel::T][..]), (START + 10, &[0][..]));
}

#[test]
fn touching_only_the_edge_of_a_wide_marker_counts() {
    let mut marker = through(2000, &[(0, 0), (10_000, 0)]);
    marker.tool = "highlighter".into();
    assert_eq!(tap(&[&marker], Kind::Precise, 200, (5000, 1100)), []);
    let found = tap(&[&marker], Kind::Precise, 200, (5000, 1050));
    let [left, right] = &found[0].1[..] else { panic!("two pieces") };
    // The ends are round, so they must stay a full 1100 away from the eraser's center.
    for (piece, end) in [(left, places(left)[1]), (right, places(right)[0])] {
        let gap = f64::hypot((end.0 - 5000) as f64, 1050.0) - 1100.0;
        assert!(gap.abs() < 1.0, "{gap}");
        assert_eq!(piece.tool, "highlighter");
    }
}

#[test]
fn the_width_at_each_point_decides_what_is_touched() {
    let channels: [(Channel, &[i64]); 4] =
        [(Channel::X, &[0, 10_000]), (Channel::Y, &[0, 0]), (Channel::T, &[0, 10]), (Channel::Width, &[0, 2000])];
    let brush = stroke(5000, &channels);
    assert_eq!(tap(&[&brush], Kind::Stroke, 200, (1000, 300)), []);
    assert_eq!(tap(&[&brush], Kind::Stroke, 200, (9000, 300)), [(brush.id, vec![])]);
    let found = tap(&[&brush], Kind::Precise, 200, (5000, 0));
    let [left, right] = &found[0].1[..] else { panic!("two pieces") };
    // Where 5000 - x is 100 + x / 10, and where x - 5000 is.
    assert_eq!(places(left)[1], (4455, 0));
    assert_eq!(places(right)[0], (5667, 0));
    assert_eq!(left.points[&Channel::Width], [0, 891]);
    assert_eq!(right.points[&Channel::Width], [1133, 2000]);
}

#[test]
fn a_fast_eraser_misses_nothing_between_two_places() {
    let line = through(140, &[(5000, -5000), (5000, 5000)]);
    let mut eraser = Eraser::new(&[line.to_entry().unwrap()]);
    assert_eq!(eraser.rub(Kind::Precise, 860, (0, 0), (10_000, 0)), [line.id]);
    let left = pieces(&eraser.lift().unwrap()[0]);
    assert_eq!(places(&left[0]), [(5000, -5000), (5000, -500)]);
    assert_eq!(places(&left[1]), [(5000, 500), (5000, 5000)]);
}

#[test]
fn what_a_newer_app_added_is_on_every_piece() {
    let mut newer: Value =
        serde_json::from_str(through(140, &[(0, 0), (1000, 0), (2000, 0), (3000, 0)]).to_entry().unwrap().json())
            .unwrap();
    newer["sparkle"] = json!({"on": true, "parts": [1.50, "a b"]});
    newer["points"]["heartbeat"] = json!([70, 1, 2, -5]); // 70, 71, 73, 68
    newer["points"]["note"] = json!("not a list for each point");
    newer["points"]["odd"] = json!([1, 2]);
    let entry = Entry::parse(&newer.to_string()).unwrap();
    let mut eraser = Eraser::new(&[entry]);
    eraser.rub(Kind::Precise, 660, (1700, 0), (1700, 0)); // Takes 1300 to 2100.
    let erased = eraser.lift().unwrap();
    assert_eq!(erased[0].left.len(), 2);
    let expected = [("[70,1,0]", "[0,1000,300]"), ("[73,-5]", "[2100,900]")];
    for (piece, (heartbeat, x)) in erased[0].left.iter().zip(expected) {
        let piece: Value = serde_json::from_str(piece.json()).unwrap();
        assert_eq!(piece["sparkle"], newer["sparkle"]);
        assert_eq!(piece["points"]["x"].to_string(), x);
        // A cut takes the value of the nearest point. We can't know what would lie between.
        assert_eq!(piece["points"]["heartbeat"].to_string(), heartbeat);
        assert_eq!(piece["points"]["note"], newer["points"]["note"]);
        assert_eq!(piece["points"]["odd"], newer["points"]["odd"]);
    }
}

#[test]
fn the_app_can_show_what_is_left_before_the_eraser_lifts() {
    let line = through(140, &[(0, 0), (10_000, 0)]);
    let mut eraser = Eraser::new(&[line.to_entry().unwrap()]);
    let spot = (5000, 0);
    assert_eq!(eraser.rub(Kind::Precise, 860, spot, spot), [line.id]);
    assert!(eraser.rub(Kind::Precise, 860, spot, spot).is_empty(), "nothing more changed");
    let shown = eraser.left_of(line.id).unwrap();
    let saved = pieces(&eraser.lift().unwrap()[0]);
    assert_eq!(shown.len(), 2);
    for i in 0..2 {
        assert_eq!((&shown[i].points, shown[i].start), (&saved[i].points, saved[i].start));
    }
    assert_eq!(eraser.left_of(line.id), Err(Error::NoSuchEntry(line.id)));

    // The next press works on the pieces. In the same spot there is nothing left to take.
    assert!(eraser.rub(Kind::Precise, 860, spot, spot).is_empty());
    assert_eq!(eraser.lift().unwrap(), []);
    assert_eq!(eraser.rub(Kind::Stroke, 860, (0, 0), (0, 0)), [saved[0].id]);
    assert_eq!(eraser.lift().unwrap()[0].was, saved[0].id);
}

#[test]
fn things_that_are_not_ink_are_left_alone() {
    let items = [
        r#"{"kind":"line","line":"00000000-0000-4000-8000-000000000083"}"#,
        r#"{"kind":"hologram","id":"00000000-0000-4000-8000-000000000081","points":{"x":[0],"y":[0],"t":[0]}}"#,
        r#"{"kind":"stroke","id":"00000000-0000-4000-8000-000000000082","points":"broken"}"#,
    ];
    let mut entries = vec![];
    for item in items {
        entries.push(Entry::parse(item).unwrap());
    }
    let mut eraser = Eraser::new(&entries);
    assert!(eraser.rub(Kind::Stroke, 10_000, (0, 0), (0, 0)).is_empty());
    assert_eq!(eraser.lift().unwrap(), []);
}

#[test]
fn if_a_piece_cannot_be_saved_nothing_is_erased() {
    // The second piece would start later than the format allows.
    let mut late = through(140, &[(0, 0), (1000, 0)]);
    late.start = 9_007_199_254_740_991;
    let mut eraser = Eraser::new(&[late.to_entry().unwrap()]);
    assert_eq!(eraser.rub(Kind::Precise, 100, (500, 0), (500, 0)), [late.id]);
    assert!(matches!(eraser.lift(), Err(Error::Broken(_))));
    assert_eq!(eraser.lift().unwrap(), []);
    assert_eq!(eraser.rub(Kind::Stroke, 100, (500, 0), (500, 0)), [late.id]);
}

#[test]
fn pieces_are_saved_in_the_place_of_the_stroke_and_other_ink_stays_the_same() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let paper = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;
    let page = Page::blank(r#"{"width":61200,"height":79200}"#, paper).unwrap();
    library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    let back = through(140, &[(0, 3000), (9000, 3000)]).to_entry().unwrap();
    let middle = through(140, &[(0, 0), (9000, 0)]).to_entry().unwrap();
    let front = through(140, &[(0, 6000), (9000, 6000)]).to_entry().unwrap();
    for entry in [&back, &middle, &front] {
        library.change(page.id(), vec![Change::Add { list: List::Items, entry: entry.clone(), place: Place::End }]);
    }
    let mut eraser = Eraser::new(library.page(page.id()).unwrap().list(List::Items));
    eraser.rub(Kind::Precise, 400, (3000, 0), (3000, 0));
    eraser.rub(Kind::Precise, 400, (6000, 0), (6000, 0));
    let erased = eraser.lift().unwrap();
    assert_eq!(erased[0].left.len(), 3);
    library.change(page.id(), erased[0].changes());
    library.save().unwrap();
    assert!(library.take_rejected().is_empty());
    drop(library);

    let library = Library::open(folder.path()).unwrap();
    let mut expected = vec![back];
    expected.extend(erased[0].left.clone());
    expected.push(front);
    assert_eq!(library.page(page.id()).unwrap().list(List::Items), expected);
}

// ---------- random erasing ----------

/// Small, repeatable random numbers.
struct Random(u64);

impl Random {
    fn within(&mut self, low: i64, high: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (self.0 % (high - low + 1) as u64) as i64
    }
}

/// A wandering stroke, sometimes with repeated points, long gaps, or its own width at each point.
fn wander(random: &mut Random) -> Stroke {
    let count = random.within(1, 25);
    let step = [30, 200, 3000][random.within(0, 2) as usize];
    let mut values: BTreeMap<Channel, Vec<i64>> = BTreeMap::new();
    let (mut x, mut y, mut t) = (random.within(-3000, 3000), random.within(-3000, 3000), 0);
    let has_width = random.within(0, 1) == 1;
    for _ in 0..count {
        let mut point = vec![
            (Channel::X, x),
            (Channel::Y, y),
            (Channel::T, t),
            (Channel::Force, random.within(0, 1000)),
            (Channel::Altitude, random.within(0, 90)),
            (Channel::Azimuth, random.within(0, 359)),
            (Channel::Roll, random.within(-180, 180)),
        ];
        if has_width {
            point.push((Channel::Width, random.within(0, 600)));
        }
        for (channel, value) in point {
            values.entry(channel).or_default().push(value);
        }
        if random.within(0, 9) > 0 {
            x += random.within(-step, step);
            y += random.within(-step, step);
        }
        t += random.within(0, 9);
    }
    let mut stroke = through(random.within(1, 2500), &[(0, 0)]);
    stroke.points = values;
    stroke
}

struct Rub {
    width: i64,
    from: (i64, i64),
    to: (i64, i64),
}

impl Rub {
    /// How far a pen of this width at (x, y) is from the eraser. Below 0, they overlap.
    fn gap(&self, x: f64, y: f64, pen: f64) -> f64 {
        let from = (self.from.0 as f64, self.from.1 as f64);
        let along = ((self.to.0 - self.from.0) as f64, (self.to.1 - self.from.1) as f64);
        let length = along.0 * along.0 + along.1 * along.1;
        let mut part = 0.0;
        if length > 0.0 {
            part = f64::clamp(((x - from.0) * along.0 + (y - from.1) * along.1) / length, 0.0, 1.0);
        }
        let near = (from.0 + part * along.0, from.1 + part * along.1);
        f64::hypot(x - near.0, y - near.1) - (self.width as f64 + pen) / 2.0
    }
}

fn widths(stroke: &Stroke) -> Vec<i64> {
    match stroke.points.get(&Channel::Width) {
        Some(widths) => widths.clone(),
        None => vec![stroke.width; stroke.points[&Channel::X].len()],
    }
}

/// Places and widths all along a stroke, 9 for each gap between points.
fn samples(stroke: &Stroke) -> Vec<(f64, f64, f64)> {
    let (places, widths) = (places(stroke), widths(stroke));
    let mut samples = vec![(places[0].0 as f64, places[0].1 as f64, widths[0] as f64)];
    for i in 1..places.len() {
        for step in 0..=8 {
            let mix = |a: i64, b: i64| a as f64 + (b - a) as f64 * f64::from(step) / 8.0;
            let (a, b) = (places[i - 1], places[i]);
            samples.push((mix(a.0, b.0), mix(a.1, b.1), mix(widths[i - 1], widths[i])));
        }
    }
    samples
}

/// How far a place is from the middle of a stroke.
fn off_path(place: (f64, f64), path: &[(i64, i64)]) -> f64 {
    let mut nearest = f64::INFINITY;
    for i in 0..path.len() {
        let next = path[usize::min(i + 1, path.len() - 1)];
        let segment = Rub { width: 0, from: path[i], to: next };
        nearest = nearest.min(segment.gap(place.0, place.1, 0.0));
    }
    nearest
}

/// Everything measured at one point, with the real time.
fn measured(stroke: &Stroke, i: usize) -> Vec<i64> {
    let mut all = vec![stroke.start as i64 + stroke.points[&Channel::T][i]];
    for (channel, values) in &stroke.points {
        if *channel != Channel::T {
            all.push(values[i]);
        }
    }
    all
}

#[test]
fn kept_and_erased_points_are_the_original_over_5000_random_erasures() {
    let mut random = Random(13);
    let (mut tries, mut erasures, mut splits, mut kept_points, mut erased_points) = (0, 0, 0, 0, 0);
    while erasures < 5000 {
        tries += 1;
        assert!(tries < 50_000, "the eraser hardly ever touches anything");
        let whole = wander(&mut random);
        let mut eraser = Eraser::new(&[whole.to_entry().unwrap()]);
        let mut rubs = vec![];
        for _ in 0..random.within(1, 4) {
            let from = (random.within(-4000, 4000), random.within(-4000, 4000));
            let to = (from.0 + random.within(-900, 900), from.1 + random.within(-900, 900));
            let rub = Rub { width: random.within(1, 1500), from, to };
            let changed = !eraser.rub(Kind::Precise, rub.width, rub.from, rub.to).is_empty();
            if !changed {
                // Everything this rub reaches deeply must be gone already.
                for piece in eraser.left_of(whole.id).unwrap() {
                    for (x, y, pen) in samples(&piece) {
                        assert!(rub.gap(x, y, pen) > -2.0, "missed ink by {}", rub.gap(x, y, pen));
                    }
                }
                continue;
            }
            rubs.push(rub);
        }
        let erased = eraser.lift().unwrap();
        if rubs.is_empty() {
            assert_eq!(erased, []);
            continue;
        }
        erasures += 1;
        let left = pieces(&erased[0]);
        if left.len() > 1 {
            splits += 1;
        }

        // Every original point is either under the eraser or on a piece, in order and unchanged.
        let mut on_pieces = vec![];
        for piece in &left {
            for i in 0..piece.points[&Channel::X].len() {
                on_pieces.push(measured(piece, i));
            }
        }
        let mut search_from = 0;
        for (i, place) in places(&whole).into_iter().enumerate() {
            let mut under = false;
            for rub in &rubs {
                if rub.gap(place.0 as f64, place.1 as f64, widths(&whole)[i] as f64) < 0.0 {
                    under = true;
                }
            }
            if under {
                erased_points += 1;
                continue;
            }
            kept_points += 1;
            let point = measured(&whole, i);
            while search_from < on_pieces.len() && on_pieces[search_from] != point {
                search_from += 1;
            }
            assert!(search_from < on_pieces.len(), "point {i} was lost or changed");
            search_from += 1;
        }

        // Nothing moved: pieces lie on the old stroke, and outside the eraser.
        let path = places(&whole);
        for piece in &left {
            for (x, y, pen) in samples(piece) {
                assert!(off_path((x, y), &path) < 0.8, "a piece moved");
                for rub in &rubs {
                    assert!(rub.gap(x, y, pen) > -1.0, "ink was left under the eraser");
                }
            }
        }
        // Nothing outside the eraser was lost, between the points either.
        for (x, y, pen) in samples(&whole) {
            let mut under = false;
            for rub in &rubs {
                if rub.gap(x, y, pen) < 0.001 {
                    under = true;
                }
            }
            if under {
                continue;
            }
            let mut nearest = f64::INFINITY;
            for piece in &left {
                nearest = nearest.min(off_path((x, y), &places(piece)));
            }
            assert!(nearest < 1.5, "ink {nearest} away from any piece was lost");
        }
    }
    println!("{splits} splits, {kept_points} points kept, {erased_points} erased");
    assert!(splits > 500 && kept_points > 5000 && erased_points > 5000, "the test must cover all cases");
}

#[test]
fn pressing_again_in_the_same_spot_takes_nothing_more() {
    // Cuts are rounded to whole numbers, so some end up very slightly under the eraser.
    let mut random = Random(21);
    for _ in 0..500 {
        let mut line = through(140, &[(random.within(-9000, -3000), random.within(-900, 900)), (5000, 700)]);
        line.points.insert(Channel::Width, vec![random.within(1, 600), random.within(1, 600)]);
        let mut eraser = Eraser::new(&[line.to_entry().unwrap()]);
        assert_eq!(eraser.rub(Kind::Precise, 3000, (0, 0), (0, 0)), [line.id]);
        assert_eq!(eraser.lift().unwrap()[0].left.len(), 2);
        assert!(eraser.rub(Kind::Precise, 3000, (0, 0), (0, 0)).is_empty());
    }
}

#[test]
fn a_very_large_page_works() {
    let far = 1_000_000_000;
    let line = through(140, &[(-far, far), (far, far)]);
    let found = tap(&[&line], Kind::Precise, 860, (far / 2, far));
    let [left, right] = &found[0].1[..] else { panic!("two pieces") };
    assert_eq!(places(left)[1], (far / 2 - 500, far));
    assert_eq!(places(right)[0], (far / 2 + 500, far));
}

// ---------- speed ----------

/// Rubs from one place to another and lifts, on one stroke.
fn rub(stroke: &Stroke, width: i64, from: (i64, i64), to: (i64, i64)) -> Vec<Stroke> {
    let mut eraser = Eraser::new(&[stroke.to_entry().unwrap()]);
    eraser.rub(Kind::Precise, width, from, to);
    pieces(&eraser.lift().unwrap()[0])
}

#[test]
fn a_point_exactly_on_the_erasers_edge_does_not_cost_the_rest_of_the_stroke() {
    // Rounding puts one point of each stroke a hair under the eraser.
    let ink = through(200, &[(265, 2377), (-188, 2611), (-3356, 3931), (-4000, 6000), (-9000, 9000), (-12000, 9000)]);
    let left = rub(&ink, 816, (199, 2219), (329, 2531));
    assert_eq!(places(left.last().unwrap()).last(), Some(&(-12000, 9000)));

    let ink = through(140, &[(48652, -81), (48132, 309), (47908, 477), (45908, 1977), (50908, 1977)]);
    let left = rub(&ink, 260, (48154, 5), (48646, 661));
    assert_eq!(places(left.last().unwrap()).last(), Some(&(50908, 1977)));
}

#[test]
fn a_blob_where_the_pen_rested_keeps_its_width_when_it_is_only_touched() {
    let rest = stroke(
        600,
        &[
            (Channel::X, &[0, 0, 0, 3000]),
            (Channel::Y, &[0, 0, 0, 0]),
            (Channel::T, &[0, 10, 20, 30]),
            (Channel::Width, &[20, 20, 600, 600]),
        ],
    );
    let left = tap(&[&rest], Kind::Precise, 400, (0, 490));
    let mut widest = 0;
    for piece in &left[0].1 {
        if places(piece)[0] == (0, 0) {
            widest = widest.max(*widths(piece).iter().max().unwrap());
        }
    }
    // The eraser reaches up to 290 from the middle of the ink, so what stays there is 580 wide.
    assert!((578..=580).contains(&widest), "{widest}");
}

/// A page full of writing: 5,000 strokes of 80 points, in the space of a US Letter page.
fn full_page() -> Vec<Entry> {
    let mut random = Random(5);
    let mut items = vec![];
    for _ in 0..5000 {
        let (mut x, mut y) = (random.within(3000, 58_000) as f64, random.within(3000, 76_000) as f64);
        let mut angle = random.within(0, 6283) as f64 / 1000.0;
        let mut places = vec![];
        for _ in 0..80 {
            places.push((x as i64, y as i64));
            angle += random.within(-300, 300) as f64 / 1000.0;
            x += 35.0 * f64::cos(angle);
            y += 35.0 * f64::sin(angle);
        }
        items.push(through(140, &places).to_entry().unwrap());
    }
    items
}

/// The 4 ms limit is for a release build. `cargo test --release --test erase -- --nocapture speed`
/// prints the numbers. The slower build that tests normally use gets more time.
#[test]
fn speed_with_5000_strokes() {
    let items = full_page();
    let began = Instant::now();
    let mut eraser = Eraser::new(&items);
    println!("getting ready: {:.2?}", began.elapsed());
    let mut limit = Duration::from_millis(4);
    if cfg!(debug_assertions) {
        limit = Duration::from_millis(100);
    }
    // 1 pt, 10 pt and 100 pt erasers that move 5 pt at a time.
    for width in [100, 1000, 10_000] {
        for kind in [Kind::Stroke, Kind::Precise] {
            let mut random = Random(7);
            let (mut times, mut touched) = (vec![], 0);
            for _ in 0..50 {
                let from = (random.within(5000, 55_000), random.within(5000, 74_000));
                let to = (from.0 + 400, from.1 + 300);
                let mut fresh = eraser.clone();
                let began = Instant::now();
                touched += fresh.rub(kind, width, from, to).len();
                times.push(began.elapsed());
            }
            times.sort();
            let (typical, worst) = (times[25], times[49]);
            println!("{kind:?} {width}: {typical:.2?} typical, {worst:.2?} at worst, {} strokes", touched / 50);
            // The typical time, because another program can hold up any single try.
            assert!(typical < limit, "{typical:?}");
            assert!(touched > 0);
        }
    }
    // No real eraser is this big. It shows the most work a single move could ever be.
    let mut fresh = eraser.clone();
    let began = Instant::now();
    let touched = fresh.rub(Kind::Precise, 100_000, (30_000, 40_000), (30_000, 40_000)).len();
    println!("an eraser over the whole page: {:.2?}, {touched} strokes", began.elapsed());

    let began = Instant::now();
    eraser.rub(Kind::Precise, 1000, (5000, 40_000), (55_000, 40_000));
    let erased = eraser.lift().unwrap();
    println!("cutting {} strokes: {:.2?}", erased.len(), began.elapsed());
    assert!(!erased.is_empty());
}
