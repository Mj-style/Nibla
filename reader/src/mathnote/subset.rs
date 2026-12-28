//! The model that looks at up to eight neighboring symbols and guesses how they relate:
//! which is the exponent, numerator and so on of which.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::geometry::Box2;
use super::names::Name;
use super::nn::{argmax, softmax, AttentionLayer, LayerNorm, Mlp, PairScorer};
use super::weights::{Tensor, Weights};

const SIZE: usize = 128;
const HEADS: usize = 4;
/// The number of ways one symbol can hang off another (see `tree::Edge`).
pub const EDGES: usize = 8;
/// The most symbols the model looks at together.
pub const MOST: usize = 8;

/// A table with one row per symbol name, plus rows for size and height on the line.
pub struct Embedding {
    symbol: Tensor,
    height: Tensor,
    offset: Tensor,
}

impl Embedding {
    pub fn load(w: &mut Weights, model: &str, size: usize) -> Result<Self, String> {
        Ok(Self {
            symbol: w.take(&format!("{model}.symbol_embed.weight"), &[128, size])?,
            height: w.take(&format!("{model}.height_embed.weight"), &[4, size])?,
            offset: w.take(&format!("{model}.yoff_embed.weight"), &[4, size])?,
        })
    }

    pub fn apply(&self, names: &[Name], places: &Places) -> Vec<Vec<f32>> {
        let rows = names.iter().zip(&places.sizes);
        rows.map(|(name, &(height, offset))| {
            let symbol = self.symbol.row(name.0 as usize).iter();
            let place = self.height.row(height).iter().zip(self.offset.row(offset));
            symbol.zip(place).map(|(s, (h, o))| s + h + o).collect()
        })
        .collect()
    }
}

/// Where symbols sit relative to each other, rounded into a few steps.
pub struct Places {
    /// Height and distance from the middle, for each symbol.
    pub sizes: Vec<(usize, usize)>,
    /// Up or down, sideways and relative size, for each pair.
    pub pairs: Vec<Vec<[usize; 3]>>,
}

impl Places {
    pub fn of(boxes: &[Box2]) -> Self {
        // 32-bit numbers, because the model was trained on numbers rounded that way.
        let h: Vec<f32> = boxes.iter().map(|b| (b.h as f32).max(0.001)).collect();
        let cx: Vec<f32> = boxes.iter().map(|b| b.x as f32 + b.w as f32 * 0.5).collect();
        let cy: Vec<f32> = boxes.iter().zip(&h).map(|(b, h)| b.y as f32 + h * 0.5).collect();
        let (usual_h, usual_cy) = (lower_middle(&h), lower_middle(&cy));
        let step = |x: f32, limits: &[f32]| limits.iter().filter(|&&l| l < x).count();
        const EVEN: [f32; 7] = [-1.0, -0.5, -0.2, 0.0, 0.2, 0.5, 1.0];
        const SIDEWAYS: [f32; 7] = [-1.0, 0.0, 0.5, 1.0, 2.0, 3.0, 5.0];
        let sizes = h.iter().zip(&cy);
        Self {
            sizes: sizes
                .map(|(h, cy)| {
                    (step(h / usual_h, &[0.5, 0.8, 1.2]), step((cy - usual_cy) / usual_h, &[-0.3, 0.0, 0.3]))
                })
                .collect(),
            pairs: (0..boxes.len())
                .map(|i| {
                    let pair = |j: usize| {
                        [
                            step((cy[j] - cy[i]) / usual_h, &EVEN),
                            step((cx[j] - cx[i]) / usual_h, &SIDEWAYS),
                            step((h[j] / h[i]).log2(), &EVEN),
                        ]
                    };
                    (0..boxes.len()).map(pair).collect()
                })
                .collect(),
        }
    }
}

/// The middle value, or the lower of the two middle ones.
fn lower_middle(xs: &[f32]) -> f32 {
    let mut sorted = xs.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[(sorted.len() - 1) / 2]
}

/// The model's best guess for one symbol of a set.
#[derive(Debug, Clone)]
pub struct Guess {
    /// Place in the set, or `None` for a symbol on the main line.
    pub parent: Option<usize>,
    pub sure: f64,
    pub edge: usize,
    pub order: f64,
    /// The symbol just before it on the same line, or `None` if it's first.
    pub before: Option<usize>,
    pub before_sure: f64,
}

struct Layer {
    attention: AttentionLayer,
    /// How much up-down distance, sideways distance and size matter to each head.
    place: [Tensor; 3],
}

pub struct SubsetModel {
    embed: Embedding,
    layers: Vec<Layer>,
    norm: LayerNorm,
    parent: PairScorer,
    before: PairScorer,
    edge: Mlp,
    edge_root: Mlp,
    order: Mlp,
    order_root: Mlp,
}

