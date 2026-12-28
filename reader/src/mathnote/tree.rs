//! Builds the tree of a line: which symbol is an exponent, numerator and so on of which.
//!
//! It works from the outermost symbols inwards. Where the votes are unclear it tries
//! several trees side by side and keeps those the subset model likes best.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::geometry::Box2;
use super::group::Symbol;
use super::names::{self, Name};
use super::nn::argmax;
use super::subset::{Asker, EDGES};
use super::votes::Votes;
use super::whole::WholeModel;

/// How a symbol hangs off its parent. The models use the same numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Numerator,
    Denominator,
    Above,
    Below,
    InsideRoot,
    UpperLimit,
    LowerLimit,
    ClosingBracket,
}

impl Edge {
    const ALL: [Self; EDGES] = [
        Self::Numerator,
        Self::Denominator,
        Self::Above,
        Self::Below,
        Self::InsideRoot,
        Self::UpperLimit,
        Self::LowerLimit,
        Self::ClosingBracket,
    ];
}

/// A symbol's parent, or `None` on the main line.
type Link = Option<(usize, Edge)>;

/// Pieces of a chain, and where each one goes.
type Placement<'a> = Vec<(&'a [usize], Link)>;

/// Votes count this much when they say "on the main line".
const MAIN_LINE_WEIGHT: f32 = 0.3;
const SURE: f64 = 0.5;
const MOST_ROUNDS: usize = 8;
const MOST_TREES: usize = 10;
/// A bar is tried as both a minus and a fraction if the classifier gives each this much.
const BAR_CHANCE: f64 = 0.1;
const MOST_UNSURE_BARS: usize = 3;
/// Votes smaller than this count as none.
const NONE: f64 = 1e-6;

/// The structure of a line. `links[i]` is the parent of symbol `i`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub names: Vec<Name>,
    pub boxes: Vec<Box2>,
    pub links: Vec<Link>,
}

impl Tree {
    /// The children on one edge, or the main line, from left to right.
    pub fn children(&self, link: Link) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.links.len()).filter(|&i| self.links[i] == link).collect();
        found.sort_by(|&a, &b| self.boxes[a].cx().total_cmp(&self.boxes[b].cx()));
        found
    }
}

pub struct Builder<'a> {
    pub asker: Asker<'a>,
    pub whole: &'a WholeModel,
}

/// Children read one after another, and where they might belong, likeliest first.
struct Chain {
    members: Vec<usize>,
    options: Vec<Link>,
    sure: bool,
}

/// A tree that isn't finished yet.
#[derive(Clone)]
struct Draft {
    variant: usize,
    links: Vec<Link>,
    /// Main-line symbols remember the order they were placed in, as well as the parent.
    order: Vec<usize>,
    placed: BTreeSet<usize>,
    score: f64,
    checks: usize,
}

impl Draft {
    fn place(&mut self, chain: &[usize], link: Link) {
        for (order, &i) in chain.iter().enumerate() {
            self.links[i] = link;
            self.order[i] = order;
        }
    }

    fn average(&self) -> f64 {
        if self.checks > 0 {
            self.score / self.checks as f64
        } else {
            0.0
        }
    }
}

