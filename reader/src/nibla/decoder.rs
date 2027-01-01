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

use super::encoder::{rename_attention, rename_bend, waves, About};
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
        let _ = (w, about);
        Err("not written yet".into())
    }

    /// Prepares the encoder's frames for looking at.
    pub fn ink(&self, frames: &[Vec<f32>]) -> Ink {
        let _ = frames;
        Ink(Vec::new())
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
        let _ = (token, written, ink, &mut see);
        Err("not written yet".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nibla::samples::{answers, floats, tiny_or_named};
    use crate::nibla::LineReader;

    /// Rounding alone puts the real network up to 1.1e-4 away from PyTorch.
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
