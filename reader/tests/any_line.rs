//! The reader must cope with whatever a pen can do, not only with neat lines.

use std::time::{Duration, Instant};

use nibla_reader::mathnote::MathNote;
use nibla_reader::{Reader, Reading, Stroke};

fn reader() -> MathNote {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/mathnote.safetensors");
    let weights = std::fs::read(path).expect("run `python3 tools/get_mathnote.py` first");
    MathNote::load(&weights).expect("the weights load")
}

fn stroke(id: usize, points: Vec<(f64, f64)>) -> Stroke {
    Stroke { id: format!("s{id}"), points }
}

/// Made-up strokes, not anyone's handwriting: x = 1.
fn x_is_1() -> Vec<Stroke> {
    let lines: [&[(f64, f64)]; 5] = [
        &[(0.0, 800.0), (500.0, 1400.0), (1000.0, 2000.0)],
        &[(1000.0, 800.0), (500.0, 1400.0), (0.0, 2000.0)],
        &[(1500.0, 1000.0), (2000.0, 1000.0), (2500.0, 1000.0)],
        &[(1500.0, 1500.0), (2000.0, 1500.0), (2500.0, 1500.0)],
        &[(3000.0, 400.0), (3400.0, 0.0), (3400.0, 1000.0), (3400.0, 2000.0)],
    ];
    lines.iter().enumerate().map(|(i, l)| stroke(i, l.to_vec())).collect()
}

fn moved(strokes: &[Stroke], scale: f64, (dx, dy): (f64, f64)) -> Vec<Stroke> {
    let place = |s: &Stroke| s.points.iter().map(|p| (p.0 * scale + dx, p.1 * scale + dy)).collect();
    strokes.iter().map(|s| Stroke { id: s.id.clone(), points: place(s) }).collect()
}

/// Every symbol must point at real LaTeX and at strokes that were given.
fn assert_sound(reading: &Reading, strokes: &[Stroke]) {
    let mut end = 0;
    for symbol in &reading.symbols {
        let [from, to] = symbol.at;
        assert!(end <= from && from < to && to <= reading.latex.len(), "{reading:?}");
        assert!((0.0..=1.0).contains(&symbol.score), "{reading:?}");
        assert!(symbol.strokes.iter().all(|id| strokes.iter().any(|s| s.id == *id)), "{reading:?}");
        end = to;
    }
    assert!(reading.latex.is_ascii(), "{reading:?}");
}

/// A fixed list of "random" numbers from 0 to 1, so a failure can be repeated.
fn random(mut seed: u64) -> impl FnMut() -> f64 {
    move || {
        seed = seed * 16_807 % 2_147_483_647;
        seed as f64 / 2_147_483_647.0
    }
}

#[test]
fn reads_the_same_at_any_place_and_size() {
    let reader = reader();
    for scale in [0.1, 0.5, 1.0, 3.0, 20.0] {
        for place in [(0.0, 0.0), (50_000.0, 70_000.0), (-9_000.0, -4_000.0)] {
            let strokes = moved(&x_is_1(), scale, place);
            let reading = reader.read(&strokes).expect("a reading");
            assert_eq!(reading.latex, "x=1", "scale {scale}, place {place:?}");
            assert_sound(&reading, &strokes);
        }
    }
}

#[test]
fn has_nothing_to_say_about_no_ink() {
    let reader = reader();
    assert_eq!(reader.read(&[]), None);
    assert_eq!(reader.read(&[stroke(0, vec![])]), None);
    assert_eq!(reader.read(&[stroke(0, vec![(f64::NAN, 1.0)])]), None);
    assert_eq!(reader.read(&[stroke(0, vec![(1.0, f64::INFINITY)])]), None);
}

#[test]
fn survives_strange_strokes() {
    let reader = reader();
    let dot = |x| vec![(x, 5.0)];
    let strange: Vec<Vec<Stroke>> = vec![
        vec![stroke(0, dot(5.0))],
        (0..50).map(|i| stroke(i, dot(5.0))).collect(),
        (0..50).map(|i| stroke(i, dot(i as f64 * 400.0))).collect(),
        vec![stroke(0, vec![(3.0, 3.0); 5_000])],
        vec![stroke(0, vec![(0.0, 0.0), (1e300, 1e300)])],
        vec![stroke(0, vec![(f64::MIN, 0.0), (f64::MAX, 0.0)])],
        vec![stroke(0, vec![(0.0, 0.0), (1e-300, 0.0)])],
        vec![stroke(0, vec![(0.0, 0.0), (1.0, 0.0)]), stroke(1, vec![(0.0, 1e9), (1e9, 1e9)])],
        vec![stroke(0, vec![(0.0, 0.0), (1e6, 0.0)]), stroke(1, dot(1.0)), stroke(2, dot(2.0))],
    ];
    for (i, strokes) in strange.iter().enumerate() {
        println!("case {i}");
        if let Some(reading) = reader.read(strokes) {
            assert_sound(&reading, strokes);
        }
    }
}

#[test]
fn a_scribble_does_not_hang() {
    let reader = reader();
    let mut next = random(1);
    for count in [20, 80, 300] {
        let mut scribble = || (0..30).map(|_| (next() * 3000.0, next() * 3000.0)).collect();
        let strokes: Vec<Stroke> = (0..count).map(|i| stroke(i, scribble())).collect();
        let start = Instant::now();
        let reading = reader.read(&strokes);
        println!("{count} strokes took {:?}", start.elapsed());
        // Far slower than an iPad. This is here to catch a search that never ends.
        assert!(start.elapsed() < Duration::from_secs(20));
        if let Some(reading) = reading {
            assert_sound(&reading, &strokes);
        }
    }
}
