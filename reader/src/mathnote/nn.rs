//! The few neural-network building blocks MathNote's three models use.

use std::borrow::Borrow;

use super::weights::{Tensor, Weights};

type Load<T> = Result<T, String>;

/// Index of the largest number; the first one if several are equal.
pub fn argmax(xs: &[f32]) -> usize {
    let mut best = 0;
    for (i, &x) in xs.iter().enumerate() {
        if x > xs[best] {
            best = i;
        }
    }
    best
}

/// Turns scores into probabilities that add up to 1.
pub fn softmax(xs: &mut [f32]) {
    let max = xs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0;
    for x in xs.iter_mut() {
        *x = (*x - max).exp();
        sum += *x;
    }
    for x in xs.iter_mut() {
        *x /= sum;
    }
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    // Eight running sums let the compiler use the processor's wide instructions.
    let mut sums = [0.0f32; 8];
    let ((a, rest_a), (b, rest_b)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = rest_a.iter().zip(rest_b).map(|(x, y)| x * y).sum();
    for (x, y) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += x[i] * y[i];
        }
    }
    sums.iter().sum::<f32>() + rest
}

/// The exact GELU, a smooth bend. Not the tanh shortcut.
pub fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + libm::erff(x * std::f32::consts::FRAC_1_SQRT_2))
}

/// `y = weight * x + bias`
pub struct Linear {
    /// The weights turned on their side: one row per input. Adding whole rows at a time
    /// is several times faster than working out each output on its own.
    by_input: Vec<f32>,
    bias: Vec<f32>,
}

impl Linear {
    pub fn load(w: &mut Weights, name: &str, inputs: usize, outputs: usize) -> Load<Self> {
        Self::shaped(w, name, &[outputs, inputs])
    }

    /// A layer whose weights have a row per output, however that row is split up.
    pub fn shaped(w: &mut Weights, name: &str, shape: &[usize]) -> Load<Self> {
        let weight = w.take(&format!("{name}.weight"), shape)?.data;
        let outputs = shape[0];
        let inputs = weight.len() / outputs;
        let by_input = (0..inputs).flat_map(|i| weight[i..].iter().step_by(inputs)).copied().collect();
        Ok(Self { by_input, bias: w.take(&format!("{name}.bias"), &[outputs])?.data })
    }

    pub fn apply(&self, x: &[f32]) -> Vec<f32> {
        let mut y = self.bias.clone();
        self.add(x.iter().copied().enumerate(), &mut y);
        y
    }

    /// Adds the effect of some of the inputs. Zeros are skipped, which saves most of the
    /// work on pictures, since they're mostly empty.
    fn add(&self, inputs: impl Iterator<Item = (usize, f32)>, y: &mut [f32]) {
        let outputs = y.len();
        let mut four = [(0.0, &[][..]); 4];
        let mut held = 0;
        for (i, x) in inputs.filter(|(_, x)| *x != 0.0) {
            four[held] = (x, &self.by_input[i * outputs..][..outputs]);
            held += 1;
            if held == 4 {
                held = 0;
                let [(p, a), (q, b), (r, c), (s, d)] = four;
                for ((((y, a), b), c), d) in y.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                    *y += p * a + q * b + r * c + s * d;
                }
            }
        }
        for (x, row) in &four[..held] {
            y.iter_mut().zip(*row).for_each(|(y, w)| *y += x * w);
        }
    }

    /// Slides a 3 by 3 filter over a picture, keeping only positive results. The picture
    /// is a list of pixels, each with all its channels together.
    pub fn slide(&self, x: &[f32], side: usize) -> Vec<f32> {
        let channels = x.len() / (side * side);
        let mut out = Vec::with_capacity(side * side * self.bias.len());
        for at in 0..side * side {
            let start = out.len();
            out.extend_from_slice(&self.bias);
            let (row, column) = (at / side, at % side);
            let near = (0..9).filter_map(|k| {
                // Past the edge there's nothing to add.
                let (r, c) = ((row + k / 3).checked_sub(1)?, (column + k % 3).checked_sub(1)?);
                (r < side && c < side).then(|| (k, &x[(r * side + c) * channels..][..channels]))
            });
            let inputs = near.flat_map(|(k, pixel)| pixel.iter().enumerate().map(move |(c, &v)| (c * 9 + k, v)));
            self.add(inputs, &mut out[start..]);
        }
        out.iter_mut().for_each(|v| *v = v.max(0.0));
        out
    }
}

/// Two linear layers with a smooth bend between them.
pub struct Mlp {
    first: Linear,
    second: Linear,
}

impl Mlp {
    pub fn load(w: &mut Weights, name: &str, inputs: usize, hidden: usize, outputs: usize) -> Load<Self> {
        Ok(Self {
            first: Linear::load(w, &format!("{name}.0"), inputs, hidden)?,
            second: Linear::load(w, &format!("{name}.3"), hidden, outputs)?,
        })
    }

    pub fn apply(&self, x: &[f32]) -> Vec<f32> {
        let mut h = self.first.apply(x);
        h.iter_mut().for_each(|v| *v = gelu(*v));
        self.second.apply(&h)
    }
}

/// Rescales a list of numbers to average 0 and spread 1, then applies a learned scale.
pub struct LayerNorm {
    weight: Tensor,
    bias: Tensor,
}

impl LayerNorm {
    pub fn load(w: &mut Weights, name: &str, size: usize) -> Load<Self> {
        Ok(Self {
            weight: w.take(&format!("{name}.weight"), &[size])?,
            bias: w.take(&format!("{name}.bias"), &[size])?,
        })
    }

