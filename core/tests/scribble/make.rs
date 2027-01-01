//! Makes scribbles that differ in size, angle, speed, passes and wobble. No person drew them.

use std::f64::consts::PI;

/// A place in hundredths of a point, and when the pen was there in milliseconds.
pub type Moment = (f64, f64, f64);

/// Numbers that look random but are the same every time.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// A number from `low` up to `high`.
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }
}

/// A scribble and how it was made.
pub struct Made {
    pub moments: Vec<Moment>,
    pub passes: usize,
    pub angle: f64,
}

/// Scribbles out everything in the box (left, top, right, bottom), as a hurried person would.
///
/// With 5 passes or fewer it's ordinary ink on purpose, so each of these has 6 or more.
pub fn scribble(dice: &mut Dice, area: [f64; 4]) -> Made {
    let (width, height) = (area[2] - area[0], area[3] - area[1]);
    let center = ((area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0);
    // The direction of the passes. Words are crossed out up and down, or along their length. That's
    // the only quick way for a long one.
    // The second direction is the way the scribble moves on, and for a word that's along it.
    let is_long = width > height * 2.0;
    let mut angle = dice.between(0.0, PI);
    if is_long && (width > 15_000.0 || dice.between(0.0, 1.0) < 0.3) {
        angle = dice.between(-0.06, 0.06);
    } else if is_long {
        angle = dice.between(PI * 0.3, PI * 0.7);
    }
    let along = (angle.cos(), angle.sin());
    let mut side = (-angle.sin(), angle.cos());
    // The box as seen from there.
    let mut reach = width * along.0.abs() + height * along.1.abs();
    let mut across = width * side.0.abs() + height * side.1.abs();
    if is_long && angle > 0.1 {
        side = (1.0, 0.0);
        reach = height / angle.sin();
        across = width + height * (angle.cos() / angle.sin()).abs();
    }
    // Most people go a little past the ink, and nobody makes tiny scribbles.
    reach = (reach + dice.between(200.0, 900.0)).max(1200.0);
    across += dice.between(200.0, 800.0);
    // No two passes end at the same height.
    let ragged = (reach * 0.1).min(300.0);
    // Short passes lie closer together than long ones. Looser than this it looks like a spring, or
    // an m with a curl at each end, and stays ink on purpose.
    let gap = (reach * dice.between(0.08, 0.33)).clamp(150.0, 600.0);
    let passes = ((across / gap).round() as usize).clamp(6, 30);
    // Some go over it and back again.
    let returns = passes >= 10 && dice.between(0.0, 1.0) < 0.3;

    // A pass takes a little longer if it's long. Nobody keeps exactly the same pace.
    let pace = dice.between(75.0, 150.0) + reach / 100.0 * dice.between(0.2, 0.5);
    let wobble = dice.between(0.0, 120.0);
    let roundness = dice.between(0.0, 1.0);
    let wave = (dice.between(0.3, 1.1), dice.between(0.0, 6.0));
    let mut every = 8.3;
    if dice.between(0.0, 1.0) < 0.5 {
        every = 4.2;
    }

    let mut moments = vec![];
    let mut time = 0.0;
    let mut from = -reach / 2.0 + dice.between(-ragged, ragged);
    for pass in 0..passes {
        let mut sign = -1.0;
        if pass % 2 == 0 {
            sign = 1.0;
        }
        let to = sign * reach / 2.0 + dice.between(-ragged, ragged);
        let takes = pace * dice.between(0.8, 1.25);
        let steps = (takes / every).ceil() as usize;
        for step in 0..steps {
            let part = step as f64 / steps as f64;
            // The pen slows down at each end. How much decides if the turn is sharp or round.
            let eased = part * (1.0 - roundness) + (1.0 - (part * PI).cos()) / 2.0 * roundness;
            let mut progress = (pass as f64 + part) / passes as f64;
            if returns {
                progress = 1.0 - (progress * 2.0 - 1.0).abs();
            }
            let beat = time / 100.0 * wave.0 + wave.1;
            let a = from + (to - from) * eased + wobble * beat.sin();
            let b = (progress - 0.5) * across + wobble * (beat * 1.7).cos();
            moments.push((center.0 + a * along.0 + b * side.0, center.1 + a * along.1 + b * side.1, time));
            time += takes / steps as f64;
        }
        from = to;
    }
    Made { moments, passes, angle }
}