impl Builder<'_> {
    /// Builds the tree, choosing for each unclear bar whether it's a minus or a fraction.
    pub fn build(&self, symbols: &[Symbol]) -> Tree {
        let boxes: Vec<Box2> = symbols.iter().map(|s| s.bbox).collect();
        let names: Vec<Name> = symbols.iter().map(|s| s.name).collect();
        if symbols.len() == 1 {
            return Tree { names, boxes, links: vec![None] };
        }
        let mut unsure: Vec<(usize, Name, f64, f64)> = Vec::new();
        for (i, s) in symbols.iter().enumerate() {
            let other = match s.name.text() {
                "-" => "frac_bar",
                "frac_bar" => "-",
                _ => continue,
            };
            let chance = |name: &str| s.top.iter().find(|(n, _)| n.is(name)).map(|(_, p)| *p);
            let other_chance = chance(other).unwrap_or(0.0);
            if other_chance >= BAR_CHANCE {
                let own = chance(s.name.text()).unwrap_or(s.score).max(NONE);
                unsure.push((i, names::find(other).expect("a known symbol"), own, other_chance));
            }
        }
        if unsure.is_empty() {
            return self.build_named(&names, &boxes);
        }
        unsure.sort_by(|a, b| b.3.total_cmp(&a.3));
        unsure.truncate(MOST_UNSURE_BARS);
        let mut best: Option<(f64, Tree)> = None;
        for choice in 0..1usize << unsure.len() {
            let mut names = names.clone();
            let mut score = 0.0;
            for (k, &(i, other, own_chance, other_chance)) in unsure.iter().enumerate() {
                // The first bar changes slowest, so that ties fall the way MathNote's do.
                if choice >> (unsure.len() - 1 - k) & 1 == 1 {
                    names[i] = other;
                    score += other_chance.ln();
                } else {
                    score += own_chance.ln();
                }
            }
            let tree = self.build_named(&names, &boxes);
            place_dots(&mut names, &boxes);
            score += self.check(&names, &boxes, &tree.links).max(1e-3).ln();
            score += self.second_opinion(&names, &boxes, &tree.links).max(1e-3).ln();
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, tree));
            }
        }
        best.expect("at least one choice").1
    }

    fn build_named(&self, names: &[Name], boxes: &[Box2]) -> Tree {
        let mut names = names.to_vec();
        place_dots(&mut names, boxes);
        let n = names.len();
        let variants = self.bar_variants(&names, boxes);
        let votes: Vec<Votes> = variants.iter().map(|v| Votes::collect(v, boxes, &self.asker)).collect();
        let mut drafts: Vec<Draft> = (0..variants.len())
            .map(|variant| Draft {
                variant,
                links: vec![None; n],
                order: (0..n).collect(),
                placed: BTreeSet::new(),
                score: 0.0,
                checks: 0,
            })
            .collect();

        for _ in 0..MOST_ROUNDS {
            let mut next: Vec<Draft> = Vec::new();
            for draft in drafts {
                let (names, votes) = (&variants[draft.variant], &votes[draft.variant]);
                let ready = ready(votes, &draft.placed);
                if ready.is_empty() {
                    next.push(draft);
                    continue;
                }
                next.extend(self.place_ready(draft, &ready, names, boxes, votes));
            }
            let mut seen = HashSet::new();
            next.retain(|d| seen.insert((variants[d.variant].clone(), d.links.clone(), d.order.clone())));
            next.sort_by(|a, b| b.average().total_cmp(&a.average()));
            next.truncate(MOST_TREES);
            drafts = next;
            if drafts.iter().all(|d| d.placed.len() >= n) {
                break;
            }
        }
        let mut best = 0;
        if drafts.len() > 1 {
            let scores: Vec<f64> = drafts.iter().map(|d| self.check(&variants[d.variant], boxes, &d.links)).collect();
            for (i, score) in scores.iter().enumerate() {
                if *score > scores[best] {
                    best = i;
                }
            }
        }
        let Draft { variant, mut links, .. } = drafts.swap_remove(best);
        untangle(&mut links, boxes, &votes[variant]);
        Tree { names: variants[variant].clone(), boxes: boxes.to_vec(), links }
    }

    /// Places every symbol that is ready, trying several places for the unsure ones.
    fn place_ready(
        &self,
        mut draft: Draft,
        ready: &[usize],
        names: &[Name],
        boxes: &[Box2],
        votes: &Votes,
    ) -> Vec<Draft> {
        let agrees = |members: &[usize], link: Link| match link {
            Some((parent, edge)) => {
                self.agrees(names, boxes, parent, &members.iter().map(|&m| (m, edge)).collect::<Vec<_>>())
            }
            None => 0.0,
        };
        let (sure, unsure): (Vec<Chain>, Vec<Chain>) = chains(ready, votes).into_iter().partition(|c| c.sure);
        for chain in &sure {
            draft.place(&chain.members, chain.options[0]);
            draft.placed.extend(&chain.members);
            if chain.options[0].is_some() {
                draft.score += agrees(&chain.members, chain.options[0]);
                draft.checks += 1;
            }
        }
        if unsure.is_empty() {
            // The original adds a whole point here, which changes which drafts are kept.
            draft.score += 1.0;
        }
        let mut drafts = vec![draft];
        for chain in &unsure {
            let mut placements: Vec<Placement> =
                chain.options.iter().map(|&link| vec![(&chain.members[..], link)]).collect();
            for cut in cuts(&chain.members, votes) {
                let (left, right) = chain.members.split_at(cut);
                placements.push(vec![(left, likeliest(left, votes)), (right, likeliest(right, votes))]);
            }
            let scored: Vec<(f64, &Placement)> =
                placements.iter().map(|p| (p.iter().map(|&(m, link)| agrees(m, link)).sum(), p)).collect();
            let grown = drafts.iter().flat_map(|draft| {
                scored.iter().map(|(score, pieces)| {
                    let mut new = draft.clone();
                    pieces.iter().for_each(|&(members, link)| new.place(members, link));
                    new.score += score;
                    new
                })
            });
            // MathNote keeps every combination here. Many unsure chains would multiply
            // into millions, so only the best few hundred go on.
            let mut grown: Vec<Draft> = grown.collect();
            if grown.len() > 256 {
                grown.sort_by(|a, b| b.score.total_cmp(&a.score));
                grown.truncate(256);
            }
            drafts = grown;
        }
        let checks = unsure.iter().filter(|c| c.options[0].is_some()).count();
        for draft in &mut drafts {
            draft.checks += checks;
            draft.placed.extend(unsure.iter().flat_map(|c| &c.members));
        }
        drafts
    }

    /// A bar with symbols above and below is a fraction. If that's unclear, try both.
    fn bar_variants(&self, names: &[Name], boxes: &[Box2]) -> Vec<Vec<Name>> {
        let minuses: Vec<usize> = (0..names.len()).filter(|&i| names[i].is("-")).collect();
        if minuses.is_empty() {
            return vec![names.to_vec()];
        }
        let bar = names::find("frac_bar").expect("a known symbol");
        let mut as_bars = names.to_vec();
        minuses.iter().for_each(|&i| as_bars[i] = bar);
        let votes = Votes::collect(&as_bars, boxes, &self.asker);
        let mut variants = vec![names.to_vec()];
        let mut unclear = Vec::new();
        for &m in &minuses {
            let (mut over, mut under) = (0.0f64, 0.0f64);
            for j in (0..names.len()).filter(|&j| j != m) {
                let all = votes.positive(j);
                let total = sum(&all);
                if total < NONE {
                    continue;
                }
                let mine = &all[m * EDGES..][..EDGES];
                let share = sum(mine) / total;
                if share >= 0.3 {
                    match Edge::ALL[argmax(mine)] {
                        Edge::Numerator => over = over.max(share),
                        Edge::Denominator => under = under.max(share),
                        _ => {}
                    }
                }
            }
            match over.min(under) {
                both if both >= 0.7 => variants[0][m] = bar,
                both if both >= 0.3 => unclear.push(m),
                _ => {}
            }
        }
        // Each unclear bar doubles the work, so a line full of them stops at a few.
        for m in unclear.into_iter().take(6) {
            variants = variants
                .into_iter()
                .flat_map(|v| {
                    let mut fraction = v.clone();
                    fraction[m] = bar;
                    [v, fraction]
                })
                .collect();
        }
        variants
    }

    /// How much the subset model agrees, from 0 to 1, that these children belong to
    /// this parent, when it sees only them.
    fn agrees(&self, names: &[Name], boxes: &[Box2], parent: usize, children: &[(usize, Edge)]) -> f64 {
        let members: Vec<usize> = std::iter::once(parent).chain(children.iter().map(|c| c.0)).collect();
        let names: Vec<_> = members.iter().map(|&i| names[i]).collect();
        let boxes: Vec<_> = members.iter().map(|&i| boxes[i]).collect();
        let votes = Votes::collect(&names, &boxes, &self.asker);
        let shares = children.iter().enumerate().map(|(k, &(_, edge))| {
            let all = votes.positive(k + 1);
            let total = sum(&all);
            if total < NONE {
                0.0
            } else {
                f64::from(all[edge as usize]) / total
            }
        });
        shares.sum::<f64>() / children.len() as f64
    }

    /// How much the subset model agrees with a whole tree, parent by parent.
    fn check(&self, names: &[Name], boxes: &[Box2], links: &[Link]) -> f64 {
        let mut parents: Vec<(usize, Vec<(usize, Edge)>)> = Vec::new();
        for (i, link) in links.iter().enumerate() {
            if let Some((parent, edge)) = *link {
                match parents.iter_mut().find(|(p, _)| *p == parent) {
                    Some((_, children)) => children.push((i, edge)),
                    None => parents.push((parent, vec![(i, edge)])),
                }
            }
        }
        if parents.is_empty() {
            return 1.0;
        }
        parents.iter().map(|(p, children)| self.agrees(names, boxes, *p, children)).sum::<f64>() / parents.len() as f64
    }

    /// The share of symbols that the whole-line model puts in the same place.
    fn second_opinion(&self, names: &[Name], boxes: &[Box2], links: &[Link]) -> f64 {
        let votes = Votes::collect(names, boxes, &self.asker);
        let theirs = self.whole.parents(names, boxes, &votes);
        let same = links.iter().zip(theirs).filter(|(own, their)| own.map(|(p, e)| (p, e as usize)) == *their);
        same.count() as f64 / links.len() as f64
    }
}

