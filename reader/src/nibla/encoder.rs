//! The first half of Nibla's own reader: points go in, and one list of numbers per frame
//! comes out. A frame is 4 points.
//!
//! 1. Two strided convolutions shorten the line by 4.
//! 2. Every frame is told where it is on the page, and its place in the order of drawing.
//! 3. In the layers, every frame looks at every other frame.
//! 4. The CTC head scores every token for every frame. It is a simple reader of its own.
//!
//! The original is a PyTorch program. `tests/encoder_answers.py` runs it, to compare with.

use serde::Deserialize;

use super::nn::{AttentionLayer, LayerNorm, Linear};
use super::prepare::{Prepared, FEATURES};
use super::weights::Weights;

/// How many points each output of a convolution sees.
const WINDOW: usize = 5;
/// A convolution moves this many places at a time.
const STRIDE: usize = 2;
/// Points per frame: two convolutions, one after the other.
const FRAME: usize = STRIDE * STRIDE;
/// The place on the page is given as 64 waves for x and 64 for y.
const PLACE_WAVES: usize = 64;
/// What `prepare` and the training pad to, and the longest line. Padding isn't harmless:
/// the convolutions mix some of it into the last frame, so another amount gives other answers.
const PADDING: usize = 32;
const MAX_POINTS: usize = 2048;

/// What the weights file says about the network.
#[derive(Deserialize)]
struct About {
    kind: String,
    sizes: Sizes,
    /// All the tokens the network can write. Their places are the numbers it uses for them.
    names: Vec<String>,
}

#[derive(Deserialize)]
struct Sizes {
    /// How many numbers describe one frame.
    width: usize,
    heads: usize,
    encoder_layers: usize,
    inner: usize,
}

/// What the encoder makes of a line. Both lists have one row per frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Encoded {
    /// What the second half of the reader looks at.
    pub frames: Vec<Vec<f32>>,
    /// A score for every token. They aren't chances yet.
    pub ctc: Vec<Vec<f32>>,
}

pub struct Encoder {
    conv1: Linear,
    conv2: Linear,
    place: Linear,
    layers: Vec<AttentionLayer>,
    norm: LayerNorm,
    ctc: Linear,
    width: usize,
}

impl Encoder {
    /// Loads the file that the exporter writes. Tables of the other half are left alone.
    pub fn load(file: &[u8]) -> Result<Self, String> {
        Self::from_weights(&mut Weights::parse(file)?)
    }

    fn from_weights(w: &mut Weights) -> Result<Self, String> {
        let about = w.metadata.get("nibla").ok_or("the weights don't say which network they are for")?;
        let about: About = serde_json::from_str(about).map_err(|e| format!("bad description of the network: {e}"))?;
        if about.kind != "lines" {
            return Err(format!("these weights read {}, not lines", about.kind));
        }
        let Sizes { width, heads, encoder_layers, inner } = about.sizes;
        let tokens = about.names.len();
        // Without this, sizes of 0 would divide by zero further on.
        if width == 0 || heads == 0 || encoder_layers == 0 || inner == 0 || tokens == 0 {
            return Err("the network has a size of 0".into());
        }
        if width % 2 != 0 || width % heads != 0 {
            return Err(format!("a width of {width} can't be split over {heads} heads and two kinds of waves"));
        }

        let half = width / 2;
        let conv1 = Linear::shaped(w, "encoder.conv1", &[half, FEATURES, WINDOW])?;
        let conv2 = Linear::shaped(w, "encoder.conv2", &[width, half, WINDOW])?;
        let place = Linear::load(w, "encoder.place", 2 * PLACE_WAVES, width)?;
        let mut layers = Vec::new();
        for number in 0..encoder_layers {
            layers.push(load_layer(w, &format!("encoder.layers.{number}"), width, heads, inner)?);
        }
        let norm = LayerNorm::load(w, "encoder.norm", width)?;
        let ctc = Linear::load(w, "ctc", width, tokens)?;
        Ok(Self { conv1, conv2, place, layers, norm, ctc, width })
    }

