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
    let _ = (nothing, &mut next);
    Ok(Vec::new())
}

/// Mixes the second opinion into the scores, and sorts again. `frames` are the CTC head's scores.
pub fn rank(mut candidates: Vec<Candidate>, frames: &[Vec<f32>]) -> Vec<Candidate> {
    let _ = frames;
    candidates.clear();
    candidates
}

/// Minus the logarithm of the chance that the CTC head writes these tokens, in any timing.
fn ctc_loss(logs: &[Vec<f32>], numbers: &[usize]) -> f32 {
    let _ = (logs, numbers);
    0.0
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