fn sum(xs: &[f32]) -> f64 {
    f64::from(xs.iter().sum::<f32>())
}

/// Breaks loops, such as two fraction bars that each claim to be inside the other.
/// Nothing in a loop hangs off the main line, so it would vanish from the LaTeX.
fn untangle(links: &mut [Link], boxes: &[Box2], votes: &Votes) {
    // Following parents for as many steps as there are symbols ends up inside a loop.
    let up = |links: &[Link], from: usize| (0..links.len()).try_fold(from, |i, _| links[i].map(|(parent, _)| parent));
    while let Some(start) = (0..links.len()).find_map(|i| up(links, i)) {
        let mut around = vec![start];
        while let Some((next, _)) = links[around[around.len() - 1]].filter(|&(next, _)| next != start) {
            around.push(next);
        }
        // The widest symbol in the loop is the outermost, so it's the one that moves.
        let widest = around.into_iter().max_by(|&a, &b| boxes[a].w.total_cmp(&boxes[b].w)).expect("a loop has symbols");
        links[widest] = None;
        let mut options = votes.positive(widest);
        for inside in (0..links.len()).filter(|&i| i == widest || hangs_off(links, i, widest)) {
            options[inside * EDGES..][..EDGES].fill(0.0);
        }
        let best = argmax(&options);
        if options[best] > 0.0 {
            links[widest] = link_at(best, votes.n);
        }
    }
}

