//! Writes a tree as LaTeX, keeping track of which symbols each piece came from.

use super::tree::{Edge, Tree};

/// A bit of LaTeX, and the symbols it was read from (none for braces and the like).
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    pub symbols: Vec<usize>,
}

/// Longest first, so that `sinh` isn't read as `sin` and `h`.
const FUNCTIONS: [&str; 19] = [
    "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "sin", "cos", "tan", "sec", "csc", "cot", "log", "exp",
    "lim", "det", "max", "min", "ln",
];

const SCRIPTS: &[Edge] = &[Edge::Above, Edge::Below];

struct Writer<'a> {
    tree: &'a Tree,
    out: Vec<Piece>,
    /// Which symbols have been written. Stops a tangled tree from going round in circles.
    written: Vec<bool>,
}

/// Pieces are separated by single spaces where MathNote puts them.
pub fn write(tree: &Tree) -> Vec<Piece> {
    let mut w = Writer { tree, out: Vec::new(), written: vec![false; tree.names.len()] };
    w.row(&tree.children(None));
    w.out
}

impl Writer<'_> {
    fn plain(&mut self, text: &str) {
        self.out.push(Piece { text: text.to_string(), symbols: Vec::new() });
    }

    fn symbols(&mut self, text: &str, symbols: &[usize]) {
        symbols.iter().for_each(|&s| self.written[s] = true);
        self.out.push(Piece { text: text.to_string(), symbols: symbols.to_vec() });
    }

    fn kids(&self, of: usize, edge: Edge) -> Vec<usize> {
        self.tree.children(Some((of, edge))).into_iter().filter(|&k| !self.written[k]).collect()
    }

    fn is(&self, i: usize, name: &str) -> bool {
        self.tree.names[i].is(name)
    }

    fn row(&mut self, ids: &[usize]) {
        let paired = self.brackets(ids);
        let mut i = 0;
        while i < ids.len() {
            if i > 0 {
                self.plain(" ");
            }
            if let Some(name) = self.function_at(&ids[i..]) {
                let letters = &ids[i..i + name.len()];
                let last = letters[letters.len() - 1];
                self.symbols(&format!("\\{name}"), letters);
                self.script("_", last, Edge::LowerLimit);
                self.script("^", last, Edge::UpperLimit);
                self.scripts(last);
                i += name.len();
                continue;
            }
            let id = ids[i];
            i += 1;
            if !paired[i - 1] {
                self.symbol(id);
                continue;
            }
            let (over, under) = (self.kids(id, Edge::Numerator), self.kids(id, Edge::Denominator));
            let closes = ids.get(i).copied().filter(|&c| self.is(id, "(") && self.is(c, ")"));
            if let (Some(close), false, false) = (closes, over.is_empty(), under.is_empty()) {
                // Two numbers stacked in round brackets, "n choose k".
                self.symbols("\\binom", &[id, close]);
                self.braces(&over);
                self.braces(&under);
                self.scripts(close);
                self.leftovers(id, &[Edge::Numerator, Edge::Denominator]);
                self.leftovers(close, SCRIPTS);
                i += 1;
                continue;
            }
            let side = if self.tree.names[id].is_one_of(&["(", "[", "lbrace"]) { "\\left" } else { "\\right" };
            let latex = self.tree.names[id].latex();
            self.symbols(&format!("{side}{latex}"), &[id]);
            self.scripts(id);
            self.leftovers(id, SCRIPTS);
        }
    }

    /// Which symbols of a row are brackets with a partner.
    fn brackets(&self, ids: &[usize]) -> Vec<bool> {
        let mut paired = vec![false; ids.len()];
        let mut open: Vec<usize> = Vec::new();
        for (i, &id) in ids.iter().enumerate() {
            let opener = match self.tree.names[id].text() {
                "(" | "[" | "lbrace" => {
                    open.push(i);
                    continue;
                }
                ")" => "(",
                "]" => "[",
                "rbrace" => "lbrace",
                _ => continue,
            };
            if let Some(at) = open.iter().rposition(|&o| self.is(ids[o], opener)) {
                paired[open.remove(at)] = true;
                paired[i] = true;
            }
        }
        paired
    }

    fn function_at(&self, ids: &[usize]) -> Option<&'static str> {
        FUNCTIONS.into_iter().find(|name| {
            name.len() <= ids.len()
                && name.chars().zip(ids).all(|(c, &id)| {
                    let text = self.tree.names[id].text();
                    text.len() == 1 && (text.starts_with(c) || (c == 'o' && text == "0"))
                })
        })
    }

    fn braces(&mut self, ids: &[usize]) {
        self.plain("{");
        self.row(ids);
        self.plain("}");
    }

    fn script(&mut self, sign: &str, of: usize, edge: Edge) {
        let kids = self.kids(of, edge);
        if !kids.is_empty() {
            self.plain(sign);
            self.braces(&kids);
        }
    }

    fn scripts(&mut self, of: usize) {
        let first = |edge| self.kids(of, edge).first().copied();
        let below_first = first(Edge::Below) < first(Edge::Above);
        if below_first {
            self.script("_", of, Edge::Below);
        }
        self.script("^", of, Edge::Above);
        if !below_first {
            self.script("_", of, Edge::Below);
        }
    }

    /// Writes children on edges that make no sense here, so that nothing disappears.
    fn leftovers(&mut self, of: usize, done: &[Edge]) {
        let extra = |link: &Option<(usize, Edge)>| link.is_some_and(|(p, e)| p == of && !done.contains(&e));
        let mut ids: Vec<usize> =
            (0..self.written.len()).filter(|&i| !self.written[i] && extra(&self.tree.links[i])).collect();
        if ids.is_empty() {
            return;
        }
        let place = |&i: &usize| self.tree.children(self.tree.links[i]).iter().position(|&k| k == i);
        ids.sort_by_key(place);
        self.plain(" ");
        self.row(&ids);
    }

    fn symbol(&mut self, id: usize) {
        use Edge::*;
        let name = self.tree.names[id];
        let has = |w: &Self, edge| !w.kids(id, edge).is_empty();
        if self.is(id, "(") && has(self, Numerator) && has(self, Denominator) && has(self, ClosingBracket) {
            let close = self.kids(id, ClosingBracket);
            let own: Vec<usize> = [id].iter().chain(&close).copied().collect();
            let (over, under) = (self.kids(id, Numerator), self.kids(id, Denominator));
            self.symbols("\\binom", &own);
            self.braces(&over);
            self.braces(&under);
            close.iter().for_each(|&c| self.scripts(c));
            self.leftovers(id, &[Numerator, Denominator, ClosingBracket]);
        } else if name.is_one_of(&["-", "frac_bar"]) && (has(self, Numerator) || has(self, Denominator)) {
            let (over, under) = (self.kids(id, Numerator), self.kids(id, Denominator));
            self.symbols("\\frac", &[id]);
            self.braces(&over);
            self.braces(&under);
            self.scripts(id);
            self.leftovers(id, &[Above, Below, Numerator, Denominator]);
        } else if self.is(id, "sqrt") && has(self, InsideRoot) {
            let inside = self.kids(id, InsideRoot);
            self.symbols("\\sqrt", &[id]);
            self.braces(&inside);
            self.scripts(id);
            self.leftovers(id, &[Above, Below, InsideRoot]);
        } else {
            self.symbols(if self.is(id, "sqrt") { "sqrt" } else { name.latex() }, &[id]);
            self.script("_", id, LowerLimit);
            self.script("^", id, UpperLimit);
            self.scripts(id);
            self.leftovers(id, &[Above, Below, UpperLimit, LowerLimit]);
        }
    }
}
