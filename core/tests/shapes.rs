//! Snapping: a wobbly shape becomes the right perfect one, and writing is left alone.
//!
//! The drawings in `tests/shapes/` were made by `testsets/tools/make_shapes.py`. No person drew them.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nibla_core::shapes::{Point, SMALLEST, Shape, snap};
use nibla_core::{Channel, Stroke, Uuid};
use serde::Deserialize;
use sha2::{Digest, Sha256};

type Place = (f64, f64);

/// A pen stroke through these places.
fn stroke(places: &[Place]) -> Stroke {
    let mut x = vec![];
    let mut y = vec![];
    let mut t = vec![];
    for (i, place) in places.iter().enumerate() {
        x.push(place.0.round() as i64);
        y.push(place.1.round() as i64);
        t.push(i as i64 * 4);
    }
    Stroke {
        id: Uuid::from_u128(1),
        tool: "pen".into(),
        color: "#000000ff".into(),
        width: 140,
        dash: "solid".into(),
        start: 0,
        points: BTreeMap::from([(Channel::X, x), (Channel::Y, y), (Channel::T, t)]),
    }
}

/// A stroke with straight sides through these places, and 40 points on each side.
fn straight(places: &[Place]) -> Stroke {
    let mut all = vec![places[0]];
    for pair in places.windows(2) {
        for i in 1..=40 {
            let part = i as f64 / 40.0;
            all.push((pair[0].0 + (pair[1].0 - pair[0].0) * part, pair[0].1 + (pair[1].1 - pair[0].1) * part));
        }
    }
    stroke(&all)
}

/// Part of an ellipse around (30000, 30000). Angles are in degrees.
fn arc(across: f64, down: f64, from: f64, to: f64) -> Stroke {
    let mut places = vec![];
    for i in 0..=100 {
        let angle = (from + (to - from) * i as f64 / 100.0).to_radians();
        places.push((30_000.0 + across * angle.cos(), 30_000.0 + down * angle.sin()));
    }
    stroke(&places)
}

fn name(shape: Option<Shape>) -> &'static str {
    match shape {
        None => "none",
        Some(Shape::Line { .. }) => "line",
        Some(Shape::Circle { .. }) => "circle",
        Some(Shape::Ellipse { .. }) => "ellipse",
        Some(Shape::Rectangle { .. }) => "rectangle",
        Some(Shape::Triangle { .. }) => "triangle",
        Some(Shape::Arrow { .. }) => "arrow",
    }
}

fn found(strokes: &[Stroke]) -> &'static str {
    name(snap(strokes))
}

fn apart(a: Place, b: Place) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn place(point: Point) -> Place {
    (point.x as f64, point.y as f64)
}

// ---- One shape at a time ----

#[test]
fn a_line_goes_from_where_the_pen_landed_to_where_it_stopped() {
    let Some(Shape::Line { from, to }) = snap(&[straight(&[(20_000.0, 10_000.0), (10_000.0, 10_000.0)])]) else {
        panic!("not a line");
    };
    assert_eq!(from, Point { x: 20_000, y: 10_000 });
    assert_eq!(to, Point { x: 10_000, y: 10_000 });
}

#[test]
fn a_bowed_line_is_not_a_line() {
    // A big bracket: its middle is a tenth of its height to the side.
    assert_eq!(found(&[arc(1000.0, 5000.0, 90.0, 270.0)]), "none");
    // A line drawn there and back again isn't clearly one line.
    assert_eq!(found(&[straight(&[(10_000.0, 10_000.0), (20_000.0, 10_000.0), (10_000.0, 10_000.0)])]), "none");
}

#[test]
fn a_circle_keeps_its_place_and_size() {
    for (from, to) in [(0.0, 360.0), (360.0, 0.0), (75.0, 435.0), (200.0, -160.0)] {
        let Some(Shape::Circle { center, radius }) = snap(&[arc(5000.0, 5000.0, from, to)]) else {
            panic!("no circle from {from} to {to}");
        };
        assert!(apart(place(center), (30_000.0, 30_000.0)) < 60.0, "{center:?}");
        assert!((radius - 5000).abs() < 60, "{radius}");
    }
}

#[test]
fn an_open_circle_snaps_only_when_the_opening_is_small() {
    for (opening, expected) in [(10.0, "circle"), (35.0, "circle"), (75.0, "none"), (120.0, "none"), (180.0, "none")] {
        assert_eq!(found(&[arc(5000.0, 5000.0, 40.0, 400.0 - opening)]), expected, "{opening} degrees open");
    }
}