    pub fn apply(&self, x: &[f32]) -> Vec<f32> {
        let n = x.len() as f32;
        let mean = x.iter().sum::<f32>() / n;
        let variance = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
        let scale = 1.0 / (variance + 1e-5).sqrt();
        x.iter()
            .zip(self.weight.data.iter().zip(&self.bias.data))
            .map(|(v, (w, b))| (v - mean) * scale * w + b)
            .collect()
    }
}

/// What one place shows to the places that look at it.
pub struct Seen {
    /// Compared with what the other place asks for, to decide how much attention this gets.
    key: Vec<f32>,
    /// What is handed over.
    value: Vec<f32>,
}

/// Lets one place gather what it needs from others. It asks a question, and every other
/// place counts as much as its key fits that question. Each head asks its own question.
pub struct Attention {
    q: Linear,
    k: Linear,
    v: Linear,
    o: Linear,
    heads: usize,
}

impl Attention {
    pub fn load(w: &mut Weights, name: &str, size: usize, heads: usize) -> Load<Self> {
        let mut linear = |part: &str| Linear::load(w, &format!("{name}.{part}"), size, size);
        Ok(Self { q: linear("W_q")?, k: linear("W_k")?, v: linear("W_v")?, o: linear("W_o")?, heads })
    }

    pub fn show(&self, x: &[f32]) -> Seen {
        Seen { key: self.k.apply(x), value: self.v.apply(x) }
    }

    /// `bias(head, j)` adds what is already known about place j to the attention it gets.
    pub fn look<S: Borrow<Seen>>(&self, x: &[f32], seen: &[S], bias: impl Fn(usize, usize) -> f32) -> Vec<f32> {
        let question = self.q.apply(x);
        let size = question.len();
        let part = size / self.heads;
        let root = (part as f32).sqrt();
        let mut out = vec![0.0; size];
        for head in 0..self.heads {
            let span = head * part..(head + 1) * part;
            let mut attention = Vec::with_capacity(seen.len());
            for (j, other) in seen.iter().enumerate() {
                let fit = dot(&question[span.clone()], &other.borrow().key[span.clone()]);
                attention.push(fit / root + bias(head, j));
            }
            softmax(&mut attention);
            for (a, other) in attention.iter().zip(seen) {
                for (o, x) in out[span.clone()].iter_mut().zip(&other.borrow().value[span.clone()]) {
                    *o += a * x;
                }
            }
        }
        self.o.apply(&out)
    }
}

/// One transformer layer. `bias(head, i, j)` adds what is known about the pair of
/// symbols (i, j) to how much i pays attention to j.
pub struct AttentionLayer {
    attention: Attention,
    norm1: LayerNorm,
    norm2: LayerNorm,
    ff: Mlp,
}

impl AttentionLayer {
    pub fn load(w: &mut Weights, name: &str, size: usize, heads: usize, hidden: usize) -> Load<Self> {
        Ok(Self {
            attention: Attention::load(w, name, size, heads)?,
            norm1: LayerNorm::load(w, &format!("{name}.norm1"), size)?,
            norm2: LayerNorm::load(w, &format!("{name}.norm2"), size)?,
            ff: Mlp::load(w, &format!("{name}.ff"), size, hidden, size)?,
        })
    }

    pub fn apply(&self, xs: &mut [Vec<f32>], bias: impl Fn(usize, usize, usize) -> f32) {
        let normed: Vec<_> = xs.iter().map(|x| self.norm1.apply(x)).collect();
        let seen: Vec<_> = normed.iter().map(|x| self.attention.show(x)).collect();
        for (i, x) in xs.iter_mut().enumerate() {
            let change = self.attention.look(&normed[i], &seen, |head, j| bias(head, i, j));
            for (x, d) in x.iter_mut().zip(change) {
                *x += d;
            }
        }
        for x in xs.iter_mut() {
            let change = self.ff.apply(&self.norm2.apply(x));
            for (x, d) in x.iter_mut().zip(change) {
                *x += d;
            }
        }
    }
}

/// Scores every pair (child, parent). The last column is "has no parent".
pub struct PairScorer {
    child: Linear,
    parent: Linear,
    u: Tensor,
    b_child: Linear,
    b_parent: Linear,
    root: Tensor,
}

impl PairScorer {
    pub fn load(w: &mut Weights, name: &str, size: usize, inner: usize) -> Load<Self> {
        Ok(Self {
            child: Linear::load(w, &format!("{name}.W_child"), size, inner)?,
            parent: Linear::load(w, &format!("{name}.W_parent"), size, inner)?,
            u: w.take(&format!("{name}.U"), &[inner, inner])?,
            b_child: Linear::load(w, &format!("{name}.b_child"), inner, 1)?,
            b_parent: Linear::load(w, &format!("{name}.b_parent"), inner, 1)?,
            root: w.take(&format!("{name}.root_repr"), &[inner])?,
        })
    }

    /// A symbol can't be its own parent, so that score is minus infinity.
    pub fn apply(&self, h: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let mut parents: Vec<_> = h.iter().map(|x| self.parent.apply(x)).collect();
        parents.push(self.root.data.clone());
        let parent_bias: Vec<_> = parents.iter().map(|p| self.b_parent.apply(p)[0]).collect();
        h.iter()
            .enumerate()
            .map(|(i, x)| {
                let child = self.child.apply(x);
                let mut turned = vec![0.0; child.len()];
                for (r, c) in child.iter().enumerate() {
                    for (t, u) in turned.iter_mut().zip(self.u.row(r)) {
                        *t += c * u;
                    }
                }
                let own = self.b_child.apply(&child)[0];
                let score = |(j, p): (usize, &Vec<f32>)| {
                    if i == j {
                        f32::NEG_INFINITY
                    } else {
                        dot(&turned, p) + own + parent_bias[j]
                    }
                };
                parents.iter().enumerate().map(score).collect()
            })
            .collect()
    }
}
