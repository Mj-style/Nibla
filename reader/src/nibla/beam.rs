//! Chooses what to write. Taking the best token each time can lead into a dead end, so the
//! five best beginnings are kept, and each grows by one token at a time. This is beam search.
//!
//! At the end the CTC head, the simple reader on the encoder, gives a second opinion on the
//! finished candidates.

/// The numbers of the three tokens that every network has. None is ever part of an answer.
/// The CTC head uses the padding token for "nothing new here".
pub const PAD: usize = 0;
pub const START: usize = 1;
pub const END: usize = 2;

/// How many beginnings are kept.
const WIDTH: usize = 5;
/// The most tokens in an answer. Without this, a confused network could write forever.
const MOST: usize = 256;
/// How much the second opinion counts.
const CTC_SHARE: f64 = 0.3;
/// The worst second opinion. It is also for candidates with more tokens than the line has
/// frames, which the CTC head could never write.
const CTC_WORST: f64 = 200.0;
/// Totals below this stand for a chance of 0.
const IMPOSSIBLE: f32 = -1e8;

/// Something the line may say.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The numbers of its tokens.
    pub numbers: Vec<usize>,
    /// How likely each token was, given those before it. If the candidate ended, the chance
    /// of the end comes last.
    pub chances: Vec<f64>,
    /// The logarithm of a chance, so 0 is the best there is.
    pub score: f64,
    /// False if the network was still writing when it was stopped.
    pub ended: bool,
}

/// Finds the best candidates, best first. `next` gets the newest token and what it gave back
/// for the tokens before it. It gives a score for every token that could follow.
pub fn search<Written: Clone>(
    nothing: Written,
    mut next: impl FnMut(usize, &Written) -> Result<(Vec<f32>, Written), String>,
) -> Result<Vec<Candidate>, String> {
    let mut alive =
        vec![Beginning { numbers: Vec::new(), chances: Vec::new(), total: 0.0, newest: START, written: nothing }];
    let mut finished: Vec<Candidate> = Vec::new();
    for _ in 0..MOST {
        let mut grown = Vec::with_capacity(alive.len());
        let mut steps = Vec::new();
        for (parent, beginning) in alive.iter().enumerate() {
            let (scores, written) = next(beginning.newest, &beginning.written)?;
            let logs = log_softmax(&scores);
            for (number, log) in logs.iter().enumerate() {
                // The original doesn't forbid these two. They are left out only after the
                // chances are worked out, so the other tokens keep the chances they had.
                if number != PAD && number != START {
                    steps.push(Step { parent, number, log: *log, total: beginning.total + log });
                }
            }
            grown.push(written);
        }
        steps.sort_by(|a, b| b.total.total_cmp(&a.total));
        // At most half of these can be ends, so enough are left to go on with.
        steps.truncate(WIDTH * 2);

        let mut longer = Vec::with_capacity(WIDTH);
        for step in steps {
            if step.total < IMPOSSIBLE {
                continue;
            }
            let parent = &alive[step.parent];
            let mut chances = parent.chances.clone();
            chances.push(f64::from(step.log).exp());
            let mut numbers = parent.numbers.clone();
            if step.number == END {
                finished.push(Candidate { numbers, chances, score: f64::from(step.total), ended: true });
            } else if longer.len() < WIDTH {
                numbers.push(step.number);
                let written = grown[step.parent].clone();
                longer.push(Beginning { numbers, chances, total: step.total, newest: step.number, written });
            }
        }
        best_first(&mut finished);
        let Some(best) = longer.first() else {
            break;
        };
        // Every further token lowers a total, so nothing alive can catch up.
        if finished.len() >= WIDTH && finished[WIDTH - 1].score >= f64::from(best.total) {
            break;
        }
        alive = longer;
    }
    if finished.is_empty() {
        for Beginning { numbers, chances, total, .. } in alive {
            finished.push(Candidate { numbers, chances, score: f64::from(total), ended: false });
        }
    }
    finished.truncate(WIDTH);
    Ok(finished)
}

/// The start of an answer that is still being written.
struct Beginning<Written> {
    numbers: Vec<usize>,
    chances: Vec<f64>,
    /// The logarithms of its chances, added up in 32 bits as the original does.
    total: f32,
    newest: usize,
    /// What `next` gave back for the tokens before the newest one.
    written: Written,
}

/// One way for a beginning to go on.
struct Step {
    /// Its place in the list of beginnings.
    parent: usize,
    number: usize,
    log: f32,
    total: f32,
}