impl SubsetModel {
    pub fn load(w: &mut Weights) -> Result<Self, String> {
        let layer = |w: &mut Weights, i: usize| -> Result<Layer, String> {
            let name = format!("subset.enc_layers.{i}");
            let mut place = |part: &str| w.take(&format!("{name}.{part}.weight"), &[8, HEADS]);
            let place = [place("v_off_bias")?, place("h_off_bias")?, place("size_bias")?];
            Ok(Layer { attention: AttentionLayer::load(w, &name, SIZE, HEADS, 256)?, place })
        };
        Ok(Self {
            embed: Embedding::load(w, "subset", SIZE)?,
            layers: vec![layer(w, 0)?, layer(w, 1)?],
            norm: LayerNorm::load(w, "subset.enc_norm", SIZE)?,
            parent: PairScorer::load(w, "subset.arc_scorer", SIZE, 64)?,
            before: PairScorer::load(w, "subset.seq_scorer", SIZE, 64)?,
            edge: Mlp::load(w, "subset.edge_type_mlp", 2 * SIZE, SIZE, EDGES)?,
            edge_root: Mlp::load(w, "subset.root_edge_mlp", SIZE, SIZE, EDGES)?,
            order: Mlp::load(w, "subset.order_mlp", 2 * SIZE, SIZE, 1)?,
            order_root: Mlp::load(w, "subset.root_order_mlp", SIZE, SIZE, 1)?,
        })
    }

    pub fn guess(&self, names: &[Name], boxes: &[Box2]) -> Vec<Guess> {
        let n = names.len();
        let places = Places::of(boxes);
        let mut h = self.embed.apply(names, &places);
        for layer in &self.layers {
            layer.attention.apply(&mut h, |head, i, j| {
                let at = places.pairs[i][j];
                (0..3).map(|k| layer.place[k].row(at[k])[head]).sum()
            });
        }
        let h: Vec<Vec<f32>> = h.iter().map(|x| self.norm.apply(x)).collect();
        let pick = |scores: &[f32]| {
            let best = argmax(scores);
            let mut chances = scores.to_vec();
            softmax(&mut chances);
            ((best < n).then_some(best), f64::from(chances[best]))
        };
        let rows = self.parent.apply(&h).into_iter().zip(self.before.apply(&h)).zip(&h);
        rows.map(|((parents, befores), own)| {
            let (parent, sure) = pick(&parents);
            let (before, before_sure) = pick(&befores);
            let (edge, order) = match parent {
                Some(p) => {
                    let pair = [&own[..], &h[p]].concat();
                    (self.edge.apply(&pair), self.order.apply(&pair))
                }
                None => (self.edge_root.apply(own), self.order_root.apply(own)),
            };
            Guess { parent, sure, edge: argmax(&edge), order: f64::from(order[0]), before, before_sure }
        })
        .collect()
    }
}

/// Sets of neighboring symbols: each symbol with those nearest to it.
pub fn neighborhoods(boxes: &[Box2]) -> Vec<Vec<usize>> {
    let mut heights: Vec<f64> = boxes.iter().map(|b| b.h).collect();
    heights.sort_by(f64::total_cmp);
    let reach = 4.0 * heights[heights.len() / 2];
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for (i, own) in boxes.iter().enumerate() {
        let distance = |b: &Box2| {
            let (dx, dy) = own.gaps(b);
            dx.hypot(dy)
        };
        let mut others: Vec<(usize, f64)> =
            boxes.iter().enumerate().filter(|(j, _)| *j != i).map(|(j, b)| (j, distance(b))).collect();
        others.sort_by(|a, b| a.1.total_cmp(&b.1));
        let close = others.iter().filter(|(_, d)| *d <= reach).count();
        others.truncate(close.clamp(2, MOST - 1));
        let mut set: Vec<usize> = others.iter().map(|(j, _)| *j).chain([i]).collect();
        set.sort_unstable();
        if !sets.contains(&set) {
            sets.push(set);
        }
    }
    sets
}

/// The symbols of a small set, with the bits of their boxes, so that it can be looked up.
type Question = Vec<(Name, [u64; 4])>;

/// Remembers answers, because the same small sets come up again and again.
pub struct Asker<'a> {
    model: &'a SubsetModel,
    seen: RefCell<HashMap<Question, Rc<Vec<Guess>>>>,
}

impl<'a> Asker<'a> {
    pub fn new(model: &'a SubsetModel) -> Self {
        Self { model, seen: RefCell::default() }
    }

    /// Every guess for every neighborhood of these symbols.
    pub fn ask(&self, names: &[Name], boxes: &[Box2]) -> Vec<(Vec<usize>, Rc<Vec<Guess>>)> {
        neighborhoods(boxes)
            .into_iter()
            .map(|set| {
                let key =
                    set.iter().map(|&i| (names[i], [boxes[i].x, boxes[i].y, boxes[i].w, boxes[i].h].map(f64::to_bits)));
                let guess = || {
                    let names: Vec<_> = set.iter().map(|&i| names[i]).collect();
                    let boxes: Vec<_> = set.iter().map(|&i| boxes[i]).collect();
                    Rc::new(self.model.guess(&names, &boxes))
                };
                let guesses = self.seen.borrow_mut().entry(key.collect()).or_insert_with(guess).clone();
                (set, guesses)
            })
            .collect()
    }
}
