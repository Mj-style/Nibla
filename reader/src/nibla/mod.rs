//! Nibla's own handwriting reader. It isn't finished: the app can't use it yet, and nothing
//! links its symbols to the strokes they came from.

mod beam;
mod decoder;
mod encoder;
pub mod prepare;

use beam::Candidate;
use decoder::{Decoder, Written};
use encoder::{About, Encoder};
use prepare::Prepared;

use crate::mathnote::weights::Weights;

/// Reads one line of ink.
pub struct LineReader {
    encoder: Encoder,
    decoder: Decoder,
    /// All the tokens the network can write. Their places are the numbers it uses for them.
    names: Vec<String>,
}

/// Something the line may say.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub latex: String,
    /// The pieces of the LaTeX.
    pub tokens: Vec<String>,
    /// How likely the network finds each token, and then that the line ends there. These
    /// aren't promises: nobody has compared them with how often it is right.
    pub chances: Vec<f64>,
    /// Higher is better, and 0 is the best there is.
    pub score: f64,
}

impl LineReader {
    /// Loads the file that the exporter writes.
    pub fn load(file: &[u8]) -> Result<Self, String> {
        let mut weights = Weights::parse(file)?;
        let about = About::read(&weights)?;
        let encoder = Encoder::from_weights(&mut weights, &about)?;
        let decoder = Decoder::from_weights(&mut weights, &about)?;
        Ok(Self { encoder, decoder, names: about.names })
    }

    /// Reads a line that `prepare` made. The first choice is the answer, and the others are
    /// its next best ideas. The list is empty if the line can't be read.
    pub fn read(&self, line: &Prepared) -> Result<Vec<Choice>, String> {
        Ok(choices(self.candidates(line)?, &self.names))
    }

    /// Everything the network came up with, sensible or not.
    fn candidates(&self, line: &Prepared) -> Result<Vec<Candidate>, String> {
        let encoded = self.encoder.encode(line)?;
        let ink = self.decoder.ink(&encoded.frames);
        let found = beam::search(Written::new(), |token, written| self.decoder.next(token, written, &ink))?;
        Ok(beam::rank(found, &encoded.ctc))
    }
}

/// Keeps only what can be shown. If the best candidate is cut off, empty or broken, the next
/// one isn't taken instead: the network was confused, and a wrong reading is worse than none.
fn choices(candidates: Vec<Candidate>, names: &[String]) -> Vec<Choice> {
    let mut choices = Vec::new();
    for (place, candidate) in candidates.into_iter().enumerate() {
        let mut tokens = Vec::with_capacity(candidate.numbers.len());
        for number in &candidate.numbers {
            tokens.push(names[*number].clone());
        }
        if candidate.ended && !tokens.is_empty() && is_whole(&tokens) {
            choices.push(Choice { latex: join(&tokens), tokens, chances: candidate.chances, score: candidate.score });
        } else if place == 0 {
            return Vec::new();
        }
    }
    choices
}

/// Joins tokens into LaTeX. A space is needed only where a command such as `\pi` would run
/// into the letter after it. A bare % would hide the rest of the line, so it gets a backslash.
fn join(tokens: &[String]) -> String {
    let mut text = String::new();
    let mut after_command = false;
    for token in tokens {
        if after_command && token.starts_with(char::is_alphabetic) {
            text.push(' ');
        }
        if token == "%" {
            text.push('\\');
        }
        text.push_str(token);
        after_command = token.len() > 1 && token.starts_with('\\') && token.ends_with(char::is_alphabetic);
    }
    text
}

/// Something that was opened and must be closed again.
enum Open {
    /// The line itself, which ends with the last token.
    Line,
    /// Braces.
    Group,
    /// The braces after `\text`, with only letters in them.
    Text,
    /// The braces after `\begin{array}`, with a letter for each column.
    Columns { count: usize },
    /// The brackets of `\sqrt`.
    Root,
    /// A matrix, or something else with rows.
    Table { end: String, columns: usize, most: usize },
}

