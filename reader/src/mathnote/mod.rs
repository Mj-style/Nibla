//! MathNote OCR, rewritten in Rust so that it runs inside the iPad app and in Chrome.
//!
//! Original: <https://github.com/YonatanNemtsov/mathnote-ocr>, copyright 2026 Yonatan
//! Nemtsov, at commit 410741e, Apache-2.0 (`docs/licenses/mathnote-ocr.txt`). This follows its default settings. The steps are:
//!
//! 1. `group` finds which strokes make one symbol, asking `classify` what each looks like.
//! 2. `tree` works out how the symbols relate, using `subset`, `votes` and `whole`.
//! 3. `latex` writes the result.
//!
//! Where this differs from the original on purpose:
//!
//! - Every line is moved and scaled to one usual size first (`fit`), because the original
//!   reads the same writing worse when it is larger or smaller.
//! - `<` or `>` above a bar becomes `\le` or `\ge`. The original has this rule, but it looks
//!   for names that its symbol model never gives.
//! - Scribbles stop early (the limits in `group` and `tree`), where the original could
//!   search for a very long time.
//! - Two bars that each claim to be inside the other are put right (`untangle`). The
//!   original can lose everything inside such a loop.
//! - Three patterns of separate strokes, for i, j, `!` and pi, now work. The original has
//!   them in an order that never matches.
//! - Symbols on the main line are always written from left to right.
//! - The LaTeX is rewritten into the forms Nibla's other parts expect (`for_nibla`).
//!
//! Where a symbol has votes for fewer than three places, the original fills up the list
//! with places nobody voted for, in no fixed order. Ours are in a fixed order, so a few
//! unclear lines come out differently.

mod classify;
pub mod draw;
pub mod geometry;
mod group;
mod latex;
mod names;
pub(crate) mod nn;
mod subset;
mod tree;
mod votes;
pub(crate) mod weights;
mod whole;

use crate::{MadeBy, Other, ReadSymbol, Reader, Reading, Stroke};
use classify::Classifier;
use geometry::{Box2, Ink};
use group::Symbol;
use latex::Piece;
use subset::{Asker, SubsetModel};
use tree::Builder;
use weights::Weights;
use whole::WholeModel;

pub struct MathNote {
    classifier: Classifier,
    subset: SubsetModel,
    whole: WholeModel,
}

/// A line as MathNote reads it, before it's turned into Nibla's LaTeX.
pub struct Parsed {
    symbols: Vec<Symbol>,
    pieces: Vec<Piece>,
}

impl Parsed {
    /// Exactly what the Python version would write.
    pub fn original_latex(&self) -> String {
        self.pieces.iter().map(|p| p.text.as_str()).collect()
    }
}

impl MathNote {
    /// Loads the file that `tools/get_mathnote.py` makes.
    pub fn load(weights: &[u8]) -> Result<Self, String> {
        let mut w = Weights::parse(weights)?;
        Ok(Self {
            classifier: Classifier::load(&mut w)?,
            subset: SubsetModel::load(&mut w)?,
            whole: WholeModel::load(&mut w)?,
        })
    }

    /// Reads strokes given in MathNote's own pixels.
    pub fn parse(&self, strokes: &[Vec<(f64, f64)>], page_size: f64) -> Option<Parsed> {
        let ink: Vec<Ink> = strokes.iter().filter(|s| !s.is_empty()).map(|s| Ink::new(s.clone())).collect();
        if ink.is_empty() {
            return None;
        }
        let mut symbols = group::group(&ink, &self.classifier, page_size);
        if symbols.is_empty() {
            return None;
        }
        symbols.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let builder = Builder { asker: Asker::new(&self.subset), whole: &self.whole };
        let tree = builder.build(&symbols);
        let pieces = latex::write(&tree);
        for (symbol, name) in symbols.iter_mut().zip(tree.names) {
            symbol.name = name;
        }
        Some(Parsed { symbols, pieces })
    }
}

/// Moves and scales a line to the size of writing MathNote was trained on, so that it
/// reads the same wherever it is on the page and however large it is.
fn fit(strokes: &[&Stroke]) -> (Vec<Vec<(f64, f64)>>, f64) {
    const USUAL_STROKE: f64 = 20.0;
    const PAGE: f64 = 300.0;
    let boxes: Vec<Box2> = strokes.iter().map(|s| real_box(&s.points)).collect();
    // Dots say nothing about the size of the writing, and a pen often slides a little in
    // one. A long bar says less than an upright stroke, so it counts as a third.
    let size = |b: &Box2| if b.h < 0.3 * b.w { b.w / 3.0 } else { b.diagonal() };
    let largest = boxes.iter().map(size).fold(0.0, f64::max);
    let mut sizes: Vec<f64> = boxes.iter().filter(|b| b.diagonal() > largest / 6.0).map(Box2::diagonal).collect();
    sizes.sort_by(f64::total_cmp);
    let usual = sizes.get(sizes.len() / 2).copied().unwrap_or(1.0);
    let scale = USUAL_STROKE / usual;
    let all = Box2::around(boxes.into_iter());
    let place = |p: &(f64, f64)| ((p.0 - all.x) * scale, (p.1 - all.y) * scale);
    (strokes.iter().map(|s| s.points.iter().map(place).collect()).collect(), PAGE)
}

