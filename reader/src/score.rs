//! Scores a reader against lines whose right answer is known.
//!
//! A sample is a normal Nibla page, and a line's saved `reading.latex` is the right answer.
//! Lines that no person has checked are skipped, or a reader would be scored against its own
//! guesses. Any [`Reader`] can be scored, so a new model can be compared with MathNote on
//! the same samples.

use std::collections::BTreeMap;

use crate::page::Page;
use crate::Reader;

/// How well a reader did on one or more lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Score {
    pub lines: usize,
    /// Lines read completely right.
    pub right: usize,
    /// Lines that are right if symbols that look the same count as the same, such as 0 and O.
    pub right_shapes: usize,
    /// Lines the reader gave no answer for.
    pub unread: usize,
    /// Lines where the reader left out some strokes.
    pub partly_read: usize,
    /// Lines left out of the score because no person has checked them.
    pub unchecked: usize,
    /// Symbols, exponent signs and fractions in the right answers.
    pub symbols: usize,
    /// How many have to be added, removed or changed to fix the readings. This misses a
    /// symbol that's in the wrong place, as in `x^{2y}` for `x^{2}y`.
    pub mistakes: usize,
    /// What was written, what was read instead, and how often.
    pub mixups: BTreeMap<(String, String), usize>,
}

impl Score {
    pub fn add(&mut self, other: Self) {
        self.lines += other.lines;
        self.right += other.right;
        self.right_shapes += other.right_shapes;
        self.unread += other.unread;
        self.partly_read += other.partly_read;
        self.unchecked += other.unchecked;
        self.symbols += other.symbols;
        self.mistakes += other.mistakes;
        for (pair, times) in other.mixups {
            *self.mixups.entry(pair).or_default() += times;
        }
    }

    pub fn of(truth: &str, reading: Option<&str>) -> Self {
        let (right, read) = (tokens(truth), tokens(reading.unwrap_or("")));
        let answered = reading.is_some();
        let shapes = |tokens: &[String]| tokens.iter().map(|t| shape(t).to_string()).collect::<Vec<_>>();
        // Braces only group, so they aren't counted as symbols.
        let symbols = |tokens: &[String]| -> Vec<String> {
            tokens.iter().filter(|t| !matches!(t.as_str(), "{" | "}")).cloned().collect()
        };
        let (a, b) = (symbols(&right), symbols(&read));
        let changes = compare(&a, &b);
        let mut mixups = BTreeMap::new();
        for pair in &changes {
            *mixups.entry(pair.clone()).or_default() += 1;
        }
        Self {
            lines: 1,
            right: usize::from(answered && right == read),
            right_shapes: usize::from(answered && shapes(&right) == shapes(&read)),
            unread: usize::from(!answered),
            symbols: a.len(),
            mistakes: changes.len(),
            mixups,
            ..Self::default()
        }
    }
}

/// Scores every handwritten line on a page that has a right answer. Also gives the right
/// answer and what was read, for each line that was read wrong.
pub fn score_page(reader: &dyn Reader, page: &Page) -> Result<(Score, Vec<(String, String)>), String> {
    let mut total = Score::default();
    let mut wrong = Vec::new();
    for (line, strokes) in page.handwriting()? {
        let Some(truth) = &line.reading else { continue };
        if !truth.is_checked() {
            total.unchecked += 1;
            continue;
        }
        let reading = reader.read(&strokes);
        let latex = reading.as_ref().map(|r| r.latex.as_str());
        let mut score = Score::of(&truth.latex, latex);
        score.partly_read = usize::from(reading.as_ref().is_some_and(|r| !r.unread(&strokes).is_empty()));
        if score.right == 0 {
            wrong.push((truth.latex.clone(), latex.unwrap_or_default().to_string()));
        }
        total.add(score);
    }
    Ok((total, wrong))
}

/// One of the symbols that are drawn the same way.
fn shape(token: &str) -> &str {
    match token {
        "O" | "o" => "0",
        "C" => "c",
        "S" => "s",
        "X" | "\\times" => "x",
        "Z" => "z",
        "\\Sigma" => "\\sum",
        "\\Pi" => "\\prod",
        other => other,
    }
}

