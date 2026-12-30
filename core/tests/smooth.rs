//! Smoothing: what is drawn stays close to the real ink, and is the same on every device.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use nibla_core::smooth::{CurvePoint, DEFAULT_AMOUNT, MAX_STRAY, curve};
use nibla_core::{Channel, Stroke, Uuid};
use sha2::{Digest, Sha256};

const AMOUNTS: [f64; 5] = [0.001, 0.1, DEFAULT_AMOUNT, 0.6, 1.0];

/// A pen stroke through these points, 4 milliseconds apart.
fn stroke(places: &[(i64, i64)]) -> Stroke {
    let mut x = vec![];
    let mut y = vec![];
    let mut t = vec![];
    for (i, place) in places.iter().enumerate() {
        x.push(place.0);
        y.push(place.1);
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

fn with_widths(places: &[(i64, i64)], widths: &[i64]) -> Stroke {
    let mut stroke = stroke(places);
    stroke.points.insert(Channel::Width, widths.to_vec());
    stroke
}

fn point(x: i64, y: i64, width: i64) -> CurvePoint {
    CurvePoint { x, y, width }
}

/// Whole-number "random" values, so the test ink is the same on every device.
struct Dice(u64);

impl Dice {
    /// A number from `-most` to `most`.
    fn roll(&mut self, most: i64) -> i64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as i64 % (2 * most + 1) - most
    }
}

/// Wandering ink with curves, jitter, jumps, rests and a changing width.
fn scribble(count: usize) -> Stroke {
    let mut dice = Dice(7);
    let mut places = vec![];
    let mut widths = vec![];
    let (mut x, mut y, mut dx, mut dy) = (30_000, 40_000, 0, 0);
    for i in 0..count {
        dx = (dx + dice.roll(25)).clamp(-150, 150);
        dy = (dy + dice.roll(25)).clamp(-150, 150);
        if i % 50 < 45 {
            x += dx;
            y += dy;
        }
        if i % 400 == 399 {
            x += 3000;
        }
        places.push((x, y));
        widths.push(140 + dice.roll(60));
    }
    with_widths(&places, &widths)
}

/// How far a point is from the nearest part of the raw ink.
fn distance_to_ink(point: CurvePoint, stroke: &Stroke) -> f64 {
    let xs = &stroke.points[&Channel::X];
    let ys = &stroke.points[&Channel::Y];
    let mut nearest = f64::INFINITY;
    for i in 0..xs.len() {
        let next = (i + 1).min(xs.len() - 1);
        let (ax, ay) = (xs[i] as f64, ys[i] as f64);
        let (bx, by) = (xs[next] as f64 - ax, ys[next] as f64 - ay);
        let (px, py) = (point.x as f64 - ax, point.y as f64 - ay);
        let length = bx * bx + by * by;
        let mut along = 0.0;
        if length > 0.0 {
            along = ((px * bx + py * by) / length).clamp(0.0, 1.0);
        }
        let (ex, ey) = (px - along * bx, py - along * by);
        nearest = nearest.min((ex * ex + ey * ey).sqrt());
    }
    nearest
}

/// The curve as bytes: x, y and width of each point.
fn bytes(points: &[CurvePoint]) -> Vec<u8> {
    let mut bytes = vec![];
    for point in points {
        bytes.extend(point.x.to_le_bytes());
        bytes.extend(point.y.to_le_bytes());
        bytes.extend(point.width.to_le_bytes());
    }
    bytes
}

#[test]
fn amount_0_is_the_exact_ink() {
    let ink = scribble(2000);
    let mut expected = vec![];
    for i in 0..2000 {
        expected.push(point(ink.points[&Channel::X][i], ink.points[&Channel::Y][i], ink.points[&Channel::Width][i]));
    }
    assert_eq!(curve(&ink, 0.0), expected);
    // Repeated points are kept too.
    let still = stroke(&[(5, 5), (5, 5), (5, 5)]);
    assert_eq!(curve(&still, 0.0), [point(5, 5, 140); 3]);
}

#[test]
fn an_amount_out_of_range_uses_the_nearest_end() {
    let ink = scribble(300);
    assert_eq!(curve(&ink, -3.0), curve(&ink, 0.0));
    assert_eq!(curve(&ink, f64::NAN), curve(&ink, 0.0));
    assert_eq!(curve(&ink, 7.0), curve(&ink, 1.0));
    assert_eq!(curve(&ink, f64::INFINITY), curve(&ink, 1.0));
    // Too little to move anything, but it must not break the arithmetic either.
    let line = stroke(&[(0, 0), (900, 300), (1800, 700)]);
    assert_eq!(curve(&line, f64::MIN_POSITIVE), curve(&line, 0.0));
}

#[test]
fn the_curve_never_strays_from_the_ink() {
    let ink = scribble(2000);
    for amount in AMOUNTS {
        // Rounding to whole numbers can add up to 1.
        let limit = amount * (MAX_STRAY - 1) as f64 + 1.0;
        let mut furthest: f64 = 0.0;
        let drawn = curve(&ink, amount);
        for i in 0..drawn.len() {
            furthest = furthest.max(distance_to_ink(drawn[i], &ink));
            // The lines between points must not cut a bend short either.
            if i > 0 {
                let (a, b) = (drawn[i - 1], drawn[i]);
                furthest = furthest.max(distance_to_ink(point((a.x + b.x) / 2, (a.y + b.y) / 2, 0), &ink));
            }
        }
        assert!(furthest <= limit, "amount {amount} strayed {furthest}, more than {limit}");
    }
}

#[test]
fn the_curve_starts_and_ends_where_the_pen_did() {
    let ink = scribble(777);
    let raw = curve(&ink, 0.0);
    for amount in AMOUNTS {
        let drawn = curve(&ink, amount);
        assert_eq!(drawn.first(), raw.first());
        assert_eq!(drawn.last(), raw.last());
    }
}

#[test]
fn shaky_ink_gets_steadier() {
    // A flat line whose height jumps by 0.1 pt from one point to the next.
    let mut places = vec![];
    for i in 0..200 {
        places.push((i * 30, i % 2 * 10));
    }
    let drawn = curve(&stroke(&places), DEFAULT_AMOUNT);
    for point in &drawn[10..drawn.len() - 10] {
        assert!((3..=7).contains(&point.y), "still shaky at {point:?}");
    }
}

/// How much the distance from the middle of a round loop jumps from one point to the next.
fn wobble(drawn: &[CurvePoint]) -> f64 {
    let mut most: f64 = 0.0;
    for i in 11..drawn.len() - 10 {
        let (a, b) = (drawn[i - 1], drawn[i]);
        let a = ((a.x * a.x + a.y * a.y) as f64).sqrt();
        let b = ((b.x * b.x + b.y * b.y) as f64).sqrt();
        most = most.max((a - b).abs());
    }
    most
}

#[test]
fn more_smoothing_makes_a_shaky_loop_rounder() {
    // From a small letter's loop to a big one, all shaking by 0.09 pt.
    for radius in [250.0, 500.0, 1000.0] {
        let mut dice = Dice(5);
        let mut places = vec![];
        for i in 0..90 {
            let turn = f64::from(i) * 0.09;
            let x = (turn.cos() * radius) as i64 + dice.roll(9);
            let y = (turn.sin() * radius) as i64 + dice.roll(9);
            places.push((x, y));
        }
        let ink = stroke(&places);
        let raw = wobble(&curve(&ink, 0.0));
        let light = wobble(&curve(&ink, DEFAULT_AMOUNT));
        let strong = wobble(&curve(&ink, 1.0));
        assert!(light < raw * 0.6, "radius {radius}: {light} after light smoothing, {raw} before");
        assert!(strong < raw * 0.4, "radius {radius}: {strong} after strong smoothing, {raw} before");
    }
}

/// The sharpest turn in the ink, in degrees, away from its ends.
fn sharpest_turn(drawn: &[CurvePoint]) -> f64 {
    let mut most: f64 = 0.0;
    for i in 11..drawn.len() - 10 {
        let (a, b, c) = (drawn[i - 1], drawn[i], drawn[i + 1]);
        let (ux, uy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let (vx, vy) = ((c.x - b.x) as f64, (c.y - b.y) as f64);
        most = most.max((ux * vy - uy * vx).atan2(ux * vx + uy * vy).abs().to_degrees());
    }
    most
}

#[test]
fn a_fast_loop_has_no_flat_sides() {
    // The pen moves so fast that the raw ink turns 20 degrees at each point.
    let mut places = vec![];
    for i in 0..60 {
        let turn = f64::from(i) * 20.0_f64.to_radians();
        places.push(((turn.cos() * 500.0) as i64, (turn.sin() * 500.0) as i64));
    }
    let ink = stroke(&places);
    assert!(sharpest_turn(&curve(&ink, 0.0)) > 19.0);
    for amount in [DEFAULT_AMOUNT, 0.6, 1.0] {
        let turn = sharpest_turn(&curve(&ink, amount));
        assert!(turn < 11.0, "still turns {turn} degrees at once, at amount {amount}");
    }
}

#[test]
fn a_bend_gets_rounder() {
    // A gentle bend between two long moves of a fast pen.
    let drawn = curve(&stroke(&[(0, 0), (1000, 0), (1900, 400)]), 1.0);
    assert!(drawn.len() > 3);
    assert!(!drawn.contains(&point(1000, 0, 140)));
}

#[test]
fn one_point() {
    for amount in AMOUNTS {
        assert_eq!(curve(&stroke(&[(9000, 72_000)]), amount), [point(9000, 72_000, 140)]);
    }
}

#[test]
fn two_points() {
    let ink = with_widths(&[(0, 0), (301, 77)], &[100, 200]);
    for amount in AMOUNTS {
        assert_eq!(curve(&ink, amount), [point(0, 0, 100), point(301, 77, 200)]);
    }
}

#[test]
fn repeated_points() {
    for amount in AMOUNTS {
        // A pen that presses harder without moving is drawn as its widest dot.
        let still = with_widths(&[(5, 5); 4], &[80, 200, 150, 90]);
        assert_eq!(curve(&still, amount), [point(5, 5, 200)]);

        // Resting on the way doesn't change the shape.
        let moving = [(0, 0), (90, 10), (180, 40), (270, 90)];
        let resting = [(0, 0), (0, 0), (90, 10), (180, 40), (180, 40), (180, 40), (270, 90), (270, 90)];
        assert_eq!(curve(&stroke(&resting), amount), curve(&stroke(&moving), amount));
    }
}

#[test]
fn the_corner_of_a_7_stays_sharp() {
    let mut dice = Dice(3);
    let mut places = vec![];
    for i in 0..30 {
        places.push((i * 25, dice.roll(3)));
    }
    let corner = (750, 0);
    places.push(corner);
    for i in 1..50 {
        places.push((750 - i * 10 + dice.roll(3), i * 25));
    }
    for amount in AMOUNTS {
        let drawn = curve(&stroke(&places), amount);
        assert!(drawn.contains(&point(corner.0, corner.1, 140)), "amount {amount} rounded the corner");
    }
}

#[test]
fn the_dot_of_an_i_stays() {
    let places = [(500, 500), (503, 501), (505, 505), (502, 508), (498, 506), (499, 502)];
    let ink = with_widths(&places, &[90, 130, 150, 150, 120, 80]);
    for amount in AMOUNTS {
        let drawn = curve(&ink, amount);
        assert_eq!(drawn.len(), places.len());
        for dot in drawn {
            assert!((498..=505).contains(&dot.x) && (500..=508).contains(&dot.y), "{dot:?} left the dot");
            assert!((80..=150).contains(&dot.width), "{dot:?} has a width the pen never had");
        }
    }
}

#[test]
fn five_minutes_of_ink() {
    // An Apple Pencil gives 240 points a second. Tiny steps put the most points near each other.
    let count = 5 * 60 * 240;
    let mut tiny_steps = vec![];
    for i in 0..count {
        tiny_steps.push((i, i % 2));
    }
    for ink in [scribble(count as usize), stroke(&tiny_steps), stroke(&vec![(5, 5); count as usize])] {
        let clock = Instant::now();
        let drawn = curve(&ink, 1.0);
        // About ten times what it needs without optimizing, but too little if the work grew with the square of the length.
        assert!(clock.elapsed() < Duration::from_secs(60), "took {:?}", clock.elapsed());
        assert!(!drawn.is_empty());
        assert!(drawn.len() <= 4 * count as usize + 1);
    }
}

#[test]
fn writing_on_only_changes_the_end_of_the_curve() {
    // The iPad smooths a stroke while it's being written. Ink further back must not wobble.
    let whole = scribble(600);
    for count in 300..400 {
        let mut part = whole.clone();
        for values in part.points.values_mut() {
            values.truncate(count);
        }
        let before = curve(&part, 1.0);
        let after = curve(&whole, 1.0);
        let last = *before.last().unwrap();
        let mut settled = 0;
        while before[settled] == after[settled] {
            settled += 1;
            if settled == before.len() {
                break;
            }
        }
        // 9 pt: twice the corner distance, and the reach at amount 1.
        for point in &before[settled..] {
            let (dx, dy) = ((point.x - last.x) as f64, (point.y - last.y) as f64);
            assert!((dx * dx + dy * dy).sqrt() <= 900.0, "{point:?} changed, far from the end {last:?}");
        }
    }
}

#[test]
fn far_corners_of_a_whiteboard() {
    let far = 1_000_000_000;
    let ink = stroke(&[(-far, -far), (far, far), (far, -far), (far - 40, -far), (far - 80, -far + 9)]);
    for amount in AMOUNTS {
        let drawn = curve(&ink, amount);
        assert!(drawn.len() < 30);
        for point in drawn {
            assert!(distance_to_ink(point, &ink) <= MAX_STRAY as f64);
        }
    }
}

#[test]
fn smoothing_leaves_the_stroke_alone() {
    let ink = scribble(100);
    let copy = ink.clone();
    curve(&ink, 1.0);
    assert_eq!(ink, copy);
}

#[test]
fn an_incomplete_stroke_does_not_crash() {
    let mut ink = stroke(&[(0, 0), (100, 0), (200, 50)]);
    ink.points.insert(Channel::Width, vec![90]);
    assert_eq!(curve(&ink, 0.0)[2], point(200, 50, 140));
    ink.points.remove(&Channel::Y);
    assert_eq!(curve(&ink, 1.0), []);
}

/// The automatic checks run this on Linux, Mac and Windows, so they must all draw the same bytes.
/// If you change the smoothing on purpose, copy the new fingerprints from the failed test.
#[test]
fn every_device_draws_the_same_bytes() {
    let ink = scribble(5000);
    let mut fingerprints = vec![];
    for amount in [DEFAULT_AMOUNT, 1.0] {
        let mut fingerprint = String::new();
        for byte in Sha256::digest(bytes(&curve(&ink, amount))) {
            fingerprint.push_str(&format!("{byte:02x}"));
        }
        fingerprints.push(fingerprint);
    }
    assert_eq!(
        fingerprints,
        [
            "1582d106979d1fab40ef991132f2ce8fd618f25cf1b80caa79a25e53b647ceb0",
            "1237a9901b31bc3975aa8b2f6a717505ef05f6da4b043e790ec6637f61315a60",
        ]
    );
}