#[test]
fn a_circle_may_overlap_itself_but_not_go_round_twice() {
    assert_eq!(found(&[arc(5000.0, 5000.0, 0.0, 400.0)]), "circle");
    assert_eq!(found(&[arc(5000.0, 5000.0, 0.0, 720.0)]), "none");
}

#[test]
fn a_circle_can_be_two_halves_from_the_same_place() {
    let halves = [arc(5000.0, 5000.0, -90.0, 90.0), arc(5000.0, 5000.0, 270.0, 90.0)];
    assert_eq!(found(&halves), "circle");
}

#[test]
fn an_ellipse_says_where_its_axes_end() {
    let Some(Shape::Ellipse { center, long, short }) = snap(&[arc(3000.0, 6000.0, 10.0, 370.0)]) else {
        panic!("not an ellipse");
    };
    assert!(apart(place(center), (30_000.0, 30_000.0)) < 80.0);
    let up_or_down = apart(place(long), (30_000.0, 36_000.0)).min(apart(place(long), (30_000.0, 24_000.0)));
    let left_or_right = apart(place(short), (33_000.0, 30_000.0)).min(apart(place(short), (27_000.0, 30_000.0)));
    assert!(up_or_down < 100.0, "{long:?}");
    assert!(left_or_right < 100.0, "{short:?}");
}

#[test]
fn a_very_flat_ellipse_snaps_until_it_could_be_a_line() {
    assert_eq!(found(&[arc(8000.0, 1500.0, 0.0, 360.0)]), "ellipse");
    assert_eq!(found(&[arc(8000.0, 400.0, 0.0, 360.0)]), "none");
}

const BOX: [Place; 4] = [(10_000.0, 10_000.0), (22_000.0, 10_000.0), (22_000.0, 17_000.0), (10_000.0, 17_000.0)];

#[test]
fn a_rectangle_has_square_corners_where_they_were_drawn() {
    // It starts in the middle of a side, and one corner is a bit off.
    let drawn = [(16_000.0, 10_000.0), (22_300.0, 10_100.0), BOX[2], BOX[3], BOX[0], (16_000.0, 10_000.0)];
    let Some(Shape::Rectangle { corners }) = snap(&[straight(&drawn)]) else {
        panic!("not a rectangle");
    };
    for corner in BOX {
        let nearest = corners.iter().map(|found| apart(place(*found), corner)).fold(f64::INFINITY, f64::min);
        assert!(nearest < 300.0, "{corners:?}");
    }
    for i in 0..4 {
        let (a, b, c) = (place(corners[i]), place(corners[(i + 1) % 4]), place(corners[(i + 2) % 4]));
        let cosine = ((a.0 - b.0) * (c.0 - b.0) + (a.1 - b.1) * (c.1 - b.1)) / apart(a, b) / apart(b, c);
        assert!(cosine.abs() < 0.001, "{corners:?}");
    }
}

#[test]
fn corners_may_be_open_or_overshot() {
    // Four sides that each stop short of the corners, then four that go past them.
    for more in [-500.0, 500.0] {
        let sides = [
            straight(&[(10_000.0 - more, 10_000.0), (22_000.0 + more, 10_000.0)]),
            straight(&[(10_000.0, 10_000.0 - more), (10_000.0, 17_000.0 + more)]),
            straight(&[(22_000.0, 17_000.0 + more), (22_000.0, 10_000.0 - more)]),
            straight(&[(22_000.0 + more, 17_000.0), (10_000.0 - more, 17_000.0)]),
        ];
        assert_eq!(found(&sides), "rectangle", "{more}");
    }
    // One stroke whose end goes past its start, either way.
    for last in [(10_000.0, 9300.0), (10_000.0, 10_700.0)] {
        assert_eq!(found(&[straight(&[BOX[0], BOX[1], BOX[2], BOX[3], last])]), "rectangle", "{last:?}");
    }
    let past = [(9500.0, 10_000.0), (20_000.0, 10_000.0), (12_000.0, 18_000.0), (9700.0, 9200.0)];
    assert_eq!(found(&[straight(&past)]), "triangle");
}

#[test]
fn sides_that_leave_a_big_opening_are_no_shape() {
    assert_eq!(found(&[straight(&[BOX[0], BOX[1], BOX[2], BOX[3]])]), "none");
    assert_eq!(found(&[straight(&[BOX[0], BOX[1], BOX[2], BOX[3], (10_000.0, 13_000.0)])]), "none");
}

