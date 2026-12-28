//! Decides which strokes belong together as one symbol.
//!
//! It tries every nearby set of up to four strokes, asks the classifier what each looks
//! like, then picks the sets that best explain all the strokes without sharing any.

use std::collections::BTreeSet;

use super::classify::{Classifier, Look, TOO_ODD};
use super::geometry::{Box2, Ink};
use super::names::{self, Name};

const MOST_STROKES: usize = 4;
const LEAST_SCORE: f64 = 0.15;
/// The score given when the separate strokes are the known pieces of the symbol.
const KNOWN_PIECES: f64 = 0.85;
/// How many ways of grouping the strokes are looked at.
const MOST_GROUPINGS: usize = 100;
/// A scribble has a huge number of possible groups. These three limits keep it from
/// freezing the app; ordinary writing stays far below them.
const MOST_NEARBY: usize = 20_000;
const MOST_CANDIDATES: usize = 256;
const MOST_STEPS: usize = 20_000;
/// How many strokes may stay unread when nothing explains them all.
const MOST_UNREAD: usize = 3;

/// Symbols that are easily confused. Their chances are added up.
const LOOKALIKES: [&[&str]; 16] = [
    &["x", "X_cap", "times"],
    &["1", "l", "|"],
    &["0", "O_cap", "o"],
    &["c", "C_cap"],
    &["s", "S_cap"],
    &["v", "V_cap"],
    &["w", "W_cap"],
    &["z", "Z_cap"],
    &["u", "U_cap"],
    &["k", "K_cap"],
    &["-", "frac_bar"],
    &["dot", "cdot"],
    &["slash", "div"],
    &["p", "P_cap"],
    &["Sigma_up", "sum"],
    &["Pi_up", "prod"],
];

/// Symbols that MathNote always reads as their more common twin.
const COMMON_TWIN: [(&str, &str); 9] = [
    ("Sigma_up", "sum"),
    ("Pi_up", "prod"),
    ("X_cap", "x"),
    ("times", "x"),
    ("Z_cap", "z"),
    ("o", "0"),
    ("O_cap", "0"),
    ("C_cap", "c"),
    ("S_cap", "s"),
];

/// What separate strokes look like, and the symbols they can make together.
const PIECES: [(&[&str], &[&str]); 42] = [
    (&["-", "|"], &["+", "T_cap", "t"]),
    (&["-", "-"], &["="]),
    (&["dot", "|"], &["i", "j", "!"]),
    (&["-", "o"], &["theta"]),
    (&["(", "slash"], &["times", "x", "X_cap"]),
    (&["slash", "times"], &["x", "times"]),
    (&["o", "|"], &["phi"]),
    (&["<", "|"], &["k"]),
    (&["(", "|"], &["k"]),
    (&["-", "int"], &["f"]),
    (&["-", "7"], &["7"]),
    (&["cup", "|"], &["Psi_up", "psi"]),
    (&["dot", "j"], &["i", "j"]),
    (&["cup", "dot"], &["j"]),
    (&["c", "dot"], &["i"]),
    (&["!", "slash"], &["x"]),
    (&["-", "A_cap"], &["A_cap"]),
    (&["-", "V_cap"], &["V_cap"]),
    (&["-", "W_cap"], &["W_cap"]),
    (&["-", "U_cap"], &["U_cap"]),
    (&["-", "Z_cap"], &["z", "Z_cap"]),
    (&["-", "L_cap"], &["t"]),
    (&["(", "-"], &["t", "J_cap"]),
    (&[")", "-"], &["J_cap"]),
    (&["-", "["], &["E_cap"]),
    (&["-", "]"], &["exists"]),
    (&["-", "j"], &["J_cap"]),
    (&["-", "c"], &["in"]),
    (&["-", "<"], &["leq"]),
    (&["-", "sqrt"], &["sqrt"]),
    (&["-", "w"], &["W_cap"]),
    (&["dot", "dot"], &["colon"]),
    (&["-", "Delta_cap"], &["theta"]),
    (&["-", "|", "|"], &["H_cap", "Pi_up"]),
    (&["-", "-", "slash"], &["neq"]),
    (&["-", "dot", "dot"], &["div"]),
    (&["-", "-", "|"], &["I_cap", "pm"]),
    (&["(", "-", "|"], &["Pi_up", "pi"]),
    (&["-", "-", "<"], &["z"]),
    (&["-", "L_cap", "|"], &["pi"]),
    (&["dot", "dot", "dot"], &["ldots"]),
    (&["-", "-", "o", "|"], &["Phi_up"]),
];