    /// Reads a line that `prepare` made.
    pub fn encode(&self, line: &Prepared) -> Result<Encoded, String> {
        self.watched(line, |_, _| {})
    }

    /// Does the work, and shows what each layer answers, so that tests can compare them.
    fn watched(&self, line: &Prepared, mut see: impl FnMut(&str, &[Vec<f32>])) -> Result<Encoded, String> {
        check(line)?;
        // The padding goes through the convolutions, as in training. After them, the frames
        // that are only padding are dropped: in training, no other frame looks at those.
        let count = line.points.div_ceil(FRAME);
        let short = strided(&self.conv1, &line.features, line.features.len() / STRIDE);
        see("conv1", &short);
        let mut frames = strided(&self.conv2, &short, count);
        see("conv2", &frames);

        for (number, frame) in frames.iter_mut().enumerate() {
            // A frame is where its first point is. Times 10, so small gaps can be told apart.
            let [x, y] = line.positions[number * FRAME];
            let mut spot = waves(x * 10.0, PLACE_WAVES, 1000.0);
            spot.extend(waves(y * 10.0, PLACE_WAVES, 1000.0));
            let spot = self.place.apply(&spot);
            let order = waves(number as f32, self.width, 10000.0);
            for (at, value) in frame.iter_mut().enumerate() {
                *value += spot[at] + order[at] * 0.5;
            }
        }
        see("start", &frames);

        for (number, layer) in self.layers.iter().enumerate() {
            layer.apply(&mut frames, |_, _, _| 0.0);
            see(&format!("layer{number}"), &frames);
        }
        for frame in &mut frames {
            *frame = self.norm.apply(frame);
        }
        see("norm", &frames);

        let mut ctc = Vec::with_capacity(count);
        for frame in &frames {
            ctc.push(self.ctc.apply(frame));
        }
        see("ctc", &ctc);

        // Ink that is absurdly far away can overflow on the way.
        for row in frames.iter().chain(&ctc) {
            for value in row {
                if !value.is_finite() {
                    return Err("the network's answer isn't a number".into());
                }
            }
        }
        Ok(Encoded { frames, ctc })
    }
}

/// MathNote's layer does the same sums as ours. Only the names of the tables differ.
fn load_layer(w: &mut Weights, name: &str, width: usize, heads: usize, inner: usize) -> Result<AttentionLayer, String> {
    let parts = [
        ("attention.query", "W_q", width, width),
        ("attention.key", "W_k", width, width),
        ("attention.value", "W_v", width, width),
        ("attention.out", "W_o", width, width),
        ("wide", "ff.0", width, inner),
        ("narrow", "ff.3", inner, width),
    ];
    for (ours, theirs, inputs, outputs) in parts {
        w.rename(&format!("{name}.{ours}.weight"), &format!("{name}.{theirs}.weight"), &[outputs, inputs])?;
        w.rename(&format!("{name}.{ours}.bias"), &format!("{name}.{theirs}.bias"), &[outputs])?;
    }
    AttentionLayer::load(w, name, width, heads, inner)
}

/// `prepare` always gives lines like this. Anything else would be read wrongly.
fn check(line: &Prepared) -> Result<(), String> {
    if line.points == 0 || line.points > MAX_POINTS {
        return Err(format!("a line has 1 to {MAX_POINTS} points, not {}", line.points));
    }
    let length = line.points.div_ceil(PADDING) * PADDING;
    if line.features.len() != length || line.positions.len() != length {
        return Err(format!("{} points must be padded to exactly {length}", line.points));
    }
    Ok(())
}