/// Where we are in the LaTeX: inside what, and what may come next.
struct Level {
    open: Open,
    /// What the braces that must come now are for, last one first.
    wanted: Vec<Open>,
    /// Whether brackets may come before those braces.
    root: bool,
    /// What the last symbol already has: something above it, primes, something below it.
    above: bool,
    primes: bool,
    below: bool,
    previous: String,
}

impl Level {
    fn new(open: Open) -> Self {
        Self {
            open,
            wanted: Vec::new(),
            root: false,
            above: false,
            primes: false,
            below: false,
            previous: String::new(),
        }
    }

    /// A new symbol has nothing above or below it yet.
    fn forget(&mut self) {
        self.above = false;
        self.primes = false;
        self.below = false;
    }
}

/// Whether the tokens are LaTeX that can be shown: everything that opens also closes, in the
/// right order, and every command has what it needs. It keeps its own list of what is open,
/// so very deep LaTeX can't use up the program's room.
fn is_whole(tokens: &[String]) -> bool {
    let mut above = Vec::new();
    let mut level = Level::new(Open::Line);
    for token in tokens {
        // Of these, `<unk>` is a symbol that the network has no token for.
        if token.len() > 1 && token.starts_with('<') {
            return false;
        }
        // These two are not LaTeX, so they have their own rules.
        match &mut level.open {
            Open::Text if token != "}" => {
                if token.len() > 1 || "{^_&".contains(token.as_str()) {
                    return false;
                }
                continue;
            }
            Open::Columns { count } if token != "}" => {
                match token.as_str() {
                    "c" | "l" | "r" => *count += 1,
                    "|" => {}
                    _ => return false,
                }
                continue;
            }
            _ => {}
        }

        let previous = std::mem::replace(&mut level.previous, token.clone());
        if !level.wanted.is_empty() {
            let inside = if token == "{" {
                level.root = false;
                level.wanted.pop().expect("something is wanted")
            } else if token == "[" && level.root {
                level.root = false;
                Open::Root
            } else {
                return false;
            };
            above.push(std::mem::replace(&mut level, Level::new(inside)));
            continue;
        }

        match token.as_str() {
            "{" => {
                level.forget();
                above.push(std::mem::replace(&mut level, Level::new(Open::Group)));
            }
            "}" => {
                let Some(outer) = above.pop() else {
                    return false;
                };
                let inner = std::mem::replace(&mut level, outer);
                match inner.open {
                    Open::Group | Open::Text => {}
                    Open::Columns { count } if count > 0 => {
                        let Open::Table { most, .. } = &mut level.open else {
                            return false;
                        };
                        *most = count;
                    }
                    _ => return false,
                }
            }
            "]" if matches!(level.open, Open::Root) => {
                let Some(outer) = above.pop() else {
                    return false;
                };
                level = outer;
            }
            "^" => {
                if level.above {
                    return false;
                }
                level.above = true;
                level.wanted.push(Open::Group);
            }
            "_" => {
                if level.below {
                    return false;
                }
                level.below = true;
                level.wanted.push(Open::Group);
            }
            "'" => {
                // Primes stand above a symbol too, and they must come together.
                if level.above || (level.primes && previous != "'") {
                    return false;
                }
                level.primes = true;
            }
            "&" => {
                let Open::Table { columns, most, .. } = &mut level.open else {
                    return false;
                };
                *columns += 1;
                if *columns > *most {
                    return false;
                }
                level.forget();
            }
            "\\\\" => {
                let Open::Table { columns, .. } = &mut level.open else {
                    return false;
                };
                *columns = 1;
                level.forget();
            }
            // After a new row, LaTeX takes brackets for the space between the rows.
            "[" if previous == "\\\\" => return false,
            "\\frac" => {
                level.forget();
                level.wanted = vec![Open::Group, Open::Group];
            }
            "\\sqrt" => {
                level.forget();
                level.wanted.push(Open::Group);
                level.root = true;
            }
            "\\text" => {
                level.forget();
                level.wanted.push(Open::Text);
            }
            "\\vec" | "\\hat" | "\\overline" | "\\underline" | "\\dot" | "\\ddot" | "\\tilde" => {
                level.forget();
                level.wanted.push(Open::Group);
            }
            other => {
                if let Some(name) = other.strip_prefix("\\begin") {
                    level.forget();
                    let most = match name {
                        "{cases}" => 2,
                        // LaTeX's own limit for a matrix.
                        _ => 10,
                    };
                    let mut table = Level::new(Open::Table { end: format!("\\end{name}"), columns: 1, most });
                    if name == "{array}" {
                        table.wanted.push(Open::Columns { count: 0 });
                    }
                    above.push(std::mem::replace(&mut level, table));
                } else if other.starts_with("\\end") {
                    match &level.open {
                        Open::Table { end, .. } if end == other => {}
                        _ => return false,
                    }
                    let Some(outer) = above.pop() else {
                        return false;
                    };
                    level = outer;
                } else {
                    level.forget();
                }
            }
        }
    }
    above.is_empty() && level.wanted.is_empty()
}