/// Long, thin symbols. Only the smaller of two symbols says how close is too close.
const THIN: [&str; 8] = ["frac_bar", "(", ")", "[", "]", "|", "lbrace", "rbrace"];

/// Strokes read as one symbol.
#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: Name,
    pub bbox: Box2,
    pub strokes: Vec<usize>,
    pub score: f64,
    /// What else it could be, likeliest first. Empty for a symbol joined from others.
    pub top: Vec<(Name, f64)>,
}

impl Symbol {
    /// How sure the reader is of this very symbol. `score` counts twins such as x and
    /// \times together, so this takes off the share that went to the other twins.
    pub fn sureness(&self) -> f64 {
        let twin = |n: Name| COMMON_TWIN.iter().any(|(rare, common)| n.is(rare) && self.name.is(common));
        let chance = |wanted: &dyn Fn(Name) -> bool| -> f64 {
            self.top.iter().filter(|(n, _)| wanted(*n)).map(|(_, p)| p).sum()
        };
        let (own, twins) = (chance(&|n| n == self.name), chance(&twin));
        if twins > 0.0 {
            self.score * own / (own + twins)
        } else {
            self.score
        }
    }
}

type Group = Vec<usize>;

/// The best way to split the strokes into symbols. Some strokes may be left out.
pub fn group(ink: &[Ink], classifier: &Classifier, page_size: f64) -> Vec<Symbol> {
    let look = |group: &Group| {
        let strokes: Vec<&Ink> = group.iter().map(|&i| &ink[i]).collect();
        classifier.look(&strokes, page_size)
    };
    let singles: Vec<Group> = (0..ink.len()).map(|i| vec![i]).collect();
    let alone: Vec<Look> = singles.iter().map(look).collect();
    let mut nearby = nearby_groups(ink, &alone);
    nearby.truncate(MOST_CANDIDATES.max(8 * ink.len()));
    let nearby_looks: Vec<Look> = nearby.iter().map(look).collect();
    let candidates: Vec<Symbol> = (singles.iter().zip(&alone))
        .chain(nearby.iter().zip(&nearby_looks))
        .filter_map(|(g, l)| judge(g, l, &alone, ink))
        .collect();
    let uses = (0..ink.len()).map(|s| (0..candidates.len()).filter(|&c| candidates[c].strokes.contains(&s)).collect());
    let mut search = Search {
        candidates: &candidates,
        uses: uses.collect(),
        left: vec![true; ink.len()],
        chosen: Vec::new(),
        found: Vec::new(),
        steps: 0,
    };
    for unread in 0..=MOST_UNREAD.min(ink.len()) {
        search.cover(1.0, unread);
        if !search.found.is_empty() {
            break;
        }
    }
    let rank = |(score, symbols): &(f64, Vec<usize>)| score.powf(1.0 / symbols.len().max(1) as f64);
    // The first of equals, as in the original.
    let best = search.found.iter().rev().max_by(|a, b| rank(a).total_cmp(&rank(b)));
    join_pieces(best.map_or(Vec::new(), |(_, s)| s.iter().map(|&i| candidates[i].clone()).collect()))
}

/// What a stroke looks like, with near-identical shapes treated as one.
fn shape(look: &Look) -> Option<&'static str> {
    Some(match look.name?.text() {
        "1" | "l" => "|",
        "frac_bar" => "-",
        "O_cap" | "0" => "o",
        "cdot" => "dot",
        other => other,
    })
}

/// What these strokes can make together, if each is a known piece.
fn made_from(group: &[usize], alone: &[Look]) -> Option<&'static [&'static str]> {
    let mut shapes: Vec<_> = group.iter().map(|&i| shape(&alone[i])).collect::<Option<_>>()?;
    shapes.sort_unstable();
    PIECES.iter().find(|(pieces, _)| **pieces == shapes[..]).map(|(_, whole)| *whole)
}