#[test]
fn a_leaning_box_is_not_a_rectangle() {
    let leaning = [(13_000.0, 10_000.0), (25_000.0, 10_000.0), (22_000.0, 17_000.0), (10_000.0, 17_000.0)];
    let narrowing = [(13_000.0, 10_000.0), (19_000.0, 10_000.0), (22_000.0, 17_000.0), (10_000.0, 17_000.0)];
    for corners in [leaning, narrowing] {
        assert_eq!(found(&[straight(&[corners[0], corners[1], corners[2], corners[3], corners[0]])]), "none");
    }
}

#[test]
fn any_triangle_keeps_its_corners() {
    let triangles = [
        [(10_000.0, 10_000.0), (20_000.0, 10_000.0), (15_000.0, 18_660.0)],
        [(10_000.0, 10_000.0), (10_000.0, 18_000.0), (22_000.0, 18_000.0)],
        [(10_000.0, 10_000.0), (25_000.0, 12_000.0), (19_000.0, 15_000.0)],
    ];
    // One side is hardly bent. Four sides would fit that better, but it's still a triangle.
    let bent = [(10_000.0, 10_000.0), (16_000.0, 10_250.0), (22_000.0, 10_000.0), (15_000.0, 18_000.0)];
    assert_eq!(found(&[straight(&[bent[0], bent[1], bent[2], bent[3], bent[0]])]), "triangle");
    for [a, b, c] in triangles {
        let Some(Shape::Triangle { corners }) = snap(&[straight(&[a, b, c, a])]) else {
            panic!("not a triangle: {a:?} {b:?} {c:?}");
        };
        for corner in [a, b, c] {
            let nearest = corners.iter().map(|found| apart(place(*found), corner)).fold(f64::INFINITY, f64::min);
            assert!(nearest < 150.0, "{corners:?}");
        }
    }
}

const TAIL: Place = (10_000.0, 20_000.0);
const TIP: Place = (20_000.0, 20_000.0);
const WINGS: [Place; 2] = [(18_000.0, 18_500.0), (18_000.0, 21_500.0)];

#[test]
fn an_arrow_points_the_way_it_was_drawn() {
    let ways: [&[Stroke]; 5] = [
        &[straight(&[TAIL, TIP]), straight(&[WINGS[0], TIP, WINGS[1]])],
        &[straight(&[TAIL, TIP]), straight(&[TIP, WINGS[0]]), straight(&[WINGS[1], TIP])],
        &[straight(&[TAIL, TIP, WINGS[0], TIP, WINGS[1]])],
        &[straight(&[WINGS[1], TIP, WINGS[0]]), straight(&[TIP, TAIL])],
        &[straight(&[TAIL, TIP, WINGS[0]]), straight(&[TIP, WINGS[1]])],
    ];
    for (i, way) in ways.iter().enumerate() {
        let Some(Shape::Arrow { tail, tip, wings }) = snap(way) else {
            panic!("way {i} is not an arrow");
        };
        assert!(apart(place(tail), TAIL) < 100.0, "way {i}: {tail:?}");
        assert!(apart(place(tip), TIP) < 100.0, "way {i}: {tip:?}");
        // The two wings mirror each other.
        assert!((wings[0].x - wings[1].x).abs() <= 2, "way {i}: {wings:?}");
        assert!((wings[0].y + wings[1].y - 2 * tip.y).abs() <= 2, "way {i}: {wings:?}");
        assert!((wings[0].x - 18_000).abs() < 200, "way {i}: {wings:?}");
    }
}

#[test]
fn an_arrow_whose_line_stops_short_ends_at_its_head() {
    let ink = [straight(&[TAIL, (19_200.0, 20_000.0)]), straight(&[WINGS[0], TIP, WINGS[1]])];
    let Some(Shape::Arrow { tip, .. }) = snap(&ink) else {
        panic!("not an arrow");
    };
    assert!(apart(place(tip), TIP) < 200.0, "{tip:?}");
}

#[test]
fn a_long_arrow_may_have_a_small_head() {
    // Each wing is about 7% of the arrow.
    let wings = [(19_400.0, 19_600.0), (19_400.0, 20_400.0)];
    let ways: [&[Stroke]; 3] = [
        &[straight(&[TAIL, TIP]), straight(&[wings[0], TIP, wings[1]])],
        &[straight(&[TIP, TAIL]), straight(&[TIP, wings[0]]), straight(&[wings[1], TIP])],
        &[straight(&[TAIL, TIP, wings[0], TIP, wings[1]])],
    ];
    for (i, way) in ways.iter().enumerate() {
        assert_eq!(found(way), "arrow", "way {i}");
    }
}