/// What the tests of both halves share.
#[cfg(test)]
mod samples {
    use serde_json::Value;

    use super::beam::Candidate;
    use super::prepare::{prepare, Prepared};

    /// A whole network with random numbers. Its answers come from PyTorch.
    pub const TINY: &[u8] = include_bytes!("../../tests/decoder_tiny.safetensors");
    const ANSWERS: &[u8] = include_bytes!("../../tests/decoder_answers.json");

    /// How PyTorch read one line.
    pub struct Answer {
        pub line: Prepared,
        /// What to put in place of the network's own liking for the end, if anything.
        pub end_bias: Option<f32>,
        pub candidates: Vec<Candidate>,
        pub layers: Option<Value>,
    }

    pub fn file_or(variable: &str, usual: &[u8]) -> Vec<u8> {
        match std::env::var(variable) {
            Ok(path) => std::fs::read(path).expect("the variable names a file"),
            Err(_) => usual.to_vec(),
        }
    }

    /// `DECODER_WEIGHTS` and `DECODER_ANSWERS` choose other files: see
    /// `tests/decoder_answers.py`.
    pub fn tiny_or_named() -> Vec<u8> {
        file_or("DECODER_WEIGHTS", TINY)
    }

    pub fn floats(list: &Value) -> Vec<f32> {
        let mut numbers = Vec::new();
        for number in list.as_array().unwrap() {
            numbers.push(number.as_f64().unwrap() as f32);
        }
        numbers
    }

    pub fn answers() -> Vec<Answer> {
        let file: Value = serde_json::from_slice(&file_or("DECODER_ANSWERS", ANSWERS)).unwrap();
        let mut answers = Vec::new();
        for answer in file.as_array().unwrap() {
            let strokes: Vec<Vec<(f64, f64)>> = serde_json::from_value(answer["strokes"].clone()).unwrap();
            let mut candidates = Vec::new();
            for candidate in answer["candidates"].as_array().unwrap() {
                let numbers: Vec<usize> = serde_json::from_value(candidate["numbers"].clone()).unwrap();
                let chances: Vec<f64> = serde_json::from_value(candidate["chances"].clone()).unwrap();
                // The original doesn't say so, but only finished ones have a chance for the end.
                let ended = chances.len() > numbers.len();
                candidates.push(Candidate { numbers, chances, score: candidate["score"].as_f64().unwrap(), ended });
            }
            answers.push(Answer {
                line: prepare(&strokes).unwrap(),
                end_bias: answer["end_bias"].as_f64().map(|bias| bias as f32),
                candidates,
                layers: answer.get("layers").cloned(),
            });
        }
        answers
    }

    /// A weights file with its header changed. Its numbers stay the same.
    pub fn with_header(file: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let end = 8 + u64::from_le_bytes(file[..8].try_into().unwrap()) as usize;
        let mut header = serde_json::from_slice(&file[8..end]).unwrap();
        change(&mut header);
        let header = header.to_string();
        let mut changed = (header.len() as u64).to_le_bytes().to_vec();
        changed.extend_from_slice(header.as_bytes());
        changed.extend_from_slice(&file[end..]);
        changed
    }

    pub fn table_names(file: &[u8]) -> Vec<String> {
        let mut names = Vec::new();
        with_header(file, |header| {
            for name in header.as_object().unwrap().keys() {
                if name != "__metadata__" {
                    names.push(name.clone());
                }
            }
        });
        names
    }