/// Is one stroke a dot right above or below the other, as in i and j?
fn is_dot_over(a: &Box2, b: &Box2) -> bool {
    let (dot, stem) = if b.diagonal() < a.diagonal() { (b, a) } else { (a, b) };
    let (dx, dy) = dot.gaps(stem);
    stem.h > 0.0 && dot.w.max(dot.h) <= 0.6 * stem.h && dx <= 0.35 * stem.h && dy <= 2.0 * stem.h
}

/// Every set of two to four strokes close enough to be one symbol.
fn nearby_groups(ink: &[Ink], alone: &[Look]) -> Vec<Group> {
    let mut sizes: Vec<f64> = ink.iter().map(|s| s.bbox.diagonal()).collect();
    sizes.sort_by(f64::total_cmp);
    let least_reach = (0.35 * sizes[sizes.len() / 2]).max(14.0);
    let near = |i: usize, j: usize| {
        let (a, b) = (&ink[i].bbox, &ink[j].bbox);
        let (dx, dy) = a.gaps(b);
        let reach = (0.1 * a.diagonal().max(b.diagonal())).max(least_reach);
        (dx * dx + dy * dy).sqrt() <= reach || is_dot_over(a, b)
    };
    let neighbors: Vec<Vec<usize>> =
        (0..ink.len()).map(|i| (0..ink.len()).filter(|&j| j != i && near(i, j)).collect()).collect();

    let mut all: BTreeSet<(usize, Group)> = BTreeSet::new();
    let mut latest: BTreeSet<Group> = (0..ink.len()).map(|i| vec![i]).collect();
    for size in 2..=MOST_STROKES {
        let mut grown = BTreeSet::new();
        for g in &latest {
            if grown.len() > MOST_NEARBY {
                break;
            }
            for &j in g.iter().flat_map(|&i| &neighbors[i]) {
                if !g.contains(&j) {
                    let mut bigger = g.clone();
                    bigger.push(j);
                    bigger.sort_unstable();
                    grown.insert(bigger);
                }
            }
        }
        all.extend(grown.iter().map(|g| (size, g.clone())));
        latest = grown;
    }
    all.into_iter()
        .map(|(_, g)| g)
        .filter(|g| {
            let together = g.iter().enumerate().all(|(k, i)| g[k + 1..].iter().all(|j| neighbors[*i].contains(j)));
            if !together && made_from(g, alone).is_none() {
                return false;
            }
            let largest = g.iter().map(|&i| ink[i].bbox.diagonal()).fold(0.0, f64::max);
            Box2::around(g.iter().map(|&i| ink[i].bbox)).diagonal() <= 2.2 * largest
        })
        .collect()
}

/// The chance of the symbol, plus the chances of the symbols it's confused with.
fn chance(look: &Look) -> f64 {
    let family = look.name.and_then(|n| LOOKALIKES.iter().find(|f| n.is_one_of(f)));
    match family {
        Some(family) => look.top.iter().filter(|(n, _)| n.is_one_of(family)).map(|(_, p)| p).sum(),
        None => look.score,
    }
}

/// Turns a group into a symbol, unless the strokes make more sense apart.
fn judge(group: &Group, look: &Look, alone: &[Look], ink: &[Ink]) -> Option<Symbol> {
    let name = look.name?;
    if look.score < LEAST_SCORE {
        return None;
    }
    let mut score = chance(look) / (1.0 + (look.odd / TOO_ODD).powi(2));
    if group.len() > 1 {
        if made_from(group, alone).is_some_and(|whole| name.is_one_of(whole)) {
            score = score.max(KNOWN_PIECES);
        } else if can_be_separate(group, alone, ink) {
            let product: f64 = group.iter().map(|&i| chance(&alone[i])).product();
            if score < product.powf(1.0 / group.len() as f64) {
                return None;
            }
        }
    }
    let common = COMMON_TWIN.iter().find(|(n, _)| name.is(n)).and_then(|(_, to)| names::find(to));
    Some(Symbol {
        name: common.unwrap_or(name),
        bbox: Box2::around(group.iter().map(|&i| ink[i].bbox)),
        strokes: group.clone(),
        score,
        top: look.top.clone(),
    })
}