/// Equal scores keep their order, as in the original.
fn best_first(candidates: &mut [Candidate]) {
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
}

/// Turns scores into the logarithms of chances.
fn log_softmax(scores: &[f32]) -> Vec<f32> {
    let whole = log_of_sum(scores);
    let mut logs = Vec::with_capacity(scores.len());
    for score in scores {
        logs.push(score - whole);
    }
    logs
}

/// Adds up chances that are given as logarithms. Taking the largest out first keeps the
/// numbers from becoming too big or too small for 32 bits.
fn log_of_sum(logs: &[f32]) -> f32 {
    let mut largest = f32::NEG_INFINITY;
    for log in logs {
        largest = largest.max(*log);
    }
    if largest == f32::NEG_INFINITY {
        return largest;
    }
    let mut sum = 0.0_f32;
    for log in logs {
        sum += (log - largest).exp();
    }
    largest + sum.ln()
}

/// Mixes the second opinion into the scores, and sorts again. `frames` are the CTC head's scores.
pub fn rank(mut candidates: Vec<Candidate>, frames: &[Vec<f32>]) -> Vec<Candidate> {
    let mut logs = Vec::with_capacity(frames.len());
    for frame in frames {
        logs.push(log_softmax(frame));
    }
    for candidate in &mut candidates {
        let mut loss = CTC_WORST;
        // The original gives an empty answer the worst opinion too.
        if !candidate.numbers.is_empty() {
            loss = loss.min(f64::from(ctc_loss(&logs, &candidate.numbers)));
        }
        candidate.score = (1.0 - CTC_SHARE) * candidate.score - CTC_SHARE * loss;
    }
    best_first(&mut candidates);
    candidates
}