    /// Changes one entry of what the file says about its network.
    pub fn describe(file: &[u8], key: &str, value: Value) -> Vec<u8> {
        with_header(file, |header| {
            let text = header["__metadata__"]["nibla"].as_str().unwrap();
            let mut about: Value = serde_json::from_str(text).unwrap();
            if key == "kind" || key == "names" {
                about[key] = value;
            } else {
                about["sizes"][key] = value;
            }
            header["__metadata__"]["nibla"] = about.to_string().into();
        })
    }
}

#[cfg(test)]
mod tests {
    use super::samples::{answers, describe, table_names, tiny_or_named, with_header, TINY};
    use super::*;

    /// At most this many lines of every 1,000 may get another answer than in PyTorch.
    const MOST_OTHERS: usize = 2;

    /// The tiny file with another bias for one token, as a 16-bit number.
    fn with_bias(token: usize, bits: u16) -> Vec<u8> {
        let mut file = TINY.to_vec();
        let end = 8 + u64::from_le_bytes(TINY[..8].try_into().unwrap()) as usize;
        let header: serde_json::Value = serde_json::from_slice(&TINY[8..end]).unwrap();
        let begin = header["out.bias"]["data_offsets"][0].as_u64().unwrap() as usize;
        let at = end + begin + token * 2;
        file[at..at + 2].copy_from_slice(&bits.to_le_bytes());
        file
    }

    #[test]
    fn reads_lines_the_same_as_pytorch() {
        let usual = LineReader::load(&tiny_or_named()).unwrap();
        let eager = LineReader::load(&with_bias(beam::END, 0x63D0)).unwrap(); // 1000
        let endless = LineReader::load(&with_bias(beam::END, 0xE3D0)).unwrap(); // -1000
        let mut lines = 0;
        let mut others = 0;
        let mut same_lists = 0;
        let mut furthest = 0.0_f64;
        let mut empty = 0;
        let mut cut_off = 0;
        let mut broken = 0;
        for (number, answer) in answers().into_iter().enumerate() {
            let reader = match answer.end_bias {
                None => &usual,
                Some(1000.0) => &eager,
                Some(-1000.0) => &endless,
                Some(other) => panic!("no network has a bias of {other}"),
            };
            let ours = reader.candidates(&answer.line).unwrap();
            let theirs = answer.candidates;
            lines += 1;
            if ours[0].numbers.is_empty() {
                empty += 1;
            }
            if !ours[0].ended {
                cut_off += 1;
            }
            if ours[0].ended && !ours[0].numbers.is_empty() && choices(ours.clone(), &reader.names).is_empty() {
                broken += 1;
                let mut tokens = Vec::new();
                for number in &ours[0].numbers {
                    tokens.push(reader.names[*number].clone());
                }
                println!("line {number} isn't whole LaTeX: {}", tokens.join(" "));
            }
            if ours[0].numbers != theirs[0].numbers {
                others += 1;
                println!("line {number} differs.\n  ours: {ours:?}\n  theirs: {theirs:?}");
                continue;
            }
            assert_eq!(ours[0].ended, theirs[0].ended);
            furthest = furthest.max((ours[0].score - theirs[0].score).abs());
            assert_eq!(ours[0].chances.len(), theirs[0].chances.len());
            for (a, b) in ours[0].chances.iter().zip(&theirs[0].chances) {
                assert!((a - b).abs() < 1e-3, "line {number}: a chance of {a}, not {b}");
            }
            let mut all_same = ours.len() == theirs.len();
            for (a, b) in ours.iter().zip(&theirs) {
                if a.numbers != b.numbers {
                    all_same = false;
                }
            }
            if all_same {
                same_lists += 1;
            }
        }
        println!("{lines} lines, {others} with another answer, {same_lists} with the same five candidates");
        println!("{empty} empty, {cut_off} cut off, {broken} broken, scores at most {furthest:e} apart");
        assert!(lines >= 16);
        assert!(others * 1000 <= MOST_OTHERS * lines);
        assert!(furthest < 1e-2);
    }

