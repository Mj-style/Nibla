//! The reader must cope with whatever a pen can do, not only with neat lines.

use std::time::{Duration, Instant};

use nibla_reader::mathnote::MathNote;
use nibla_reader::page::Page;
use nibla_reader::score::{score_page, Score};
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

/// Every symbol must point at real LaTeX and at strokes that were given, each used once.
/// Every alternative must fit in its place.
fn assert_sound(reading: &Reading, strokes: &[Stroke]) {
    let mut end = 0;
    for symbol in &reading.symbols {
        let [from, to] = symbol.at;
        assert!(end <= from && from < to && to <= reading.latex.len(), "{reading:?}");
        assert!((0.0..=1.0).contains(&symbol.score), "{reading:?}");
        assert!(!symbol.strokes.is_empty(), "{reading:?}");
        for id in &symbol.strokes {
            assert!(strokes.iter().any(|s| s.id == *id), "{reading:?}");
            assert_eq!(reading.symbols.iter().flat_map(|s| &s.strokes).filter(|s| *s == id).count(), 1, "{reading:?}");
        }
        for other in &symbol.others {
            assert!(!other.latex.is_empty() && other.latex.is_ascii(), "{reading:?}");
            let swapped = format!("{}{}{}", &reading.latex[..from], other.latex, &reading.latex[to..]);
            assert!(balanced(&swapped), "{swapped} from {reading:?}");
        }
        end = to;
    }
    assert!(!reading.latex.is_empty() && reading.latex.is_ascii() && balanced(&reading.latex), "{reading:?}");
}

/// Do braces, and `\left` and `\right`, come in pairs?
fn balanced(latex: &str) -> bool {
    let braces = latex.replace("\\{", "").replace("\\}", "");
    let count = |text: &str, part: &str| text.matches(part).count();
    // `\leftarrow` and `\rightarrow` aren't brackets.
    let sides = |side: &str| count(latex, side) - count(latex, &format!("{side}arrow"));
    count(&braces, "{") == count(&braces, "}") && sides("\\left") == sides("\\right")
}

fn bar(id: usize, y: f64, from: f64, to: f64) -> Stroke {
    stroke(id, (0..=20).map(|i| (from + (to - from) * f64::from(i) / 20.0, y)).collect())
}

fn one(id: usize, x: f64, y: f64) -> Stroke {
    stroke(
        id,
        vec![(x, y + 400.0), (x + 200.0, y + 200.0), (x + 400.0, y), (x + 400.0, y + 1000.0), (x + 400.0, y + 2000.0)],
    )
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

/// The samples as pages of strokes, with their names.
fn samples() -> Vec<(String, Vec<Stroke>)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/data/samples/mathnote");
    let files = std::fs::read_dir(folder).expect("run `python3 tools/get_mathnote.py --samples` first");
    let mut all: Vec<_> = files
        .map(|file| {
            let path = file.unwrap().path();
            let page = Page::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let strokes = page.handwriting().unwrap().remove(0).1;
            (path.file_stem().unwrap().to_string_lossy().into_owned(), strokes)
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// Two fraction bars can each claim to be inside the other. Such a loop once made nearly
/// the whole line vanish, while the rest still looked sure.
#[test]
fn fractions_in_fractions_keep_every_symbol() {
    let reader = reader();
    for gap in [200.0, 400.0, 500.0, 900.0] {
        let strokes = [
            one(0, 1200.0, 0.0),
            bar(1, 2000.0 + gap, 500.0, 2500.0),
            one(2, 1200.0, 2000.0 + 2.0 * gap),
            bar(3, 4000.0 + 3.0 * gap, 0.0, 3000.0),
            one(4, 1200.0, 4000.0 + 4.0 * gap),
            bar(5, 6000.0 + 5.0 * gap, 500.0, 2500.0),
            one(6, 1200.0, 6000.0 + 6.0 * gap),
        ];
        let reading = reader.read(&strokes).expect("a reading");
        assert_sound(&reading, &strokes);
        assert!(reading.unread(&strokes).is_empty(), "gap {gap}: {reading:?}");
    }
}

#[test]
fn samples_are_read_soundly_and_in_full() {
    let reader = reader();
    let mut partly = Vec::new();
    for (name, strokes) in samples() {
        let reading = reader.read(&strokes).expect("a reading");
        assert_sound(&reading, &strokes);
        if !reading.unread(&strokes).is_empty() {
            partly.push(name);
        }
    }
    // MathNote can't place one stroke here, and neither can the original.
    assert_eq!(partly, ["run_002-051"]);
}

/// A pen often slides a little when it makes a dot. That mustn't change how large the
/// rest of the line seems.
#[test]
fn dots_that_slide_do_not_spoil_the_line() {
    let reader = reader();
    let read = |slide: f64, strokes: &[Stroke], dots: &[(f64, f64)]| {
        let dots = dots.iter().enumerate().map(|(i, &(x, y))| stroke(100 + i, vec![(x, y), (x + slide, y + slide)]));
        let strokes: Vec<Stroke> = strokes.iter().cloned().chain(dots).collect();
        reader.read(&strokes).map(|r| r.latex)
    };
    for slide in [0.0, 10.0, 20.0, 40.0] {
        assert_eq!(
            read(slide, &[bar(0, 2000.0, 1300.0, 2600.0)], &[(1950.0, 1500.0), (1950.0, 2500.0)]).as_deref(),
            Some("\\div"),
            "{slide}"
        );
        let dots = [(1000.0, 2000.0), (1500.0, 2000.0), (2000.0, 2000.0)];
        let read = read(slide, &[one(0, 0.0, 0.0)], &dots).expect("a reading");
        assert!(read.starts_with('1'), "slide {slide}: {read}");
    }
}

/// The whole way from a page to a score, as the app reads. Raise this when it improves.
#[test]
fn still_reads_as_many_samples_right() {
    let reader = reader();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/data/samples/mathnote/");
    let mut total = Score::default();
    for (name, _) in samples() {
        let page = std::fs::read_to_string(format!("{folder}{name}.json")).unwrap();
        total.add(score_page(&reader, &Page::parse(&page).unwrap()).unwrap().0);
    }
    assert_eq!(total.lines, 285);
    assert!(total.right >= 167, "only {} of 285 are right", total.right);
}