fn real_box(points: &[(f64, f64)]) -> Box2 {
    Box2::around(points.iter().map(|&(x, y)| Box2 { x, y, w: 0.0, h: 0.0 }))
}

impl Reader for MathNote {
    fn made_by(&self) -> MadeBy {
        MadeBy { name: "mathnote".into(), version: "0.2.1-410741e".into() }
    }

    fn read(&self, strokes: &[Stroke]) -> Option<Reading> {
        let real = |s: &&Stroke| !s.points.is_empty() && s.points.iter().all(|p| p.0.is_finite() && p.1.is_finite());
        let strokes: Vec<&Stroke> = strokes.iter().filter(real).collect();
        let (pixels, page_size) = fit(&strokes);
        let parsed = self.parse(&pixels, page_size)?;
        let ids = |symbols: &[usize]| {
            let strokes_of = |&s: &usize| parsed.symbols[s].strokes.iter().map(|&i| strokes[i].id.clone());
            symbols.iter().flat_map(strokes_of).collect()
        };
        let mut latex = String::new();
        let mut found = Vec::new();
        for piece in for_nibla(&parsed.pieces) {
            // A command such as \pi needs a space before a letter, or they'd run together.
            let command = latex.rfind('\\').is_some_and(|at| latex[at + 1..].chars().all(|c| c.is_ascii_alphabetic()));
            if command && !latex.ends_with('\\') && piece.text.starts_with(|c: char| c.is_ascii_alphabetic()) {
                latex.push(' ');
            }
            let start = latex.len();
            latex.push_str(&piece.text);
            if piece.symbols.is_empty() {
                continue;
            }
            let score = piece.symbols.iter().map(|&s| parsed.symbols[s].sureness()).fold(1.0, f64::min);
            let others = match piece.symbols[..] {
                // Swapping a bracket or a command with arguments would break the LaTeX around it.
                [only] if !takes_more(&piece.text) => others(&parsed.symbols[only]),
                _ => Vec::new(),
            };
            let score = round(score.clamp(0.0, 1.0));
            found.push(ReadSymbol { at: [start, latex.len()], strokes: ids(&piece.symbols), score, others });
        }
        if latex.is_empty() {
            return None;
        }
        Some(Reading { latex, reader: self.made_by(), symbols: found })
    }
}

fn takes_more(latex: &str) -> bool {
    let commands = ["\\left", "\\right", "\\frac", "\\sqrt", "\\binom"];
    !latex.ends_with("arrow") && commands.iter().any(|c| latex.starts_with(c))
}

fn round(score: f64) -> f64 {
    (score * 1000.0).round() / 1000.0
}

/// Other symbols worth offering when the writer taps this one.
fn others(symbol: &Symbol) -> Vec<Other> {
    let own = symbol.name.latex();
    let mut found: Vec<Other> = Vec::new();
    for (name, score) in &symbol.top {
        let latex = nibla_name(name.latex());
        if *score >= 0.01 && latex != nibla_name(own) && !latex.is_empty() && found.iter().all(|o| o.latex != latex) {
            found.push(Other { latex: latex.to_string(), score: round(*score) });
        }
    }
    found
}

fn nibla_name(latex: &str) -> &str {
    match latex {
        "\\leq" => "\\le",
        "\\geq" => "\\ge",
        "\\neq" => "\\ne",
        "sqrt" | "\\sqrt" => "\\sqrt{}",
        other => other,
    }
}

/// Rewrites MathNote's LaTeX into the forms listed in `formats/examples/latex.json`:
/// no needless spaces, and `f'` for a prime.
fn for_nibla(pieces: &[Piece]) -> Vec<Piece> {
    let pieces: Vec<&Piece> = pieces.iter().filter(|p| p.text != " ").collect();
    let mut out: Vec<Piece> = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        if pieces[i].text == "^" {
            let primes = pieces[i + 2..].iter().take_while(|p| p.text == "\\prime").count();
            if primes > 0 && pieces.get(i + 2 + primes).is_some_and(|p| p.text == "}") {
                out.extend(pieces[i + 2..i + 2 + primes].iter().map(|p| Piece { text: "'".into(), ..(*p).clone() }));
                i += primes + 3;
                continue;
            }
        }
        let piece = pieces[i];
        // A root with something inside writes its own braces.
        let text = if piece.text == "\\sqrt" { "\\sqrt" } else { nibla_name(&piece.text) };
        out.push(Piece { text: text.to_string(), symbols: piece.symbols.clone() });
        i += 1;
    }
    out
}