    #[test]
    fn nothing_is_read_if_the_network_never_stops_or_stops_at_once() {
        let line = answers().remove(0).line;
        for bits in [0x63D0, 0xE3D0] {
            let reader = LineReader::load(&with_bias(beam::END, bits)).unwrap();
            assert!(!reader.candidates(&line).unwrap().is_empty());
            assert_eq!(reader.read(&line).unwrap(), []);
        }
    }

    #[test]
    fn never_writes_the_pad_or_start_token_even_if_the_network_wants_to() {
        for token in [beam::PAD, beam::START] {
            let reader = LineReader::load(&with_bias(token, 0x5240)).unwrap(); // 50
            for answer in answers() {
                let found = reader.candidates(&answer.line).unwrap();
                assert!(!found.is_empty());
                for candidate in found {
                    assert!(!candidate.numbers.contains(&beam::PAD));
                    assert!(!candidate.numbers.contains(&beam::START));
                    assert!(!candidate.numbers.contains(&beam::END));
                }
            }
        }
    }

    #[test]
    fn gives_the_latex_of_a_sensible_reading() {
        // This tiny network happens to read a few scribbles as proper LaTeX.
        let reader = LineReader::load(TINY).unwrap();
        let mut read = 0;
        for answer in answers() {
            if answer.end_bias.is_some() {
                continue;
            }
            let found = reader.read(&answer.line).unwrap();
            if let Some(first) = found.first() {
                read += 1;
                assert_eq!(first.latex, join(&first.tokens));
                assert_eq!(first.chances.len(), first.tokens.len() + 1);
                let mut numbers = Vec::new();
                for token in &first.tokens {
                    numbers.push(reader.names.iter().position(|name| name == token).unwrap());
                }
                assert_eq!(numbers, answer.candidates[0].numbers);
            }
        }
        assert!(read > 0);
    }

    fn split(text: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        for token in text.split_whitespace() {
            tokens.push(token.to_string());
        }
        tokens
    }

    #[test]
    fn joins_tokens_as_the_original_does() {
        for (tokens, latex) in [
            ("", ""),
            (r"\pi r ^ { 2 }", r"\pi r^{2}"),
            (r"2 \pi + 1", r"2\pi+1"),
            (r"\frac { a } { b }", r"\frac{a}{b}"),
            (r"\alpha \beta x", r"\alpha\beta x"),
            (r"5 % x", r"5\%x"),
            (r"\{ x \}", r"\{x\}"),
            (r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}", r"\begin{pmatrix}a&b\\c&d\end{pmatrix}"),
        ] {
            assert_eq!(join(&split(tokens)), latex);
        }
    }

    #[test]
    fn accepts_whole_latex() {
        for tokens in [
            "x = 1",
            r"\frac { 1 } { \frac { 2 } { 3 } } + 1",
            r"\sqrt { x } + \sqrt [ 3 ] { x }",
            r"\sqrt [ { ] } ] { x }",
            "x _ { 1 } ^ { 2 } + y ^ { 2 } _ { 1 }",
            "y ' ' _ { 1 } ^ { 2 }",
            r"\vec { x } ' = 0",
            "{ x } ^ { 2 } { y } ^ { 2 }",
            "[ 0 , 1 )",
            "x ] ] (",
            r"\{ x | x < 1 \}",
            r"\begin{pmatrix} a & b \\ c & d \end{pmatrix} ^ { 2 }",
            r"\begin{array} { c c | c } 1 & 2 & 3 \\ \frac { 1 } { 2 } & 5 & 6 \end{array}",
            r"\begin{cases} x ^ { 2 } & \text { i f } x > 0 \\ 0 \end{cases}",
            r"\begin{pmatrix} \begin{pmatrix} 1 & 2 \end{pmatrix} \\ x \end{pmatrix}",
            r"\sum _ { n = 1 } ^ { \infty } \hat { n }",
        ] {
            assert!(is_whole(&split(tokens)), "{tokens}");
        }
    }

