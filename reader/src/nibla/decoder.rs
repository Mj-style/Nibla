//! The second half of Nibla's own reader: it writes LaTeX one token at a time, while looking
//! at what the encoder made of the ink. `beam.rs` chooses which tokens to write.
//!
//! For every new token, each layer
//!
//! 1. looks back at the tokens written so far,
//! 2. looks at the ink (cross-attention),
//! 3. and thinks about what it saw (two linear layers with a bend).
//!
//! What a layer needs to know about earlier tokens never changes, so it is kept and used
//! again. That is the cache. Without it, every token would cost as much as all before it.
//!
//! The original is a PyTorch program. `tests/decoder_answers.py` runs it, to compare with.

use std::rc::Rc;

use super::encoder::{rename_attention, rename_bend, waves, About, Sizes};
use crate::mathnote::nn::{Attention, LayerNorm, Linear, Mlp, Seen};
use crate::mathnote::weights::{Tensor, Weights};

/// What the ink shows to each layer: a list per layer, with one item per frame. It is the
/// same for every token, so it is worked out once per line.
pub struct Ink(Vec<Vec<Seen>>);

/// The cache: for each token written so far, what it shows to each layer. Candidates that
/// begin with the same tokens share them, so copying this list copies no numbers.
pub type Written = Vec<Rc<Vec<Seen>>>;

pub struct Decoder {
    /// One row of numbers per token, which stand for that token.
    embed: Tensor,
    layers: Vec<Layer>,
    norm: LayerNorm,
    out: Linear,
    width: usize,
}

struct Layer {
    norm1: LayerNorm,
    itself: Attention,
    norm2: LayerNorm,
    look: Attention,
    norm3: LayerNorm,
    bend: Mlp,
}

impl Decoder {
    pub fn from_weights(w: &mut Weights, about: &About) -> Result<Self, String> {
        let Sizes { width, heads, decoder_layers, inner, .. } = about.sizes;
        let tokens = about.names.len();
        let embed = w.take("embed.weight", &[tokens, width])?;
        let mut layers = Vec::new();
        for number in 0..decoder_layers {
            layers.push(Layer::load(w, &format!("layers.{number}"), width, heads, inner)?);
        }
        let norm = LayerNorm::load(w, "norm", width)?;
        let out = Linear::load(w, "out", width, tokens)?;
        Ok(Self { embed, layers, norm, out, width })
    }

    /// Prepares the encoder's frames for looking at.
    pub fn ink(&self, frames: &[Vec<f32>]) -> Ink {
        let mut ink = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            let mut seen = Vec::with_capacity(frames.len());
            for frame in frames {
                seen.push(layer.look.show(frame));
            }
            ink.push(seen);
        }
        Ink(ink)
    }

    /// Takes the newest token and everything written before it. Gives a score for every token
    /// that could come next, and the cache with the newest token in it.
    pub fn next(&self, token: usize, written: &Written, ink: &Ink) -> Result<(Vec<f32>, Written), String> {
        self.watched(token, written, ink, |_, _| {})
    }

    /// Does the work, and shows what each layer answers, so that tests can compare them.
    fn watched(
        &self,
        token: usize,
        written: &Written,
        ink: &Ink,
        mut see: impl FnMut(&str, &[f32]),
    ) -> Result<(Vec<f32>, Written), String> {
        // The network was trained with the token's numbers scaled up, so that the waves, which
        // say how many tokens came before it, don't drown them.
        let scale = (self.width as f64).sqrt() as f32;
        let place = waves(written.len() as f32, self.width, 10000.0);
        let mut x = Vec::with_capacity(self.width);
        for (value, wave) in self.embed.row(token).iter().zip(place) {
            x.push(value * scale + wave);
        }
        see("start", &x);

        let mut shown = Vec::with_capacity(self.layers.len());
        for (number, layer) in self.layers.iter().enumerate() {
            let asked = layer.norm1.apply(&x);
            let own = layer.itself.show(&asked);
            // A token looks at the earlier ones and at itself.
            let mut seen = Vec::with_capacity(written.len() + 1);
            for earlier in written {
                seen.push(&earlier[number]);
            }
            seen.push(&own);
            add(&mut x, layer.itself.look(&asked, &seen, |_, _| 0.0));
            let found = layer.look.look(&layer.norm2.apply(&x), &ink.0[number], |_, _| 0.0);
            add(&mut x, found);
            let thought = layer.bend.apply(&layer.norm3.apply(&x));
            add(&mut x, thought);
            shown.push(own);
            see(&format!("layer{number}"), &x);
        }
        let x = self.norm.apply(&x);
        see("norm", &x);
        let scores = self.out.apply(&x);
        see("out", &scores);

        for score in &scores {
            if !score.is_finite() {
                return Err("the network's answer isn't a number".into());
            }
        }
        let mut longer = written.clone();
        longer.push(Rc::new(shown));
        Ok((scores, longer))
    }
}

