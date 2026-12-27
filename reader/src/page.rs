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
}

impl Page {
    pub fn parse(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("not a Nibla page: {e}"))
    }

    /// The strokes of each handwritten line, in the order the line lists them.
    pub fn handwriting(&self) -> Vec<(&Line, Vec<Stroke>)> {
        let running = |steps: &[i64]| -> Vec<f64> {
            let add = |at: &mut i64, step: &i64| {
                *at = at.saturating_add(*step);
                Some(*at as f64)
            };
            steps.iter().scan(0, add).collect()
        };
        let strokes: HashMap<&str, Stroke> = (self.items.iter())
            .filter(|i| i.kind == "stroke")
            .filter_map(|i| {
                let (id, p) = (i.id.as_ref()?, i.points.as_ref()?);
                let points = running(&p.x).into_iter().zip(running(&p.y)).collect();
                Some((id.as_str(), Stroke { id: id.clone(), points }))
            })
            .collect();
        let handwritten = self.lines.iter().filter(|l| !l.strokes.is_empty());
        handwritten
            .map(|l| (l, l.strokes.iter().filter_map(|id| strokes.get(id.as_str()).cloned()).collect()))
            .collect()
    }
}