/// Splits LaTeX into symbols, written one standard way, so that `x^2`, `x ^ {2}` and
/// `{x}^{2}` are all the same.
pub fn tokens(latex: &str) -> Vec<String> {
    let mut raw = Vec::new();
    let mut chars = latex.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let mut name = String::from(c);
            while let Some(letter) = chars.next_if(char::is_ascii_alphabetic) {
                name.push(letter);
            }
            if name.len() == 1 {
                name.extend(chars.next());
            }
            raw.push(name);
        } else if !c.is_whitespace() {
            raw.push(c.to_string());
        }
    }
    raw.retain(|t| !matches!(t.as_str(), "\\left" | "\\right" | "\\," | "\\;" | "\\!" | "\\:" | "\\ "));
    for t in &mut raw {
        let short = match t.as_str() {
            "\\leq" => "\\le",
            "\\geq" => "\\ge",
            "\\neq" => "\\ne",
            "\\to" => "\\rightarrow",
            "\\{" => "\\lbrace",
            "\\}" => "\\rbrace",
            _ => continue,
        };
        *t = short.to_string();
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at < raw.len() {
        row(&raw, &mut at, &mut out);
        at += 1; // a closing brace with no partner
    }
    out
}

/// Copies symbols up to a closing brace.
fn row(raw: &[String], at: &mut usize, out: &mut Vec<String>) {
    while *at < raw.len() && raw[*at] != "}" {
        if raw[*at] == "{" {
            *at += 1;
            row(raw, at, out);
            *at += 1;
        } else if !matches!(raw[*at].as_str(), "^" | "_" | "'") {
            let name = raw[*at].clone();
            *at += 1;
            let parts = match name.as_str() {
                "\\frac" | "\\binom" => 2,
                "\\sqrt" => 1,
                _ => 0,
            };
            out.push(name);
            for _ in 0..parts {
                let mut part = Vec::new();
                argument(raw, at, &mut part);
                braced(&part, out);
            }
        }
        scripts(raw, at, out);
    }
}

/// One symbol, or everything in a pair of braces.
fn argument(raw: &[String], at: &mut usize, out: &mut Vec<String>) {
    if raw.get(*at).is_some_and(|t| t == "{") {
        *at += 1;
        row(raw, at, out);
        *at += 1;
    } else if raw.get(*at).is_some_and(|t| t != "}") {
        out.push(raw[*at].clone());
        *at += 1;
    }
}

/// Exponents, primes and subscripts, always with the subscript first.
fn scripts(raw: &[String], at: &mut usize, out: &mut Vec<String>) {
    let (mut above, mut below) = (Vec::new(), Vec::new());
    while let Some(sign) = raw.get(*at).filter(|t| matches!(t.as_str(), "^" | "_" | "'")) {
        *at += 1;
        match sign.as_str() {
            "'" => above.push("\\prime".to_string()),
            "^" => argument(raw, at, &mut above),
            _ => argument(raw, at, &mut below),
        }
    }
    for (sign, part) in [("_", below), ("^", above)] {
        if !part.is_empty() {
            out.push(sign.to_string());
            braced(&part, out);
        }
    }
}

fn braced(part: &[String], out: &mut Vec<String>) {
    out.push("{".to_string());
    out.extend_from_slice(part);
    out.push("}".to_string());
}