/// Minus the logarithm of the chance that the CTC head writes these tokens, in any timing.
fn ctc_loss(logs: &[Vec<f32>], numbers: &[usize]) -> f32 {
    // The CTC head writes one token per frame. Repeats count once, unless there is padding
    // between them, and padding isn't written down. So "x x _ y" and "x _ _ y" both say "x y".
    // The steps through an answer are: maybe padding, token, maybe padding, token, and so on.
    let mut steps = vec![PAD];
    for number in numbers {
        steps.push(*number);
        steps.push(PAD);
    }
    // For each step, the logarithm of the chance of being there after the frames so far.
    let mut before = vec![f32::NEG_INFINITY; steps.len()];
    for (time, frame) in logs.iter().enumerate() {
        let mut now = Vec::with_capacity(steps.len());
        for (at, number) in steps.iter().enumerate() {
            let arrived = if time == 0 {
                // A line begins with padding or with its first token.
                if at < 2 {
                    0.0
                } else {
                    f32::NEG_INFINITY
                }
            } else {
                let mut ways = vec![before[at]];
                if at >= 1 {
                    ways.push(before[at - 1]);
                }
                // The padding between two different tokens may be skipped.
                if at >= 2 && *number != PAD && *number != steps[at - 2] {
                    ways.push(before[at - 2]);
                }
                log_of_sum(&ways)
            };
            now.push(arrived + frame[*number]);
        }
        before = now;
    }
    // It may end on the last token or on the padding after it.
    -log_of_sum(&before[before.len().saturating_sub(2)..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: usize = 3;
    const B: usize = 4;

    /// A pretend network that only looks at how many tokens there are. Each row holds the
    /// chances of the five tokens. The last row is used from then on.
    fn script(rows: &[[f32; 5]]) -> Result<Vec<Candidate>, String> {
        search(0, |_, &place| {
            let mut scores = Vec::new();
            for chance in rows[place.min(rows.len() - 1)] {
                scores.push(chance.ln());
            }
            Ok((scores, place + 1))
        })
    }

    #[test]
    fn stops_a_network_that_never_ends() {
        let mut calls = 0;
        let found = search((), |_, _| {
            calls += 1;
            Ok((vec![0.0, 0.0, f32::MIN, 2.0, 1.0], ()))
        })
        .unwrap();
        assert!(calls <= MOST * WIDTH);
        assert_eq!(found.len(), WIDTH);
        for candidate in &found {
            assert!(!candidate.ended);
            assert_eq!(candidate.numbers.len(), MOST);
            assert_eq!(candidate.chances.len(), MOST);
        }
        assert_eq!(found[0].numbers, [A; MOST]);
    }

    #[test]
    fn an_answer_can_be_empty() {
        let found = script(&[[0.0, 0.0, 0.9, 0.1, 0.0], [0.0, 0.0, 1.0, 0.0, 0.0]]).unwrap();
        assert_eq!(found[0].numbers, [0; 0]);
        assert!(found[0].ended);
        assert!((found[0].chances[0] - 0.9).abs() < 1e-6);
        assert_eq!(found[1].numbers, [A]);
    }

    #[test]
    fn never_writes_the_pad_or_start_token() {
        let found = script(&[[0.5, 0.3, 0.0, 0.1, 0.1], [0.5, 0.3, 0.1, 0.1, 0.0]]).unwrap();
        assert!(!found.is_empty());
        for candidate in &found {
            assert!(candidate.ended);
            assert!(!candidate.numbers.is_empty());
            for number in &candidate.numbers {
                assert!(*number == A || *number == B, "{candidate:?}");
            }
        }
        // Their chances aren't handed to the other tokens.
        assert!((found[0].chances[0] - 0.1).abs() < 1e-6);
    }

    #[test]
    fn a_network_with_no_other_tokens_gives_an_empty_answer() {
        let found = search((), |_, _| Ok((vec![5.0, 5.0, 1.0], ()))).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].numbers, [0; 0]);
        assert!(found[0].ended);
    }

    #[test]
    fn finds_a_better_answer_behind_a_worse_first_token() {
        // A is the better start, but B leads to a sure end.
        let found = search(A, |token, _| {
            let chances = match token {
                START => [0.0, 0.0, 0.0, 0.6, 0.4],
                A => [0.0, 0.0, 0.3, 0.35, 0.35],
                _ => [0.0, 0.0, 1.0, 0.0, 0.0],
            };
            let mut scores = Vec::new();
            for chance in chances {
                scores.push(f32::ln(chance));
            }
            Ok((scores, token))
        })
        .unwrap();
        assert_eq!(found[0].numbers, [B]);
        assert!((found[0].score - f64::ln(0.4)).abs() < 1e-6);
    }

    #[test]
    fn passes_on_a_problem() {
        assert_eq!(search((), |_, _| Err("broken".into())).unwrap_err(), "broken");
    }

    fn logs(rows: &[[f32; 3]]) -> Vec<Vec<f32>> {
        let mut result = Vec::new();
        for row in rows {
            let mut line = Vec::new();
            for chance in row {
                line.push(chance.ln());
            }
            result.push(line);
        }
        result
    }

    #[test]
    fn ctc_adds_up_every_timing() {
        // Tokens 1 and 2, and 0 for nothing new.
        let two = logs(&[[0.5, 0.3, 0.2], [0.1, 0.6, 0.3]]);
        // "1" is written as 1 1, 1 0 or 0 1.
        let one: f32 = 0.3 * 0.6 + 0.3 * 0.1 + 0.5 * 0.6;
        assert!((ctc_loss(&two, &[1]) + one.ln()).abs() < 1e-6);
        // "1 2" has only one timing.
        assert!((ctc_loss(&two, &[1, 2]) + (0.3_f32 * 0.3).ln()).abs() < 1e-6);
        // Without a gap, 1 1 would be read as a single 1, so this needs three frames.
        assert_eq!(ctc_loss(&two, &[1, 1]), f32::INFINITY);
        let three = logs(&[[0.5, 0.3, 0.2], [0.1, 0.6, 0.3], [0.2, 0.7, 0.1]]);
        assert!((ctc_loss(&three, &[1, 1]) + (0.3_f32 * 0.1 * 0.7).ln()).abs() < 1e-6);
        assert_eq!(ctc_loss(&two, &[1, 2, 1]), f32::INFINITY);
    }

    #[test]
    fn the_second_opinion_can_change_the_order() {
        let candidate = |numbers: &[usize], score: f64| Candidate {
            numbers: numbers.to_vec(),
            chances: vec![1.0; numbers.len() + 1],
            score,
            ended: true,
        };
        // The CTC head is almost sure of token 2.
        let frames = vec![vec![0.0, 0.0, 9.0]];
        let found = rank(vec![candidate(&[1], -1.0), candidate(&[2], -1.5), candidate(&[], -0.5)], &frames);
        assert_eq!(found[0].numbers, [2]);
        assert_eq!(found[1].numbers, [1]);
        // An empty answer gets the worst opinion, as in the original.
        assert_eq!(found[2].numbers, [0; 0]);
        assert!((found[2].score - (0.7 * -0.5 - 0.3 * 200.0)).abs() < 1e-9);
    }
}
