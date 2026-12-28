//! Adds up the subset model's guesses into votes over the whole line.

use super::geometry::Box2;
use super::names::Name;
use super::subset::{Asker, EDGES};

/// Votes from all the guesses. In the parent columns, column `n` means "on the main line".
pub struct Votes {
    pub n: usize,
    parent: Vec<f32>,
    pub before: Vec<Vec<f32>>,
    order_sum: Vec<Vec<f32>>,
    order_weight: Vec<Vec<f32>>,
    together: Vec<Vec<f32>>,
}

/// The number of facts [`Votes::features`] gives for each pair.
pub const FEATURES: usize = EDGES + 3;

impl Votes {
    pub fn collect(names: &[Name], boxes: &[Box2], asker: &Asker) -> Self {
        let n = names.len();
        let mut v = Self {
            n,
            parent: vec![0.0; n * (n + 1) * EDGES],
            before: vec![vec![0.0; n + 1]; n],
            order_sum: vec![vec![0.0; n + 1]; n],
            order_weight: vec![vec![0.0; n + 1]; n],
            together: vec![vec![0.0; n]; n],
        };
        for (set, guesses) in asker.ask(names, boxes) {
            for (i, g) in set.iter().copied().zip(guesses.iter()) {
                let parent = g.parent.map_or(n, |p| set[p]);
                v.order_sum[i][parent] += (g.sure * g.order) as f32;
                v.order_weight[i][parent] += g.sure as f32;
                if g.parent.is_some() {
                    v.parent_mut(i, parent)[g.edge] += g.sure as f32;
                } else {
                    v.parent_mut(i, n)[0] += g.sure as f32;
                    // On the main line, so none of the others is its parent.
                    for &j in set.iter().filter(|&&j| j != i) {
                        v.parent_mut(i, j)[0] -= (g.sure / (set.len() - 1) as f64) as f32;
                    }
                }
                v.before[i][g.before.map_or(n, |b| set[b])] += g.before_sure as f32;
                for &j in set.iter().filter(|&&j| j != i) {
                    v.together[i][j] += 1.0;
                }
            }
        }
        v
    }

    /// Votes that `parent` holds `child`, one for each kind of edge. Can be negative.
    pub fn parent(&self, child: usize, parent: usize) -> &[f32] {
        &self.parent[(child * (self.n + 1) + parent) * EDGES..][..EDGES]
    }

    fn parent_mut(&mut self, child: usize, parent: usize) -> &mut [f32] {
        &mut self.parent[(child * (self.n + 1) + parent) * EDGES..][..EDGES]
    }

    /// All of a child's votes, with negative ones as 0: for each parent, each edge.
    pub fn positive(&self, child: usize) -> Vec<f32> {
        let width = (self.n + 1) * EDGES;
        self.parent[child * width..][..width].iter().map(|v| v.max(0.0)).collect()
    }

    /// What the whole-line model is told about each (child, parent) pair.
    pub fn features(&self) -> Vec<Vec<[f32; FEATURES]>> {
        const TINY: f32 = 1e-6;
        let others = self.n.saturating_sub(1).max(1) as f32;
        let pair = |i: usize, j: usize| {
            let votes = self.parent(i, j);
            let met = if j < self.n { self.together[i][j] } else { self.together[i].iter().sum::<f32>() / others };
            let met = met.max(TINY);
            let total = votes.iter().sum::<f32>().max(TINY);
            let mut f = [0.0; FEATURES];
            for (f, v) in f.iter_mut().zip(votes) {
                *f = v / total;
            }
            f[EDGES] = total / met;
            f[EDGES + 1] = self.order_sum[i][j] / self.order_weight[i][j].max(TINY);
            f[EDGES + 2] = self.before[i][j] / met;
            f
        };
        (0..self.n).map(|i| (0..=self.n).map(|j| pair(i, j)).collect()).collect()
    }
}