#[test]
fn a_dot_after_a_line_is_not_part_of_it() {
    let dot = straight(&[(20_500.0, 20_000.0), (20_900.0, 20_050.0)]);
    assert_eq!(found(&[straight(&[TAIL, TIP]), dot]), "none");
    // But a line may be drawn in two pieces.
    let rest = straight(&[(20_500.0, 20_000.0), (26_000.0, 20_000.0)]);
    assert_eq!(found(&[straight(&[TAIL, TIP]), rest]), "line");
}

#[test]
fn things_like_an_arrow_are_left_alone() {
    let shaft = straight(&[TAIL, TIP]);
    // One wing, wings that open forward like a Y, a T, and a head with something else beside it.
    assert_eq!(found(&[straight(&[TAIL, TIP, WINGS[0]])]), "none");
    assert_eq!(found(&[shaft.clone(), straight(&[(22_000.0, 18_500.0), TIP, (22_000.0, 21_500.0)])]), "none");
    assert_eq!(found(&[shaft.clone(), straight(&[(20_000.0, 17_000.0), (20_000.0, 23_000.0)])]), "none");
    let mark = straight(&[(12_000.0, 17_000.0), (14_000.0, 17_000.0)]);
    assert_eq!(found(&[shaft, straight(&[WINGS[0], TIP, WINGS[1]]), mark]), "none");
}

/// Numbers from 0 to 1 that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }
}

/// The strokes of a sign on a bar 1 long, as a hand draws them: `long` is the bar's length, `turn`
/// its angle and `wobble` how far the ink strays, as a part of the bar. Each stroke goes either way.
fn by_hand(dice: &mut Dice, sign: &[Vec<Place>], long: f64, turn: f64, wobble: f64) -> Vec<Stroke> {
    let mut strokes = vec![];
    for path in sign {
        let mut places = vec![];
        let (up, along) = (dice.between(0.0, TAU), dice.between(0.0, TAU));
        let (off_x, off_y) = (dice.between(-wobble, wobble), dice.between(-wobble, wobble));
        for (i, pair) in path.windows(2).enumerate() {
            for k in 0..=30 {
                let part = k as f64 / 30.0;
                let wave = (i as f64 + part) * 4.0;
                let x = pair[0].0 + (pair[1].0 - pair[0].0) * part + off_x + wobble * (along + wave).sin();
                let y = pair[0].1 + (pair[1].1 - pair[0].1) * part + off_y + wobble * (up + wave * 1.3).sin();
                let (x, y) = (x * turn.cos() - y * turn.sin(), x * turn.sin() + y * turn.cos());
                places.push((30_000.0 + long * x, 30_000.0 + long * y));
            }
        }
        if dice.roll() < 0.5 {
            places.reverse();
        }
        strokes.push(stroke(&places));
    }
    if dice.roll() < 0.5 {
        strokes.reverse();
    }
    strokes
}

#[test]
fn two_dots_beside_a_line_are_not_the_head_of_an_arrow() {
    // The division sign a reviewer found, 21 mm long.
    let sign = [
        straight(&[(0.0, 0.0), (6000.0, 0.0)]),
        straight(&[(3000.0, -1500.0), (3080.0, -1420.0)]),
        straight(&[(3000.0, 1500.0), (3080.0, 1580.0)]),
    ];
    assert_eq!(found(&sign), "none");
}

