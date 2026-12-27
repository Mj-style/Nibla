//! The Rust version must give the same answers as the original Python one.

use std::collections::BTreeMap;
use std::path::Path;

use nibla_reader::mathnote::MathNote;
use nibla_reader::page::Page;

/// Tiny rounding differences can tip a close call, so a few may differ.
const MOST_DIFFERENT: usize = 6;

#[test]
fn reads_the_samples_as_the_original_does() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let samples = here.join("data/samples/mathnote");
    let weights = std::fs::read(here.join("data/mathnote.safetensors"));
    let (Ok(weights), true) = (weights, samples.exists()) else {
        panic!("run `python3 tools/get_mathnote.py --samples` first");
    };
    let reader = MathNote::load(&weights).expect("the weights load");
    let answers: BTreeMap<String, String> =
        serde_json::from_str(include_str!("original_answers.json")).expect("the answers are JSON");
    assert_eq!(answers.len(), 285);
    let mut different = Vec::new();
    for (name, original) in &answers {
        let json = std::fs::read_to_string(samples.join(format!("{name}.json"))).expect("a sample page");
        let page = Page::parse(&json).expect("a Nibla page");
        let strokes: Vec<Vec<(f64, f64)>> = (page.handwriting()[0].1.iter())
            .map(|s| s.points.iter().map(|p| (p.0 / 100.0, p.1 / 100.0)).collect())
            .collect();
        // The original measures size against the furthest point, in whole pixels.
        let furthest = strokes.iter().flatten().map(|p| p.0.max(p.1)).fold(0.0, f64::max).floor();
        let ours = reader.parse(&strokes, furthest).map_or(String::new(), |p| p.original_latex());
        if ours != *original {
            different.push(format!("{name}\n  original: {original}\n  ours:     {ours}"));
        }
    }
    println!("{} of {} differ\n{}", different.len(), answers.len(), different.join("\n"));
    assert!(different.len() <= MOST_DIFFERENT, "{} differ:\n{}", different.len(), different.join("\n"));
}
