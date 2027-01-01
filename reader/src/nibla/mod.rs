//! Nibla's own handwriting reader. It isn't finished: nothing turns scores into LaTeX yet.

pub mod encoder;
pub mod prepare;

// MathNote keeps these two private, so for now they are compiled a second time here. Once
// `mathnote/mod.rs` shares them, delete these lines and use `crate::mathnote::{nn, weights}`.
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../mathnote/nn.rs"]
mod nn;
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../mathnote/weights.rs"]
mod weights;