#[test]
fn division_signs_and_fractions_are_never_arrows() {
    let mut dice = Dice(47);
    let mut arrows = BTreeMap::new();
    for _ in 0..250 {
        let bar = vec![(0.0, 0.0), (1.0, 0.0)];
        let (x, away) = (dice.between(0.35, 0.65), dice.between(0.1, 0.35));
        let dot = |x: f64, y: f64| vec![(x, y), (x + 0.015, y + 0.013)];
        let (tall, gap) = (dice.between(0.12, 0.45), dice.between(0.03, 0.12));
        let (top, low) = (-gap - tall, gap + tall);
        let wide = tall * 0.6;
        let one_over = vec![(x, top), (x, -gap)];
        let one_under = vec![(x, gap), (x, low)];
        let two = vec![(x - wide / 2.0, gap + tall * 0.2), (x, gap), (x + wide / 2.0, gap + tall * 0.25)];
        let two_foot = vec![(x + wide / 2.0, gap + tall * 0.25), (x - wide / 2.0, low), (x + wide / 2.0, low)];
        let (mark, end) = (dice.between(0.1, 1.0), dice.between(1.0, 1.1));
        let signs = [
            ("division sign", vec![bar.clone(), dot(x, -away), dot(x + 0.02, away)]),
            ("1 over 1", vec![bar.clone(), one_over.clone(), one_under]),
            ("1 over 2", vec![bar.clone(), one_over, [two, two_foot].concat()]),
            (
                "x over y",
                vec![
                    bar.clone(),
                    vec![(x - wide / 2.0, top), (x + wide / 2.0, -gap)],
                    vec![(x + wide / 2.0, top), (x - wide / 2.0, -gap)],
                    vec![(x - wide / 2.0, gap), (x, gap + tall / 2.0)],
                    vec![(x + wide / 2.0, gap), (x - wide / 2.0, low)],
                ],
            ),
            (
                "marks above and below",
                vec![
                    bar.clone(),
                    vec![(mark, -away), (mark + 0.05, -away - 0.05)],
                    vec![(mark, away), (mark + 0.05, away + 0.05)],
                ],
            ),
            ("plus-minus", vec![vec![(0.0, -0.5), (1.0, -0.5)], vec![(0.5, -0.9), (0.5, -0.1)], bar.clone()]),
            ("dot at the end", vec![bar.clone(), dot(end, 0.0)]),
            ("comma after it", vec![bar, vec![(end, 0.0), (end + 0.01, 0.06), (end - 0.04, 0.12)]]),
        ];
        for (what, sign) in signs {
            for long in [3700.0, 6000.0, 12_000.0, 30_000.0] {
                for wobble in [0.0, 0.004, 0.01, 0.02] {
                    let turn = dice.between(-0.2, 0.2) + PI / 2.0 * (dice.roll() * 4.0).floor();
                    let ink = by_hand(&mut dice, &sign, long, turn, wobble);
                    if found(&ink) == "arrow" {
                        *arrows.entry(what).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    assert!(arrows.is_empty(), "of 4000 drawings of each: {arrows:?}");
}

#[test]
fn two_close_lines_are_not_a_rectangle() {
    for gap in [0.08, 0.1, 0.11, 0.12, 0.13, 0.15] {
        let top = straight(&[(10_000.0, 10_000.0), (22_000.0, 10_000.0)]);
        let low = straight(&[(10_000.0, 10_000.0 + 12_000.0 * gap), (22_000.0, 10_000.0 + 12_000.0 * gap)]);
        assert_eq!(found(&[top, low]), "none", "{gap}");
    }
    // With its short sides it is one.
    let thin = [(10_000.0, 10_000.0), (22_000.0, 10_000.0), (22_000.0, 11_500.0), (10_000.0, 11_500.0)];
    assert_eq!(found(&[straight(&[thin[0], thin[1], thin[2], thin[3], thin[0]])]), "rectangle");
}

#[test]
fn a_shallow_bracket_is_not_a_line() {
    for deep in [0.05, 0.06, 0.08] {
        let mut round = vec![];
        for i in 0..=100 {
            let part = i as f64 / 100.0 - 0.5;
            round.push((10_000.0 + 10_000.0 * deep * 4.0 * part * part, 20_000.0 + 10_000.0 * part));
        }
        assert_eq!(found(&[stroke(&round)]), "none", "round, {deep}");
        let hook = 10_000.0 + 10_000.0 * deep;
        let square = [(hook, 10_000.0), (10_000.0, 10_000.0), (10_000.0, 20_000.0), (hook, 20_000.0)];
        assert_eq!(found(&[straight(&square)]), "none", "square, {deep}");
    }
}

// ---- When in doubt, no shape ----

#[test]
fn a_shape_with_a_tail_or_more_sides_is_something_else() {
    // A P: its stem is a long way outside the round part.
    let mut places = vec![(10_000.0, 21_000.0)];
    for i in 0..=100 {
        let angle = (180.0 + 340.0 * i as f64 / 100.0f64).to_radians();
        places.push((13_000.0 + 3000.0 * angle.cos(), 13_000.0 + 3000.0 * angle.sin()));
    }
    assert_eq!(found(&[straight(&places)]), "none");
    for sides in [5, 6] {
        let mut corners = vec![];
        for i in 0..=sides {
            let angle = TAU * i as f64 / sides as f64;
            corners.push((30_000.0 + 6000.0 * angle.cos(), 30_000.0 + 6000.0 * angle.sin()));
        }
        assert_eq!(found(&[straight(&corners)]), "none", "{sides} sides");
    }
}

#[test]
fn a_tiny_shape_stays_as_drawn() {
    let half = SMALLEST as f64 / 2.0;
    assert_eq!(found(&[arc(half * 1.1, half * 1.1, 0.0, 360.0)]), "circle");
    assert_eq!(found(&[arc(half * 0.9, half * 0.9, 0.0, 360.0)]), "none");
    assert_eq!(found(&[straight(&[(0.0, 0.0), (half * 2.2, 0.0)])]), "line");
    assert_eq!(found(&[straight(&[(0.0, 0.0), (half * 1.8, 0.0)])]), "none");
}

#[test]
fn nothing_and_broken_ink_are_no_shape() {
    assert_eq!(found(&[]), "none");
    assert_eq!(found(&[stroke(&[])]), "none");
    assert_eq!(found(&[stroke(&[(5.0, 5.0)])]), "none");
    assert_eq!(found(&[stroke(&[(5.0, 5.0); 500])]), "none");
    // The same shape with a stray dot beside it.
    assert_eq!(found(&[arc(5000.0, 5000.0, 0.0, 360.0), stroke(&[(30_000.0, 30_000.0)])]), "none");

    let mut no_places = stroke(&[(0.0, 0.0), (9000.0, 0.0)]);
    no_places.points.clear();
    assert_eq!(found(&[no_places]), "none");
    let mut uneven = stroke(&[(0.0, 0.0), (9000.0, 0.0)]);
    uneven.points.insert(Channel::Y, vec![0]);
    assert_eq!(found(&[uneven]), "none");
    let mut far = stroke(&[(0.0, 0.0), (9000.0, 0.0)]);
    far.points.insert(Channel::X, vec![i64::MIN, i64::MAX]);
    snap(&[far]); // It must only not crash.
}

#[test]
fn the_farthest_corners_of_a_page_work() {
    let far = 1_000_000_000.0;
    let line = snap(&[straight(&[(-far, -far), (far, far)])]);
    assert_eq!(
        line,
        Some(Shape::Line {
            from: Point { x: -1_000_000_000, y: -1_000_000_000 },
            to: Point { x: 1_000_000_000, y: 1_000_000_000 }
        })
    );
    let mut places = vec![];
    for i in 0..=100 {
        let angle = TAU * i as f64 / 100.0;
        places.push((far - 5000.0 + 4000.0 * angle.cos(), 5000.0 - far + 4000.0 * angle.sin()));
    }
    assert_eq!(found(&[stroke(&places)]), "circle");
}

#[test]
fn holding_the_pen_still_changes_nothing() {
    // The pen trembles for a second at the end.
    let mut places = vec![];
    for i in 0..=60 {
        places.push((10_000.0 + 100.0 * i as f64, 10_000.0));
    }
    for i in 0..240 {
        places.push((16_000.0 + 15.0 * (i as f64 * 1.7).sin(), 10_000.0 + 15.0 * (i as f64 * 2.9).cos()));
    }
    assert_eq!(found(&[stroke(&places)]), "line");
}

#[test]
fn random_ink_never_stops_the_app() {
    let mut seed: u64 = 14;
    let mut roll = |most: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % most
    };
    let mut snapped = 0;
    for _ in 0..3000 {
        let page = [2, 100, 20_000, 2_000_000_000][roll(4) as usize];
        let mut strokes = vec![];
        for _ in 0..=roll(7) {
            let mut places = vec![];
            for _ in 0..=roll(6) {
                places.push((roll(page) as f64, roll(page) as f64));
            }
            strokes.push(stroke(&places));
        }
        if snap(&strokes).is_some() {
            snapped += 1;
        }
    }
    // Two or three random places can be a real line or triangle.
    assert!((1..1000).contains(&snapped), "{snapped}");
}

#[test]
fn a_huge_scribble_is_answered_quickly() {
    let mut places = vec![];
    for i in 0..200_000 {
        let angle = i as f64 * PI / 50.0;
        places.push((30_000.0 + 9000.0 * (angle * 1.01).cos(), 30_000.0 + 9000.0 * angle.sin()));
    }
    let strokes = [stroke(&places)];
    let many = vec![straight(&[TAIL, TIP]); 5000];
    let start = Instant::now();
    assert_eq!(found(&strokes), "none");
    assert_eq!(found(&many), "none");
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
}

// ---- The made drawings ----

#[derive(Deserialize)]
struct Drawing {
    group: String,
    kind: String,
    what: String,
    strokes: Vec<Vec<i64>>,
    points: Vec<(f64, f64)>,
}

impl Drawing {
    fn ink(&self) -> Vec<Stroke> {
        let mut strokes = vec![];
        for numbers in &self.strokes {
            let mut places = vec![];
            let (mut x, mut y) = (0, 0);
            for step in numbers.chunks(2) {
                x += step[0];
                y += step[1];
                places.push((x as f64, y as f64));
            }
            strokes.push(stroke(&places));
        }
        strokes
    }
}

/// The saved set, or a fresh one from `make_shapes.py --out` in the folder `NIBLA_SHAPES`.
fn drawings(set: &str) -> Vec<Drawing> {
    let folder = match std::env::var("NIBLA_SHAPES") {
        Ok(folder) => PathBuf::from(folder),
        Err(_) => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/shapes"),
    };
    let text = std::fs::read_to_string(folder.join(format!("{set}.jsonl"))).unwrap();
    let mut all = vec![];
    for line in text.lines() {
        all.push(serde_json::from_str(line).unwrap());
    }
    all
}

/// True if the shape is the right kind, and lies where the perfect one was before the hand shook.
fn is_right(drawing: &Drawing, shape: Option<Shape>) -> bool {
    if name(shape) != drawing.kind {
        return false;
    }
    let truth = &drawing.points;
    let near = |a: Point, b: Place, size: f64| apart(place(a), b) < size * 0.1;
    match shape {
        None => true,
        Some(Shape::Line { from, to }) => {
            let size = apart(truth[0], truth[1]);
            let same_way = near(from, truth[0], size) && near(to, truth[1], size);
            let other_way = near(from, truth[1], size) && near(to, truth[0], size);
            same_way || other_way
        }
        Some(Shape::Arrow { tail, tip, .. }) => {
            let size = apart(truth[0], truth[1]);
            near(tail, truth[0], size) && near(tip, truth[1], size)
        }
        Some(Shape::Circle { center, radius }) => {
            let size = 2.0 * apart(truth[0], truth[1]);
            near(center, truth[0], size) && (2.0 * radius as f64 - size).abs() < size * 0.1
        }
        Some(Shape::Ellipse { center, long, short }) => {
            let size = 2.0 * apart(truth[0], truth[1]);
            let opposite = (2.0 * truth[0].0 - truth[1].0, 2.0 * truth[0].1 - truth[1].1);
            let wide = 2.0 * apart(place(center), place(short));
            near(center, truth[0], size)
                && (near(long, truth[1], size) || near(long, opposite, size))
                && (wide - 2.0 * apart(truth[0], truth[2])).abs() < size * 0.1
        }
        Some(Shape::Rectangle { corners }) => corners_match(&corners, truth),
        Some(Shape::Triangle { corners }) => corners_match(&corners, truth),
    }
}

fn corners_match(corners: &[Point], truth: &[Place]) -> bool {
    let mut size: f64 = 0.0;
    for a in truth {
        for b in truth {
            size = size.max(apart(*a, *b));
        }
    }
    for wanted in truth {
        if !corners.iter().any(|corner| apart(place(*corner), *wanted) < size * 0.1) {
            return false;
        }
    }
    true
}

/// How many drawings of a group came out right, and a list of the others.
fn score(set: &[Drawing], group: &str) -> (usize, Vec<String>) {
    let mut total = 0;
    let mut wrong = vec![];
    for (i, drawing) in set.iter().enumerate() {
        if drawing.group != group {
            continue;
        }
        total += 1;
        let shape = snap(&drawing.ink());
        if !is_right(drawing, shape) {
            wrong.push(format!("{i} {} -> {}", drawing.what, name(shape)));
        }
    }
    (total, wrong)
}

/// Letters that, drawn as big as a shape, really are one: a round O, or an l that is one line.
const REAL_SHAPES: &str = "0OoDIl1";

/// Prints the numbers for a set and checks them. For `check` it doesn't say which drawings went
/// wrong, so that nobody changes a limit to suit them.
fn check_set(file: &str) {
    let set = drawings(file);
    let mut results = BTreeMap::new();
    for group in ["shapes", "letters", "big-letters", "others", "tiny", "signs"] {
        let (total, wrong) = score(&set, group);
        println!("{file}: {group}: {} of {total} right", total - wrong.len());
        if file == "tune" {
            println!("    {}", wrong.join(", "));
        }
        results.insert(group, (total, wrong));
    }
    // How each shape did, and arrows by how many strokes they have. Only counts, so it's safe for `check`.
    let mut kinds = BTreeMap::new();
    for drawing in &set {
        if drawing.group == "shapes" {
            let mut kind = drawing.kind.clone();
            if kind == "arrow" {
                kind = format!("arrow in {}", drawing.strokes.len());
            }
            let count = kinds.entry(kind).or_insert((0, 0));
            count.1 += 1;
            if is_right(drawing, snap(&drawing.ink())) {
                count.0 += 1;
            }
        }
    }
    println!("{file}: {kinds:?}");

    let (total, wrong) = &results["shapes"];
    assert!((total - wrong.len()) * 100 >= total * 95, "too few shapes snapped to the right one");
    let (total, wrong) = &results["letters"];
    assert!(wrong.len() * 200 < total * 2, "too many letters snapped");
    let (total, wrong) = &results["others"];
    assert!(wrong.len() * 100 <= total * 2, "too many other drawings snapped");
    assert!(results["tiny"].1.is_empty(), "a tiny shape snapped");
    let (total, wrong) = &results["signs"];
    assert!(!wrong.iter().any(|one| one.ends_with("arrow")), "a math sign became an arrow");
    assert!(wrong.len() * 100 <= total * 2, "too many math signs snapped");

    let (total, wrong) = &results["big-letters"];
    let mut surprising = 0;
    for one in wrong {
        let letter = one.split(' ').nth(1).unwrap();
        if !REAL_SHAPES.contains(letter) {
            surprising += 1;
        }
    }
    println!("{file}: {surprising} big letters that aren't a shape snapped");
    assert!(surprising * 100 <= total * 2, "too many big letters snapped");
}

#[test]
fn the_set_the_limits_were_chosen_on() {
    check_set("tune");
}

#[test]
fn the_set_the_limits_were_not_chosen_on() {
    check_set("check");
}

#[test]
fn the_kind_does_not_depend_on_how_it_was_drawn() {
    // The same ink moved, turned a quarter, backwards, or with its strokes in another order.
    let mut different = vec![];
    for (i, drawing) in drawings("tune").iter().enumerate() {
        if drawing.group != "shapes" {
            continue;
        }
        let ink = drawing.ink();
        let kind = found(&ink);
        let mut moved = ink.clone();
        let mut turned = ink.clone();
        let mut backwards = ink.clone();
        for k in 0..ink.len() {
            let (x, y) = (ink[k].points[&Channel::X].clone(), ink[k].points[&Channel::Y].clone());
            moved[k].points.insert(Channel::X, x.iter().map(|x| x - 80_000).collect());
            turned[k].points.insert(Channel::X, y.iter().map(|y| -y).collect());
            turned[k].points.insert(Channel::Y, x.clone());
            backwards[k].points.insert(Channel::X, x.iter().rev().copied().collect());
            backwards[k].points.insert(Channel::Y, y.iter().rev().copied().collect());
        }
        let mut reordered = ink.clone();
        reordered.reverse();
        assert_eq!(found(&moved), kind, "drawing {i} moved");
        for (how, other) in [("turned", turned), ("backwards", backwards), ("reordered", reordered)] {
            if found(&other) != kind {
                different.push(format!("{i} {how}: {kind} -> {}", found(&other)));
            }
        }
    }
    // Ink right at a limit may tip over, so allow a few of the 300.
    assert!(different.len() <= 6, "{different:#?}");
}

#[test]
fn every_device_finds_the_same_shapes() {
    if std::env::var("NIBLA_SHAPES").is_ok() {
        return; // This is about the saved sets.
    }
    let mut hash = Sha256::new();
    for set in ["tune", "check"] {
        for drawing in drawings(set) {
            hash.update(format!("{:?}\n", snap(&drawing.ink())));
        }
    }
    let mut hex = String::new();
    for byte in hash.finalize() {
        hex.push_str(&format!("{byte:02x}"));
    }
    // It changes whenever the sets or the limits do. Then copy the new one from this failure.
    assert_eq!(hex, "d26dca5da31cc94cfa8fcbd62c020186c95a22fb3a292143c8f027aaced859a5");
}
