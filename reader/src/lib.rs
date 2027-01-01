//! Reads the strokes of one handwritten line of math and returns LaTeX.
//!
//! The rest of Nibla only knows the [`Reader`] trait, so another handwriting model
//! can replace MathNote without changing the app.

pub mod ffi;
pub mod mathnote;
pub mod nibla;
pub mod page;
pub mod score;

use serde::Serialize;

/// One pen stroke. Positions are in hundredths of a point, as saved on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub id: String,
    pub points: Vec<(f64, f64)>,
}

/// What a reader says a line is. Serializes to the `reading` part of a line
/// (see `formats/line.schema.json`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    pub latex: String,
    pub reader: MadeBy,
    pub symbols: Vec<ReadSymbol>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MadeBy {
    pub name: String,
    pub version: String,
}

/// A piece of the LaTeX and the strokes it was read from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReadSymbol {
    /// Start and end in the LaTeX, counted from 0. The end is not included.
    pub at: [usize; 2],
    pub strokes: Vec<String>,
    pub score: f64,
    /// Left empty where a swap would break the LaTeX around it, such as for `\frac`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Other>,
}

/// Something else the strokes might say.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Other {
    pub latex: String,
    pub score: f64,
}

impl Reading {
    /// The strokes that this reading leaves out. If there are any, part of the line is
    /// missing from the LaTeX, so don't trust it for checking math.
    pub fn unread<'a>(&self, strokes: &'a [Stroke]) -> Vec<&'a str> {
        let used = |s: &&Stroke| self.symbols.iter().any(|symbol| symbol.strokes.contains(&s.id));
        strokes.iter().filter(|s| !used(s)).map(|s| s.id.as_str()).collect()
    }
}

/// Any handwriting model. Several threads may use one at the same time.
pub trait Reader: Send + Sync {
    fn made_by(&self) -> MadeBy;

    /// Reads one line. `None` means nothing could be read, so the line stays as ink.
    /// A reader may leave out strokes it can't make sense of: see [`Reading::unread`].
    fn read(&self, strokes: &[Stroke]) -> Option<Reading>;
}
