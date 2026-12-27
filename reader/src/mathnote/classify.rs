//! Says which symbol a group of strokes looks like.

use super::draw::{self, SIZE};
use super::geometry::Ink;
use super::names::{self, Name};
use super::nn::{dot, softmax, Linear};
use super::weights::{Tensor, Weights};

const FEATURES: usize = 256;
/// Channels going into and out of each picture layer.
const LAYERS: [(usize, usize); 3] = [(1, 32), (32, 64), (64, 128)];
/// Strokes further than this from every symbol the model knows are rejected.
pub const TOO_ODD: f64 = 15.0;

pub struct Classifier {
    labels: Vec<Name>,
    filters: Vec<Linear>,
    fc1: Linear,
    fc2: Linear,
    /// The average features of each symbol in training.
    typical: Tensor,
}

/// What a group of strokes looks like as one symbol.
#[derive(Debug, Clone)]
pub struct Look {
    /// `None` when the strokes look like no symbol the model knows.
    pub name: Option<Name>,
    pub score: f64,
    /// How unlike the typical symbol it is.
    pub odd: f64,
    /// The five likeliest symbols, likeliest first.
    pub top: Vec<(Name, f64)>,
}

impl Classifier {
    pub fn load(w: &mut Weights) -> Result<Self, String> {
        let list = w.metadata.get("labels").ok_or("the weights have no symbol list")?;
        let labels: Vec<String> = serde_json::from_str(list).map_err(|e| format!("bad symbol list: {e}"))?;
        let labels = labels
            .iter()
            .map(|l| names::find(l).ok_or(format!("unknown symbol {l}")))
            .collect::<Result<Vec<_>, _>>()?;
        if labels.is_empty() {
            return Err("the symbol list is empty".into());
        }
        let mut filters = Vec::new();
        for (i, (from, to)) in LAYERS.into_iter().enumerate() {
            let name = format!("classifier.conv{}", i + 1);
            filters.push(Linear::shaped(w, &name, &[to, from, 3, 3])?);
        }
        let side = SIZE >> LAYERS.len();
        Ok(Self {
            fc1: Linear::load(w, "classifier.fc1", 128 * side * side + 1, FEATURES)?,
            fc2: Linear::load(w, "classifier.fc2", FEATURES, labels.len())?,
            typical: w.take("classifier.prototypes", &[labels.len(), FEATURES])?,
            filters,
            labels,
        })
    }

    /// `page_size` is what the size of the strokes is measured against.
    pub fn look(&self, strokes: &[&Ink], page_size: f64) -> Look {
        let picture = draw::draw(strokes);
        // The same steps as the training code, so that rounding matches.
        let mut x: Vec<f32> = picture.iter().map(|&p| (f32::from(p) / 255.0 - 0.5) / 0.5).collect();
        let mut side = SIZE;
        for filter in &self.filters {
            x = halve(&filter.slide(&x, side), side);
            side /= 2;
        }
        // The next layer wants each channel's pixels together.
        let channels = x.len() / (side * side);
        x = (0..channels).flat_map(|c| x[c..].iter().step_by(channels)).copied().collect();
        x.push((real_diagonal(strokes) / page_size.max(1.0)) as f32);
        let mut features = self.fc1.apply(&x);
        features.iter_mut().for_each(|v| *v = v.max(0.0));
        let mut chances = self.fc2.apply(&features);
        softmax(&mut chances);

        let mut order: Vec<usize> = (0..chances.len()).collect();
        order.sort_by(|&a, &b| chances[b].total_cmp(&chances[a]));
        let best = order[0];
        let gap: Vec<f32> = features.iter().zip(self.typical.row(best)).map(|(a, b)| a - b).collect();
        let odd = f64::from(dot(&gap, &gap).sqrt());
        Look {
            name: (odd <= TOO_ODD).then_some(self.labels[best]),
            score: f64::from(chances[best]),
            odd,
            top: order.iter().take(5).map(|&i| (self.labels[i], f64::from(chances[i]))).collect(),
        }
    }
}

/// The diagonal of the ink itself, without the smallest box that dots get.
fn real_diagonal(strokes: &[&Ink]) -> f64 {
    let points = || strokes.iter().flat_map(|s| s.points.iter());
    let span = |v: &dyn Fn(&(f64, f64)) -> f64| {
        points().map(v).fold(f64::NEG_INFINITY, f64::max) - points().map(v).fold(f64::INFINITY, f64::min)
    };
    let (w, h) = (span(&|p| p.0), span(&|p| p.1));
    (w * w + h * h).sqrt()
}

/// Keeps the largest number of each 2 by 2 square.
fn halve(x: &[f32], side: usize) -> Vec<f32> {
    let channels = x.len() / (side * side);
    let mut out = vec![0.0f32; x.len() / 4];
    for (at, pixel) in x.chunks_exact(channels).enumerate() {
        let (row, column) = (at / side / 2, at % side / 2);
        let to = &mut out[(row * side / 2 + column) * channels..][..channels];
        to.iter_mut().zip(pixel).for_each(|(o, v)| *o = o.max(*v));
    }
    out
}