    #[test]
    fn refuses_broken_latex() {
        for tokens in [
            "{",
            "}",
            "x }",
            "( x } + { 1 )",
            r"\frac { 1 }",
            r"\frac { 1 } 2",
            r"\frac { 1 } + { 2 }",
            r"{ \frac { 1 } } { 2 }",
            r"\sqrt",
            r"\sqrt x",
            r"\sqrt [ 3 { x }",
            r"\sqrt [ 3 ]",
            r"\sqrt [ 3 ] [ 3 ] { x }",
            r"\frac [ 3 ] { x } { y }",
            r"\vec",
            r"\hat }",
            "x ^",
            "x ^ 2",
            "x ^ ^ { 2 }",
            "x ^ { 2 } ^ { 3 }",
            "x _ { 1 } ^ { 2 } _ { 3 }",
            "x ^ { 2 } '",
            "x & y",
            r"x \\ y",
            r"\begin{pmatrix} 1 & { 2 & 3 } \end{pmatrix}",
            r"\begin{pmatrix} 1",
            r"1 \end{pmatrix}",
            r"\begin{pmatrix} 1 \end{bmatrix}",
            r"\begin{pmatrix} { 1 \end{pmatrix} }",
            r"\begin{pmatrix} 1 \\ [ 2 ] \end{pmatrix}",
            r"\begin{array} 1 & 2 \end{array}",
            r"\begin{array} { x } 1 \end{array}",
            r"\begin{array} { c",
            r"\begin{array} { | } 1 \end{array}",
            r"\begin{array} { c c } 1 & 2 \\ 1 & 2 & 3 \end{array}",
            r"\begin{cases} 1 & 2 & 3 \end{cases}",
            "x ' _ { 1 } '",
            r"\text { x ^ { 2 } }",
            r"\text { \pi }",
            "x <unk>",
            "<pad>",
            "x </s>",
        ] {
            assert!(!is_whole(&split(tokens)), "{tokens}");
        }
        // Very deep, but it must not run out of room.
        assert!(!is_whole(&vec!["{".to_string(); 100_000]));
    }

    fn candidate(numbers: &[usize], ended: bool) -> Candidate {
        Candidate { numbers: numbers.to_vec(), chances: vec![0.5; numbers.len() + 1], score: -1.0, ended }
    }

    #[test]
    fn a_broken_best_answer_is_not_replaced_by_the_next_one() {
        let names = split("<pad> <s> </s> x { }");
        let good = candidate(&[3], true);
        for bad in [candidate(&[3, 4], true), candidate(&[], true), candidate(&[3], false)] {
            assert_eq!(choices(vec![bad.clone(), good.clone()], &names), []);
            // Further down, it is only left out.
            let found = choices(vec![good.clone(), bad, good.clone()], &names);
            assert_eq!(found.len(), 2);
            assert_eq!(found[0].latex, "x");
        }
        assert_eq!(choices(vec![], &names), []);
    }

    #[test]
    fn refuses_a_file_with_a_missing_or_misshapen_table() {
        assert!(LineReader::load(TINY).is_ok());
        for name in table_names(TINY) {
            let file = with_header(TINY, |header| {
                header.as_object_mut().unwrap().remove(&name);
            });
            let problem = LineReader::load(&file).err().unwrap();
            assert!(problem.contains(&name), "{name}: {problem}");
            let file = with_header(TINY, |header| {
                header[&name]["shape"].as_array_mut().unwrap().push(1.into());
            });
            let problem = LineReader::load(&file).err().unwrap();
            assert!(problem.contains(&name) && problem.contains("expected"), "{name}: {problem}");
        }
        for length in (0..TINY.len()).step_by(97) {
            assert!(LineReader::load(&TINY[..length]).is_err(), "cut off at {length}");
        }
    }

    #[test]
    fn refuses_a_description_of_another_decoder() {
        for value in [0.into(), 3.into(), (-1).into(), u64::MAX.into(), serde_json::Value::Null] {
            assert!(LineReader::load(&describe(TINY, "decoder_layers", value)).is_err());
        }
        // The first three tokens have fixed places.
        let mut names = LineReader::load(TINY).unwrap().names;
        names.swap(0, 2);
        assert!(LineReader::load(&describe(TINY, "names", serde_json::json!(names))).is_err());
    }
}