fn can_be_separate(group: &Group, alone: &[Look], ink: &[Ink]) -> bool {
    group
        .iter()
        .enumerate()
        .all(|(k, &i)| group[k + 1..].iter().all(|&j| !clash(alone[i].name, &ink[i].bbox, alone[j].name, &ink[j].bbox)))
}

/// Do two symbols sit on top of each other? A root is meant to hold others.
fn clash(a: Option<Name>, abox: &Box2, b: Option<Name>, bbox: &Box2) -> bool {
    let either = |names: &[&str]| [a, b].into_iter().flatten().any(|n| n.is_one_of(names));
    if either(&["sqrt"]) || !abox.overlaps(bbox) {
        return false;
    }
    let apart = ((abox.cx() - bbox.cx()).powi(2) + (abox.cy() - bbox.cy()).powi(2)).sqrt();
    let (d1, d2) = (abox.diagonal(), bbox.diagonal());
    let size = if either(&THIN) { d1.min(d2) } else { (d1 + d2) / 2.0 };
    size > 0.0 && apart / size < 0.32
}

struct Search<'a> {
    candidates: &'a [Symbol],
    /// For each stroke, the candidates that use it.
    uses: Vec<Vec<usize>>,
    left: Vec<bool>,
    chosen: Vec<usize>,
    found: Vec<(f64, Vec<usize>)>,
    steps: usize,
}

impl Search<'_> {
    /// Finds symbols that use every stroke still left exactly once.
    fn cover(&mut self, score: f64, unread: usize) {
        self.steps += 1;
        if self.found.len() >= MOST_GROUPINGS || self.steps > MOST_STEPS {
            return;
        }
        // Start with the stroke that has the fewest choices.
        let candidates = self.candidates;
        let fits = |c: &usize| candidates[*c].strokes.iter().all(|&s| self.left[s]);
        let count = |s: usize| self.uses[s].iter().filter(|c| fits(c)).count();
        let Some(stroke) = (0..self.left.len()).filter(|&s| self.left[s]).min_by_key(|&s| count(s)) else {
            self.found.push((score, self.chosen.clone()));
            return;
        };
        let mut choices: Vec<usize> = self.uses[stroke].iter().filter(|c| fits(c)).copied().collect();
        choices.sort_by(|&a, &b| candidates[b].score.total_cmp(&candidates[a].score));
        for i in choices {
            let new = &candidates[i];
            let hits = |&j: &usize| clash(Some(new.name), &new.bbox, Some(candidates[j].name), &candidates[j].bbox);
            if self.chosen.iter().any(hits) {
                continue;
            }
            new.strokes.iter().for_each(|&s| self.left[s] = false);
            self.chosen.push(i);
            self.cover(score * new.score, unread);
            self.chosen.pop();
            new.strokes.iter().for_each(|&s| self.left[s] = true);
        }
        if unread > 0 {
            self.left[stroke] = false;
            self.cover(score, unread - 1);
            self.left[stroke] = true;
        }
    }
}

// ---- Joining symbols that are really one, such as two bars that make an equals sign ----

fn lined_up(a: &Box2, b: &Box2, slack: f64) -> bool {
    (a.cx() - b.cx()).abs() <= slack * a.w.max(b.w)
}

fn stacked(a: &Box2, b: &Box2, slack: f64) -> bool {
    (a.cy() - b.cy()).abs() <= slack * a.w.max(b.w)
}

fn same_width(a: &Box2, b: &Box2) -> bool {
    a.w.min(b.w) >= 0.5 * a.w.max(b.w)
}

/// Is there nothing between two bars? If there is, one is a fraction bar.
fn nothing_between(a: usize, b: usize, symbols: &[Symbol]) -> bool {
    let (p, q) = (&symbols[a].bbox, &symbols[b].bbox);
    let (top, bottom) = (p.cy().min(q.cy()), p.cy().max(q.cy()));
    let (left, right) = (p.x.min(q.x), p.x2().max(q.x2()));
    symbols.iter().enumerate().all(|(i, s)| {
        let c = s.bbox.cy();
        i == a || i == b || !(top < c && c < bottom && s.bbox.x < right && s.bbox.x2() > left)
    })
}