fn hangs_off(links: &[Link], mut i: usize, root: usize) -> bool {
    for _ in 0..links.len() {
        match links[i] {
            Some((parent, _)) if parent == root => return true,
            Some((parent, _)) => i = parent,
            None => return false,
        }
    }
    false
}

/// The place in a flat list of votes, as a link.
fn link_at(flat: usize, n: usize) -> Link {
    (flat / EDGES < n).then(|| (flat / EDGES, Edge::ALL[flat % EDGES]))
}

/// A dot below its neighbors is a decimal point; otherwise it means "times".
fn place_dots(names: &mut [Name], boxes: &[Box2]) {
    let before = names.to_vec();
    for i in (0..names.len()).filter(|&i| before[i].is_one_of(&["dot", "cdot"])) {
        let dot = &boxes[i];
        let mut left: Option<(usize, f64)> = None;
        let mut right = left;
        for (j, b) in boxes.iter().enumerate() {
            if j == i || before[j].is_one_of(&["dot", "cdot", "prime"]) {
                continue;
            }
            let slack = dot.h.max(b.h) * 0.2;
            if b.y > dot.y2() + slack || b.y2() < dot.y - slack {
                continue;
            }
            let dx = b.cx() - dot.cx();
            let side = if dx < 0.0 { &mut left } else { &mut right };
            if side.is_none_or(|(_, d)| dx.abs() < d) {
                *side = Some((j, dx.abs()));
            }
        }
        let near: Vec<&Box2> = [left, right].into_iter().flatten().map(|(j, _)| &boxes[j]).collect();
        if near.is_empty() {
            continue;
        }
        let middle = near.iter().map(|b| b.cy()).sum::<f64>() / near.len() as f64;
        let height = near.iter().map(|b| b.h).fold(0.0, f64::max);
        let name = if (dot.cy() - middle) / height > 0.3 { "dot" } else { "cdot" };
        names[i] = names::find(name).expect("a known symbol");
    }
}