/// Slides a window over the rows, two at a time, and bends the answers with GELU. Past
/// both ends there are only zeros.
fn strided<Row: AsRef<[f32]>>(layer: &Linear, rows: &[Row], count: usize) -> Vec<Vec<f32>> {
    let channels = rows[0].as_ref().len();
    let mut answers = Vec::with_capacity(count);
    for number in 0..count {
        let mut seen = vec![0.0; channels * WINDOW];
        for place in 0..WINDOW {
            // The middle of the window is on row `number * STRIDE`.
            let Some(at) = (number * STRIDE + place).checked_sub(WINDOW / 2) else {
                continue;
            };
            if at >= rows.len() {
                continue;
            }
            for (channel, &value) in rows[at].as_ref().iter().enumerate() {
                seen[channel * WINDOW + place] = value;
            }
        }
        let mut answer = layer.apply(&seen);
        for value in &mut answer {
            *value = gelu(*value);
        }
        answers.push(answer);
    }
    answers
}

/// The exact GELU, as in `nn.rs`, which keeps its own private.
fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + libm::erff(x * std::f32::consts::FRAC_1_SQRT_2))
}

/// Turns a place into sines and then cosines, from fast waves to slow ones. All in 32 bits
/// and in this order, because the original rounds that way too.
fn waves(place: f32, width: usize, longest: f64) -> Vec<f32> {
    let half = width / 2;
    let slower = -libm::log(longest) as f32;
    let mut sines = Vec::with_capacity(width);
    let mut cosines = Vec::with_capacity(half);
    for number in 0..half {
        let angle = place * libm::expf(slower * number as f32 / half as f32);
        sines.push(libm::sinf(angle));
        cosines.push(libm::cosf(angle));
    }
    sines.extend(cosines);
    sines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nibla::prepare::prepare;

    /// A network with random numbers. Its answers come from PyTorch.
    const TINY: &[u8] = include_bytes!("../../tests/encoder_tiny.safetensors");
    const ANSWERS: &[u8] = include_bytes!("../../tests/encoder_answers.safetensors");
    const CLOSE: f32 = 1e-4;
    const LAYERS: [&str; 11] =
        ["conv1", "conv2", "start", "layer0", "layer1", "layer2", "layer3", "layer4", "layer5", "norm", "ctc"];

    fn file_or(variable: &str, usual: &[u8]) -> Vec<u8> {
        match std::env::var(variable) {
            Ok(path) => std::fs::read(path).expect("the variable names a file"),
            Err(_) => usual.to_vec(),
        }
    }

    fn pad(mut features: Vec<[f32; FEATURES]>, mut positions: Vec<[f32; 2]>) -> Prepared {
        let points = features.len();
        let length = points.div_ceil(32) * 32;
        features.resize(length, [0.0; FEATURES]);
        positions.resize(length, [0.0; 2]);
        Prepared { features, positions, points }
    }

    fn dots(count: usize) -> Prepared {
        let mut strokes = Vec::new();
        for place in 0..count {
            strokes.push(vec![(place as f64, 1.0)]);
        }
        prepare(&strokes).unwrap()
    }

    /// Line `number` of the answers: its points, and a row of every layer for some frames.
    fn take_any(w: &mut Weights, name: &str, width: usize, count: usize) -> Vec<Vec<f32>> {
        let table = w.take(name, &[count, width]).unwrap();
        let mut rows = Vec::new();
        for number in 0..count {
            rows.push(table.row(number).to_vec());
        }
        rows
    }

    /// Checks each layer against PyTorch. `ENCODER_WEIGHTS` and `ENCODER_ANSWERS` choose
    /// other files: see `tests/encoder_answers.py`.
    #[test]
    fn every_layer_gives_the_same_numbers_as_pytorch() {
        let weights = file_or("ENCODER_WEIGHTS", TINY);
        let encoder = Encoder::load(&weights).unwrap();
        let answers_file = file_or("ENCODER_ANSWERS", ANSWERS);
        let header_end = 8 + u64::from_le_bytes(answers_file[..8].try_into().unwrap()) as usize;
        let shapes: serde_json::Value = serde_json::from_slice(&answers_file[8..header_end]).unwrap();
        let size = |name: &str, side: usize| shapes[name]["shape"][side].as_u64().unwrap() as usize;
        let mut answers = Weights::parse(&answers_file).unwrap();

        let mut lengths = Vec::new();
        let mut worst = [0.0_f32; LAYERS.len()];
        while !shapes[format!("{}/rows", lengths.len())].is_null() {
            let case = lengths.len();
            let points = size(&format!("{case}/features"), 0);
            let mut features = Vec::new();
            for row in take_any(&mut answers, &format!("{case}/features"), FEATURES, points) {
                features.push(row.try_into().unwrap());
            }
            let mut positions = Vec::new();
            for row in take_any(&mut answers, &format!("{case}/positions"), 2, points) {
                positions.push(row.try_into().unwrap());
            }
            let count = size(&format!("{case}/rows"), 0);
            let rows = answers.take(&format!("{case}/rows"), &[count]).unwrap().data;
            assert!(count > 0);

            let mut seen = Vec::new();
            let encoded = encoder
                .watched(&pad(features, positions), |name, ours| {
                    let at = seen.len();
                    assert_eq!(name, LAYERS[at]);
                    seen.push(name.to_string());
                    let table = format!("{case}/{name}");
                    let theirs = take_any(&mut answers, &table, size(&table, 1), count);
                    for (row, theirs) in rows.iter().zip(theirs) {
                        let mut row = *row as usize;
                        if name == "conv1" {
                            row *= 2;
                        }
                        assert_eq!(ours[row].len(), theirs.len());
                        for (a, b) in ours[row].iter().zip(&theirs) {
                            assert!(a.is_finite() && b.is_finite());
                            worst[at] = worst[at].max((a - b).abs());
                        }
                    }
                })
                .unwrap();
            assert_eq!(seen, LAYERS);
            assert_eq!(encoded.frames.len(), points.div_ceil(4));
            assert_eq!(encoded.ctc.len(), points.div_ceil(4));
            lengths.push(points);
        }
        println!("{} lines of {lengths:?} points", lengths.len());
        for (name, distance) in LAYERS.iter().zip(worst) {
            println!("{name}: furthest {distance:e}");
        }
        assert!(lengths.len() >= 10);
        for (name, distance) in LAYERS.iter().zip(worst) {
            assert!(distance <= CLOSE, "{name} is {distance} away from PyTorch");
        }
    }

    #[test]
    fn reads_the_shortest_and_the_longest_line_that_prepare_makes() {
        let encoder = Encoder::load(TINY).unwrap();
        for (points, frames) in [(1, 1), (4, 1), (5, 2), (32, 8), (33, 9), (2048, 512)] {
            let encoded = encoder.encode(&dots(points)).unwrap();
            assert_eq!(encoded.frames.len(), frames);
            assert_eq!(encoded.ctc.len(), frames);
            assert_eq!(encoded.frames[0].len(), 16);
            assert_eq!(encoded.ctc[0].len(), 7);
        }
    }

    #[test]
    fn refuses_a_line_that_is_not_padded_as_in_training() {
        let encoder = Encoder::load(TINY).unwrap();
        for points in [1, 31, 32, 33] {
            let good = dots(points);
            assert!(encoder.encode(&good).is_ok());
            for length in [0, points - 1, good.features.len() - 1, good.features.len() + 32] {
                let mut bad = good.clone();
                bad.features.resize(length, [0.0; FEATURES]);
                assert!(encoder.encode(&bad).is_err());
                bad.positions.resize(length, [0.0; 2]);
                assert!(encoder.encode(&bad).is_err());
            }
        }
        for points in [0, 2049, usize::MAX] {
            let mut bad = dots(32);
            bad.points = points;
            assert!(encoder.encode(&bad).is_err());
        }
        assert!(encoder.encode(&Prepared { features: vec![], positions: vec![], points: 0 }).is_err());
        assert!(encoder.encode(&pad(vec![[0.0; FEATURES]; 2049], vec![[0.0; 2]; 2049])).is_err());
    }

    #[test]
    fn refuses_ink_too_far_away_to_calculate_with() {
        let encoder = Encoder::load(TINY).unwrap();
        let mut line = dots(4);
        line.positions[0][0] = f32::MAX;
        assert!(encoder.encode(&line).is_err());
    }

    /// The tiny file with its header changed. Its numbers stay the same.
    fn with_header(change: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let end = 8 + u64::from_le_bytes(TINY[..8].try_into().unwrap()) as usize;
        let mut header = serde_json::from_slice(&TINY[8..end]).unwrap();
        change(&mut header);
        let header = header.to_string();
        let mut file = (header.len() as u64).to_le_bytes().to_vec();
        file.extend_from_slice(header.as_bytes());
        file.extend_from_slice(&TINY[end..]);
        file
    }

    fn table_names() -> Vec<String> {
        let mut names = Vec::new();
        with_header(|header| {
            for name in header.as_object().unwrap().keys() {
                if name != "__metadata__" {
                    names.push(name.clone());
                }
            }
        });
        names
    }

    #[test]
    fn refuses_a_file_that_is_cut_off_anywhere() {
        assert!(Encoder::load(TINY).is_ok());
        for length in 0..TINY.len() {
            assert!(Encoder::load(&TINY[..length]).is_err(), "cut off at {length}");
        }
    }

    #[test]
    fn refuses_a_missing_table_or_one_of_the_wrong_shape() {
        let names = table_names();
        // 2 convolutions, the place, 6 layers of 8 parts, the last norm and the CTC head,
        // each with weights and biases.
        assert_eq!(names.len(), 2 * (2 + 1 + 6 * 8 + 1 + 1));
        for name in names {
            let file = with_header(|header| {
                header.as_object_mut().unwrap().remove(&name);
            });
            let problem = Encoder::load(&file).err().unwrap();
            assert!(problem.contains(&name), "{name}: {problem}");

            // As many numbers, but in another shape.
            let file = with_header(|header| {
                let shape = header[&name]["shape"].as_array_mut().unwrap();
                shape.push(1.into());
            });
            let problem = Encoder::load(&file).err().unwrap();
            assert!(problem.contains(&name) && problem.contains("expected"), "{name}: {problem}");
        }
    }

    #[test]
    fn refuses_a_description_that_does_not_fit() {
        let describe = |key: &str, value: serde_json::Value| {
            with_header(|header| {
                let text = header["__metadata__"]["nibla"].as_str().unwrap();
                let mut about: serde_json::Value = serde_json::from_str(text).unwrap();
                if key == "kind" || key == "names" {
                    about[key] = value;
                } else {
                    about["sizes"][key] = value;
                }
                header["__metadata__"]["nibla"] = about.to_string().into();
            })
        };
        for key in ["width", "heads", "encoder_layers", "inner"] {
            for value in [0.into(), (-1).into(), u64::MAX.into(), 7.into(), "16".into(), serde_json::Value::Null] {
                assert!(Encoder::load(&describe(key, value)).is_err(), "{key}");
            }
        }
        assert!(Encoder::load(&describe("heads", 4.into())).is_ok());
        assert!(Encoder::load(&describe("heads", 32.into())).is_err());
        assert!(Encoder::load(&describe("kind", "symbols".into())).is_err());
        assert!(Encoder::load(&describe("names", serde_json::json!([]))).is_err());
        assert!(Encoder::load(&describe("names", serde_json::json!(["a"]))).is_err());
        let silent = with_header(|header| {
            header.as_object_mut().unwrap().remove("__metadata__");
        });
        assert!(Encoder::load(&silent).is_err());
    }
}
