//! Strokes must become exactly the numbers that the Python original gives.
//! `prepare_answers.py` makes the answers and says how to compare with a bigger file.

// Remove this and use `nibla_reader::nibla::prepare` once `src/lib.rs` has `pub mod nibla;`.
#[path = "../src/nibla/prepare.rs"]
mod prepare;

use prepare::{prepare, Prepared, Refused};
use serde::Deserialize;

const CLOSE: f32 = 1e-5;

#[derive(Deserialize)]
struct Case {
    name: String,
    strokes: Vec<Vec<(f64, f64)>>,
    /// How many times to repeat the strokes, and how far to move each copy.
    copies: Option<(usize, f64, f64)>,
    error: Option<String>,
    #[serde(default)]
    points: usize,
    /// Which points have their numbers below. Long lines list only some.
    #[serde(default)]
    rows: Vec<usize>,
    #[serde(default)]
    features: Vec<[f32; 9]>,
    #[serde(default)]
    positions: Vec<[f32; 2]>,
}

impl Case {
    fn ink(&self) -> Vec<Vec<(f64, f64)>> {
        let Some((count, across, down)) = self.copies else {
            return self.strokes.clone();
        };
        let mut strokes = Vec::new();
        for copy in 0..count {
            for stroke in &self.strokes {
                let mut moved = Vec::new();
                for &(x, y) in stroke {
                    moved.push((x + copy as f64 * across, y + copy as f64 * down));
                }
                strokes.push(moved);
            }
        }
        strokes
    }
}

fn answers() -> Vec<Case> {
    let text = match std::env::var("PREPARE_ANSWERS") {
        Ok(path) => std::fs::read_to_string(path).expect("PREPARE_ANSWERS names a file"),
        Err(_) => include_str!("prepare_answers.json").to_string(),
    };
    serde_json::from_str(&text).expect("the answers are JSON")
}

/// The furthest any number is from Python's.
fn furthest(case: &Case, ours: &Prepared) -> f32 {
    let mut worst = 0.0_f32;
    for (at, &row) in case.rows.iter().enumerate() {
        let theirs = case.features[at].iter().chain(&case.positions[at]);
        let mine = ours.features[row].iter().chain(&ours.positions[row]);
        for (a, b) in theirs.zip(mine) {
            assert!(a.is_finite() && b.is_finite(), "{}: point {row}: {a} and {b}", case.name);
            worst = worst.max((a - b).abs());
        }
    }
    worst
}

#[test]
fn gives_the_same_numbers_as_python() {
    let cases = answers();
    assert!(!cases.is_empty());
    let mut wrong = Vec::new();
    let (mut worst, mut compared, mut refused) = (0.0_f32, 0, 0);
    for case in &cases {
        let ours = prepare(&case.ink());
        if let Some(error) = &case.error {
            let expected = match error.as_str() {
                "no ink" => Refused::NoInk,
                "too many strokes" => Refused::TooManyStrokes,
                other => panic!("{}: Python said {other}", case.name),
            };
            refused += 1;
            if ours != Err(expected) {
                wrong.push(format!("{}: Python refuses it: {error}", case.name));
            }
            continue;
        }
        let ours = match ours {
            Ok(ours) => ours,
            Err(why) => {
                wrong.push(format!("{}: refused: {why:?}", case.name));
                continue;
            }
        };
        if ours.points != case.points {
            wrong.push(format!("{}: {} points, Python has {}", case.name, ours.points, case.points));
            continue;
        }
        assert!(!case.rows.is_empty());
        let distance = furthest(case, &ours);
        if distance > CLOSE {
            wrong.push(format!("{}: {distance} away from Python", case.name));
        }
        worst = worst.max(distance);
        compared += case.rows.len();
    }
    println!("{} lines, {refused} refused by both, {compared} points, furthest {worst:e}", cases.len());
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

#[test]
fn pads_with_zeros_to_a_multiple_of_32() {
    // A dot is 1 point. More dots reach both sides of 32.
    for (dots, length) in [(1, 32), (31, 32), (32, 32), (33, 64), (64, 64), (2048, 2048)] {
        let mut strokes = Vec::new();
        for place in 0..dots {
            strokes.push(vec![(place as f64, 1.0)]);
        }
        let ours = prepare(&strokes).unwrap();
        assert_eq!(ours.points, dots);
        assert_eq!(ours.features.len(), length);
        assert_eq!(ours.positions.len(), length);
        assert_eq!(ours.features[dots - 1][2..4], [1.0, 1.0]);
        for row in dots..length {
            assert_eq!(ours.features[row], [0.0; 9]);
            assert_eq!(ours.positions[row], [0.0; 2]);
        }
    }
}

#[test]
fn refuses_points_that_are_not_numbers() {
    // Python lets these through, and the network would answer with nonsense.
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for point in [(bad, 1.0), (1.0, bad)] {
            for place in 0..3 {
                let mut stroke = vec![(0.0, 0.0), (5.0, 5.0)];
                stroke.insert(place, point);
                let strokes = [vec![(1.0, 2.0), (3.0, 4.0)], stroke];
                assert_eq!(prepare(&strokes), Err(Refused::BadPoint), "{point:?} at {place}");
            }
            assert_eq!(prepare(&[vec![point]]), Err(Refused::BadPoint));
            assert_eq!(prepare(&[vec![point, point]]), Err(Refused::BadPoint));
        }
    }
}

#[test]
fn refuses_ink_too_far_apart_for_the_network() {
    // Every point is a number, but a size, a place or the 32-bit answer wouldn't be.
    let across = vec![(-f64::MAX, 0.0), (f64::MAX, 0.0)];
    assert_eq!(prepare(&[across]), Err(Refused::BadPoint));
    let tiny = vec![(0.0, 0.0), (1.0, 0.0)];
    assert_eq!(prepare(&[tiny.clone(), vec![(1e39, 0.0)]]), Err(Refused::BadPoint));
    assert_eq!(prepare(&[tiny, vec![(0.0, 1e300)]]), Err(Refused::BadPoint));
    let smallest = vec![(0.0, 0.0), (f64::from_bits(1), 0.0)];
    assert_eq!(prepare(&[smallest, vec![(1.0, 0.0)]]), Err(Refused::BadPoint));
}

#[test]
fn the_unit_and_the_place_on_the_page_do_not_matter() {
    let small = [vec![(0.0, 0.0), (3.0, 4.0), (7.0, 1.0)], vec![(9.0, 2.0)]];
    let mut large = Vec::new();
    for stroke in &small {
        let mut moved = Vec::new();
        for &(x, y) in stroke {
            moved.push(((x + 1024.0) * 64.0, (y - 512.0) * 64.0));
        }
        large.push(moved);
    }
    let (a, b) = (prepare(&small).unwrap(), prepare(&large).unwrap());
    assert!(a.points > 1);
    assert_eq!(a.points, b.points);
    for row in 0..a.points {
        for number in 0..9 {
            assert!((a.features[row][number] - b.features[row][number]).abs() < CLOSE);
        }
    }
}