impl Layer {
    fn load(w: &mut Weights, name: &str, width: usize, heads: usize, inner: usize) -> Result<Self, String> {
        let itself = format!("{name}.itself");
        let look = format!("{name}.look");
        rename_attention(w, &itself, &itself, width)?;
        rename_attention(w, &look, &look, width)?;
        rename_bend(w, name, width, inner)?;
        Ok(Self {
            norm1: LayerNorm::load(w, &format!("{name}.norm1"), width)?,
            itself: Attention::load(w, &itself, width, heads)?,
            norm2: LayerNorm::load(w, &format!("{name}.norm2"), width)?,
            look: Attention::load(w, &look, width, heads)?,
            norm3: LayerNorm::load(w, &format!("{name}.norm3"), width)?,
            bend: Mlp::load(w, &format!("{name}.ff"), width, inner, width)?,
        })
    }
}

fn add(x: &mut [f32], change: Vec<f32>) {
    for (value, more) in x.iter_mut().zip(change) {
        *value += more;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nibla::samples::{answers, floats, tiny_or_named};
    use crate::nibla::LineReader;

    /// Rounding alone puts the real network up to 2.8e-4 away from PyTorch. That is after its
    /// last layer, where the numbers are large. After the last norm it is 1e-5.
    const CLOSE: f32 = 5e-4;

    #[test]
    fn every_layer_gives_the_same_numbers_as_pytorch() {
        let reader = LineReader::load(&tiny_or_named()).unwrap();
        let mut names = vec!["start".to_string()];
        for number in 0..reader.decoder.layers.len() {
            names.push(format!("layer{number}"));
        }
        names.push("norm".into());
        names.push("out".into());
        let mut worst = vec![0.0_f32; names.len()];
        let mut lines = 0;
        let mut tokens = 0;
        for answer in answers() {
            let Some(layers) = answer.layers else {
                continue;
            };
            let encoded = reader.encoder.encode(&answer.line).unwrap();
            let ink = reader.decoder.ink(&encoded.frames);
            // PyTorch got all the tokens at once, and we get them one by one. So this also
            // checks that the cache holds what it should.
            let mut given = vec![1];
            given.extend(&answer.candidates[0].numbers);
            let mut written = Written::new();
            for (row, token) in given.into_iter().enumerate() {
                let mut seen = Vec::new();
                let (_, longer) = reader
                    .decoder
                    .watched(token, &written, &ink, |name, ours| {
                        let at = seen.len();
                        assert_eq!(name, names[at]);
                        seen.push(name.to_string());
                        let theirs = floats(&layers[name][row]);
                        assert_eq!(ours.len(), theirs.len());
                        for (a, b) in ours.iter().zip(theirs) {
                            worst[at] = worst[at].max((a - b).abs());
                        }
                    })
                    .unwrap();
                assert_eq!(seen, names);
                assert_eq!(longer.len(), written.len() + 1);
                written = longer;
                tokens += 1;
            }
            lines += 1;
        }
        println!("{lines} lines, {tokens} tokens");
        for (name, distance) in names.iter().zip(&worst) {
            println!("{name}: furthest {distance:e}");
        }
        assert!(lines >= 4);
        for (name, distance) in names.iter().zip(worst) {
            assert!(distance <= CLOSE, "{name} is {distance} away from PyTorch");
        }
    }

    #[test]
    fn refuses_scores_that_are_not_numbers() {
        let reader = LineReader::load(&tiny_or_named()).unwrap();
        let frame = vec![f32::MAX; reader.decoder.width];
        let ink = reader.decoder.ink(&[frame]);
        assert!(reader.decoder.next(1, &Written::new(), &ink).is_err());
    }
}
