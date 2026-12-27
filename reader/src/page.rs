//! Reads strokes and lines out of a saved Nibla page (see `formats/README.md`).

use std::collections::HashMap;

use serde::Deserialize;

use crate::Stroke;

#[derive(Deserialize)]
pub struct Page {
    #[serde(default)]
    items: Vec<Item>,
    #[serde(default)]
    pub lines: Vec<Line>,
}

/// Anything drawn on the page. Only strokes have an id and points.
#[derive(Deserialize)]
struct Item {
    kind: String,
    id: Option<String>,
    points: Option<Points>,
}

/// Each list holds its first value, then the change from one point to the next.
#[derive(Deserialize)]
struct Points {
    x: Vec<i64>,
    y: Vec<i64>,
}

#[derive(Deserialize)]
pub struct Line {
    pub id: String,
    #[serde(default)]
    pub strokes: Vec<String>,
    pub reading: Option<SavedReading>,
}

#[derive(Deserialize)]
pub struct SavedReading {
    pub latex: String,
    original: Option<String>,
    reader: Option<serde_json::Value>,
    #[serde(default)]
    symbols: Vec<SavedSymbol>,
}

#[derive(Deserialize)]
struct SavedSymbol {
    #[serde(default)]
    settled: bool,
}

impl SavedReading {
    /// Did a person decide what this line says? Otherwise it's only what a reader guessed.
    pub fn is_checked(&self) -> bool {
        let settled = !self.symbols.is_empty() && self.symbols.iter().all(|s| s.settled);
        self.reader.is_none() || self.original.is_some() || settled
    }
}

impl Page {
    pub fn parse(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("not a Nibla page: {e}"))
    }

    /// The strokes of each handwritten line, in the order the line lists them.
    pub fn handwriting(&self) -> Result<Vec<(&Line, Vec<Stroke>)>, String> {
        let running = |steps: &[i64]| -> Vec<f64> {
            let add = |at: &mut i64, step: &i64| {
                *at = at.saturating_add(*step);
                Some(*at as f64)
            };
            steps.iter().scan(0, add).collect()
        };
        let mut strokes: HashMap<&str, Stroke> = HashMap::new();
        for item in self.items.iter().filter(|i| i.kind == "stroke") {
            if let (Some(id), Some(p)) = (&item.id, &item.points) {
                let points = running(&p.x).into_iter().zip(running(&p.y)).collect();
                strokes.insert(id, Stroke { id: id.clone(), points });
            }
        }
        let find = |id: &String| strokes.get(id.as_str()).cloned().ok_or(format!("stroke {id} isn't on the page"));
        let handwritten = self.lines.iter().filter(|l| !l.strokes.is_empty());
        handwritten.map(|l| Ok((l, l.strokes.iter().map(find).collect::<Result<_, _>>()?))).collect()
    }
}