/// Joins each `first` with the first `second` that fits, and calls the result `whole`.
fn join(
    symbols: Vec<Symbol>,
    first: &[&str],
    second: &[&str],
    whole: &str,
    fits: impl Fn(usize, usize, &[Symbol]) -> bool,
) -> Vec<Symbol> {
    let mut used = BTreeSet::new();
    let mut joined = Vec::new();
    for a in 0..symbols.len() {
        if used.contains(&a) || !symbols[a].name.is_one_of(first) {
            continue;
        }
        // Two pieces with the same name are only tried in order.
        let start = if first == second { a + 1 } else { 0 };
        let partner = (start..symbols.len())
            .find(|&b| b != a && !used.contains(&b) && symbols[b].name.is_one_of(second) && fits(a, b, &symbols));
        if let Some(b) = partner {
            used.extend([a, b]);
            joined.push(merge(&[&symbols[a], &symbols[b]], whole));
        }
    }
    finish(symbols, &used, joined)
}

fn merge(parts: &[&Symbol], name: &str) -> Symbol {
    Symbol {
        name: names::find(name).expect("a known symbol"),
        bbox: Box2::around(parts.iter().map(|p| p.bbox)),
        strokes: parts.iter().flat_map(|p| p.strokes.iter().copied()).collect(),
        score: parts.iter().map(|p| p.score).fold(f64::INFINITY, f64::min),
        top: Vec::new(),
    }
}

fn finish(symbols: Vec<Symbol>, used: &BTreeSet<usize>, joined: Vec<Symbol>) -> Vec<Symbol> {
    let rest = symbols.into_iter().enumerate().filter(|(i, _)| !used.contains(i)).map(|(_, s)| s);
    rest.chain(joined).collect()
}

fn join_pieces(symbols: Vec<Symbol>) -> Vec<Symbol> {
    const BARS: &[&str] = &["-", "frac_bar"];
    let below = |a: usize, b: usize, s: &[Symbol], slack: f64| {
        let (a, b) = (&s[a].bbox, &s[b].bbox);
        lined_up(a, b, 0.3) && b.cy() > a.cy() && stacked(a, b, slack)
    };
    let s = join(symbols, BARS, BARS, "=", |a, b, s| {
        let (p, q) = (&s[a].bbox, &s[b].bbox);
        same_width(p, q) && lined_up(p, q, 0.3) && stacked(p, q, 1.0) && nothing_between(a, b, s)
    });
    let s = join(s, &["="], &["slash"], "neq", |a, b, s| s[a].bbox.overlaps(&s[b].bbox));
    let s = join(s, &["<"], BARS, "leq", |a, b, s| below(a, b, s, 1.5) && nothing_between(a, b, s));
    let s = join(s, &[">"], BARS, "geq", |a, b, s| below(a, b, s, 1.5) && nothing_between(a, b, s));
    let s = join(s, &["+"], BARS, "pm", |a, b, s| {
        same_width(&s[a].bbox, &s[b].bbox) && below(a, b, s, 0.8) && nothing_between(a, b, s)
    });
    join_division(s)
}

/// A bar with a dot above and a dot below is a division sign.
fn join_division(symbols: Vec<Symbol>) -> Vec<Symbol> {
    let mut used = BTreeSet::new();
    let mut joined = Vec::new();
    for (i, bar) in symbols.iter().enumerate().filter(|(_, s)| s.name.is("-")) {
        let dot = |above: bool| {
            symbols.iter().enumerate().find(|(j, d)| {
                let side = if above { d.bbox.cy() < bar.bbox.cy() } else { d.bbox.cy() > bar.bbox.cy() };
                d.name.is("dot") && !used.contains(j) && side && lined_up(&bar.bbox, &d.bbox, 0.5)
            })
        };
        if let (Some((a, above)), Some((b, below))) = (dot(true), dot(false)) {
            joined.push(merge(&[above, bar, below], "div"));
            used.extend([a, i, b]);
        }
    }
    finish(symbols, &used, joined)
}