/// Symbols that nothing still waiting wants as a parent.
fn ready(votes: &Votes, placed: &BTreeSet<usize>) -> Vec<usize> {
    let waiting: Vec<(usize, Vec<f32>, f64)> = (0..votes.n)
        .filter(|i| !placed.contains(i))
        .map(|i| {
            let all = votes.positive(i);
            let total = sum(&all);
            (i, all, total)
        })
        .collect();
    let wanted = |i: usize| {
        waiting.iter().any(|(j, all, total)| *j != i && *total > 0.0 && sum(&all[i * EDGES..][..EDGES]) / total > 0.3)
    };
    waiting.iter().map(|w| w.0).filter(|&i| !wanted(i)).collect()
}

/// The votes of several symbols that share a parent, which can't be one of them.
fn combined(members: &[usize], votes: &Votes) -> Vec<f32> {
    let mut all = vec![0.0; (votes.n + 1) * EDGES];
    for &m in members {
        all.iter_mut().zip(votes.positive(m)).for_each(|(a, v)| *a += v);
    }
    for &m in members {
        all[m * EDGES..][..EDGES].fill(0.0);
    }
    all
}

fn likeliest(members: &[usize], votes: &Votes) -> Link {
    link_at(argmax(&combined(members, votes)), votes.n)
}

/// The likeliest parent of each symbol. `Some(n)` is the main line.
fn best_parent(i: usize, votes: &Votes) -> Option<usize> {
    let all = votes.positive(i);
    (sum(&all) > NONE).then(|| argmax(&all) / EDGES)
}

/// Joins ready symbols that follow each other, and finds each chain's likely parents.
fn chains(ready: &[usize], votes: &Votes) -> Vec<Chain> {
    struct Leaf {
        at: usize,
        before: Option<usize>,
        torn: bool,
        sure: f64,
    }
    let n = votes.n;
    let mut leaves: Vec<Leaf> = Vec::new();
    for &at in ready {
        let all = votes.positive(at);
        let total = sum(&all);
        if total < NONE {
            continue;
        }
        let top = argmax(&all);
        let row = &votes.before[at];
        let before = Some(argmax(row)).filter(|&b| b < n && sum(row) > NONE);
        // Torn: the symbol before it belongs somewhere else.
        let torn = top / EDGES < n && before.is_some_and(|b| best_parent(b, votes) != Some(top / EDGES));
        leaves.push(Leaf { at, before, torn, sure: f64::from(all[top]) / total });
    }
    leaves.sort_by(|a, b| a.torn.cmp(&b.torn).then(b.sure.total_cmp(&a.sure)));

    let is_leaf = |i: usize| leaves.iter().any(|l| l.at == i);
    let after: HashMap<usize, usize> =
        leaves.iter().filter_map(|l| l.before.filter(|&b| is_leaf(b)).map(|b| (b, l.at))).collect();
    let mut used = BTreeSet::new();
    let mut chains: Vec<Vec<usize>> = Vec::new();
    let heads = leaves.iter().filter(|l| !l.before.is_some_and(is_leaf));
    for head in heads {
        let mut chain = vec![head.at];
        used.insert(head.at);
        while let Some(&next) = after.get(&chain[chain.len() - 1]) {
            if !used.insert(next) {
                break;
            }
            chain.push(next);
        }
        chains.push(chain);
    }
    chains.extend(leaves.iter().filter(|l| !used.contains(&l.at)).map(|l| vec![l.at]));

    let options = |members: Vec<usize>| {
        let mut scores = combined(&members, votes);
        scores[n * EDGES..].iter_mut().for_each(|v| *v *= MAIN_LINE_WEIGHT);
        let total = sum(&scores);
        let mut order: Vec<usize> = (0..scores.len()).collect();
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        let share = if total > 0.0 { f64::from(scores[order[0]]) / total } else { 0.0 };
        let torn = leaves.iter().any(|l| l.torn && members.contains(&l.at));
        Chain { sure: share >= SURE && !torn, options: order[..3].iter().map(|&f| link_at(f, n)).collect(), members }
    };
    chains.into_iter().map(options).collect()
}

/// Places where a chain's neighbors want different parents, so it may be two chains.
fn cuts(members: &[usize], votes: &Votes) -> Vec<usize> {
    let wants: Vec<Option<usize>> = members.iter().map(|&m| best_parent(m, votes)).collect();
    let on_a_symbol = |p: Option<usize>| p.is_none_or(|p| p < votes.n);
    (1..members.len())
        .filter(|&i| wants[i - 1] != wants[i] && on_a_symbol(wants[i - 1]) && on_a_symbol(wants[i]))
        .collect()
}
