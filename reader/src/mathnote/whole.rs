//! The model that looks at the whole line at once. It only gives an opinion on a
//! finished tree, when a bar could be a minus or a fraction.

use super::geometry::Box2;
use super::names::Name;
use super::nn::{argmax, AttentionLayer, LayerNorm, Linear, Mlp, PairScorer};
use super::subset::{Embedding, Places, EDGES};
use super::votes::{Votes, FEATURES};
use super::weights::Weights;

const SIZE: usize = 64;
const HEADS: usize = 4;

pub struct WholeModel {
    embed: Embedding,
    root: Linear,
    layers: Vec<(AttentionLayer, Linear)>,
    norm: LayerNorm,
    parent: PairScorer,
    edge: Mlp,
}

impl WholeModel {
    pub fn load(w: &mut Weights) -> Result<Self, String> {
        let layer = |w: &mut Weights, i: usize| -> Result<_, String> {
            let name = format!("whole.layers.{i}");
            let bias = Linear::load(w, &format!("{name}.edge_bias"), FEATURES, HEADS)?;
            Ok((AttentionLayer::load(w, &name, SIZE, HEADS, 128)?, bias))
        };
        Ok(Self {
            embed: Embedding::load(w, "whole", SIZE)?,
            root: Linear::load(w, "whole.root_evidence_proj", FEATURES, SIZE)?,
            layers: (0..3).map(|i| layer(w, i)).collect::<Result<_, _>>()?,
            norm: LayerNorm::load(w, "whole.norm", SIZE)?,
            parent: PairScorer::load(w, "whole.parent_scorer", SIZE, 32)?,
            edge: Mlp::load(w, "whole.edge_type_mlp", 2 * SIZE, SIZE, EDGES)?,
        })
    }

    /// For each symbol, its parent and the kind of edge. `None` is the main line.
    pub fn parents(&self, names: &[Name], boxes: &[Box2], votes: &Votes) -> Vec<Option<(usize, usize)>> {
        let n = names.len();
        let features = votes.features();
        let mut h = self.embed.apply(names, &Places::of(boxes));
        for (x, f) in h.iter_mut().zip(&features) {
            for (x, d) in x.iter_mut().zip(self.root.apply(&f[n])) {
                *x += d;
            }
        }
        for (attention, bias) in &self.layers {
            let bias: Vec<Vec<_>> =
                features.iter().map(|row| row[..n].iter().map(|f| bias.apply(f)).collect()).collect();
            attention.apply(&mut h, |head, i, j| bias[i][j][head]);
        }
        let h: Vec<_> = h.iter().map(|x| self.norm.apply(x)).collect();
        let scores = self.parent.apply(&h);
        let best = scores.iter().map(|s| argmax(s)).enumerate();
        best.map(|(i, p)| (p < n).then(|| (p, argmax(&self.edge.apply(&[&h[i][..], &h[p]].concat()))))).collect()
    }
}