/// The fewest changes that turn `b` into `a`, as (written, read) pairs. An empty side
/// means a symbol was missed or made up.
fn compare(a: &[String], b: &[String]) -> Vec<(String, String)> {
    let mut cost = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            cost[i][j] = match (i, j) {
                (0, _) => j,
                (_, 0) => i,
                _ => (cost[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]))
                    .min(cost[i - 1][j] + 1)
                    .min(cost[i][j - 1] + 1),
            };
        }
    }
    let (mut i, mut j) = (a.len(), b.len());
    let mut changes = Vec::new();
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && cost[i][j] == cost[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]) {
            (i, j) = (i - 1, j - 1);
            if a[i] != b[j] {
                changes.push((a[i].clone(), b[j].clone()));
            }
        } else if i > 0 && cost[i][j] == cost[i - 1][j] + 1 {
            i -= 1;
            changes.push((a[i].clone(), String::new()));
        } else {
            j -= 1;
            changes.push((String::new(), b[j].clone()));
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_math_written_differently_is_the_same() {
        for (a, b) in [
            ("x^2", "x ^ {2}"),
            ("{x}^{2}_{1}", "x_1^2"),
            ("\\left(x+1\\right)", "(x+1)"),
            ("f'(x)", "f^{\\prime}(x)"),
            ("f''", "f^{\\prime\\prime}"),
            ("{\\sum_{{\\mu}}}J", "\\sum_{\\mu}J"),
            ("a\\leq b", "a\\le b"),
            ("\\frac12", "\\frac{1}{2}"),
        ] {
            assert_eq!(tokens(a), tokens(b), "{a} and {b}");
        }
    }

    #[test]
    fn different_math_is_different() {
        for (a, b) in
            [("x^{2}y", "x^{2y}"), ("\\frac{1}{2}", "\\frac{12}{}"), ("x-1", "x+1"), ("\\sqrt{x}y", "\\sqrt{xy}")]
        {
            assert_ne!(tokens(a), tokens(b), "{a} and {b}");
        }
    }

    #[test]
    fn broken_latex_still_ends() {
        for bad in ["}", "{", "^", "x^", "\\frac{", "\\frac}", "}}x{{", "'", "\\", "_^_^"] {
            tokens(bad);
        }
    }

    #[test]
    fn counts_mistakes() {
        let s = Score::of("2x-6=10", Some("2x+6=1"));
        assert_eq!((s.right, s.symbols, s.mistakes), (0, 7, 2));
        assert_eq!(s.mixups[&("-".to_string(), "+".to_string())], 1);
        assert_eq!(s.mixups[&("0".to_string(), String::new())], 1);
    }

    #[test]
    fn lookalikes_are_counted_apart() {
        let s = Score::of("O", Some("0"));
        assert_eq!((s.right, s.right_shapes), (0, 1));
    }

    #[test]
    fn only_checked_lines_are_scored() {
        struct SaysX;
        impl Reader for SaysX {
            fn made_by(&self) -> crate::MadeBy {
                crate::MadeBy { name: "x".into(), version: "1".into() }
            }
            fn read(&self, _: &[crate::Stroke]) -> Option<crate::Reading> {
                Some(crate::Reading { latex: "x".into(), reader: self.made_by(), symbols: Vec::new() })
            }
        }
        let line = |reading: &str| format!(r#"{{"id": "l", "strokes": ["s"], "reading": {{"latex": "x"{reading}}}}}"#);
        let by = r#", "reader": {"name": "mathnote", "version": "1"}"#;
        let lines = [
            line(""),
            line(by),
            line(&format!(r#"{by}, "original": "y""#)),
            line(&format!(r#"{by}, "symbols": [{{"at": [0, 1], "strokes": ["s"], "settled": true}}]"#)),
            line(&format!(r#"{by}, "symbols": [{{"at": [0, 1], "strokes": ["s"]}}]"#)),
        ];
        let stroke = r#"{"kind": "stroke", "id": "s", "points": {"x": [1, 2], "y": [1, 2]}}"#;
        let page = format!(r#"{{"items": [{stroke}], "lines": [{}]}}"#, lines.join(","));
        let (score, _) = score_page(&SaysX, &Page::parse(&page).unwrap()).unwrap();
        assert_eq!((score.lines, score.right, score.partly_read, score.unchecked), (3, 3, 3, 2));
    }

    #[test]
    fn a_line_with_a_missing_stroke_is_an_error() {
        let page = Page::parse(r#"{"lines": [{"id": "l", "strokes": ["gone"]}]}"#).unwrap();
        assert!(page.handwriting().is_err());
    }

    #[test]
    fn an_unread_line_counts_as_wrong() {
        let s = Score::of("x=1", None);
        assert_eq!((s.lines, s.right, s.unread, s.mistakes), (1, 0, 1, 3));
    }
}
