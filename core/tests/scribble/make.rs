//! Makes scribbles, and the writing and drawing that looks most like them. They differ in size, angle,
//! speed and wobble. No person drew them.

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

/// Scribbles out everything in the box (left, top, right, bottom), as a hurried person would.
///
/// With 5 passes or fewer it's ordinary ink on purpose, so each of these has 6 or more.
///
/// The gap between passes is `closest` to `widest` times their length, but never less than 1.5 points.
pub fn scribble(dice: &mut Dice, area: [f64; 4], closest: f64, widest: f64) -> Vec<Moment> {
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
    // Short passes lie closer together than long ones.
    let gap = (reach * dice.between(closest, widest)).clamp(150.0, 600.0);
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
    moments
}

// ---------- writing and drawing that isn't a scribble ----------

/// A place in whole points.
pub type Place = (f64, f64);

/// Something that is drawn over older ink, and that ink.
pub struct Drawing {
    pub new: Vec<Moment>,
    pub old: Vec<Vec<Moment>>,
}

/// One thing that people draw over older ink: a "wave", "coil", "spring" or "underline", or else a
/// joined word such as "mm". The dice choose its size, speed and shape.
pub fn drawing(dice: &mut Dice, kind: &str) -> Drawing {
    let (new, mut old, mut speed) = match kind {
        "wave" | "coil" => over_an_axis(dice, kind),
        "spring" => spring(dice),
        "underline" => underline(dice),
        word => letters(dice, word),
    };
    // Nobody writes quite level.
    let tilt = dice.between(-0.1, 0.1);
    let rate = [60.0, 120.0, 240.0][dice.between(0.0, 2.999) as usize];
    // Slow, ordinary and quick hands.
    speed *= dice.between(0.5, 1.5);
    let mut inks = vec![];
    for places in &mut old {
        turn(places, tilt);
        inks.push(by_hand(dice, places, 150.0, rate, 0.1));
    }
    let mut new = new;
    turn(&mut new, tilt);
    let wobble = dice.between(0.0, 0.5);
    Drawing { new: by_hand(dice, &new, speed, rate, wobble), old: inks }
}

fn turn(places: &mut [Place], angle: f64) {
    for place in places {
        *place = (
            300.0 + place.0 * angle.cos() - place.1 * angle.sin(),
            300.0 + place.0 * angle.sin() + place.1 * angle.cos(),
        );
    }
}

/// These places as a pen at this speed (points a second) measures them this often a second.
fn by_hand(dice: &mut Dice, places: &[Place], speed: f64, rate: f64, wobble: f64) -> Vec<Moment> {
    let starts = (dice.between(0.0, 6.0), dice.between(0.0, 6.0));
    let mut moments = vec![];
    let mut measure = |place: Place| {
        let time = moments.len() as f64 * 1000.0 / rate;
        let x = place.0 + wobble * (time / 130.0 + starts.0).sin();
        let y = place.1 + wobble * (time / 170.0 + starts.1).cos();
        moments.push((x * 100.0, y * 100.0, time));
    };
    measure(places[0]);
    let step = speed / rate;
    let mut until_next = step;
    for pair in places.windows(2) {
        let (x, y) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
        let long = (x * x + y * y).sqrt();
        let mut at = until_next;
        while at <= long {
            measure((pair[0].0 + x * at / long, pair[0].1 + y * at / long));
            at += step;
        }
        until_next = at - long;
    }
    moments
}

/// A joined word over older writing of about its size. The writing is 6 to 24 points tall
/// (2 to 8 mm), and each arch is 0.35 to 0.9 times as wide as it is tall.
fn letters(dice: &mut Dice, word: &str) -> (Vec<Place>, Vec<Vec<Place>>, f64) {
    let tall = dice.between(6.0, 24.0);
    let wide = tall * dice.between(0.35, 0.9);
    let is_plain = dice.between(0.0, 1.0) < 0.5;
    let lean = dice.between(-0.05, 0.35);
    let mut new = vec![];
    let mut x = 0.0;
    if dice.between(0.0, 1.0) < 0.5 {
        new.push((-0.3 * tall, -0.1 * tall));
    }
    for letter in word.chars() {
        let mut arches = 2;
        if letter == 'n' || letter == 'l' {
            arches = 1;
        }
        if letter == 'u' {
            // Down into the bowl, and up again.
            new.push((x, -tall));
            for i in 0..=16 {
                let angle = PI * (1.0 - i as f64 / 16.0);
                new.push((x + wide / 2.0 + wide / 2.0 * angle.cos(), -0.45 * tall + 0.45 * tall * angle.sin()));
            }
            new.extend([(x + wide, -tall), (x + wide, 0.0)]);
            x += wide * dice.between(1.2, 1.6);
            continue;
        }
        if letter == 'l' {
            // A loop that is twice as tall.
            for i in 0..=30 {
                let part = i as f64 / 30.0;
                let height = (1.0 - (part * 2.0 * PI).cos()) * tall;
                new.push((x + wide * (part - 0.45 * (part * 2.0 * PI).sin()), -height));
            }
            x += wide;
            continue;
        }
        if letter == 'w' {
            for _ in 0..2 {
                let one = wide * dice.between(0.85, 1.15);
                new.extend([(x, -tall), (x + one / 2.0, 0.0), (x + one, -tall)]);
                x += one;
            }
            x += wide * dice.between(0.0, 0.3);
            continue;
        }
        // m and n. Some go back up each stem, and some just make waves.
        if !is_plain {
            new.extend([(x, -tall * dice.between(0.9, 1.05)), (x, 0.0)]);
        }
        for _ in 0..arches {
            let one = wide * dice.between(0.85, 1.15);
            for i in 0..=16 {
                let part = i as f64 / 16.0;
                if is_plain {
                    new.push((x + one * part, -tall * (1.0 - (part * 2.0 * PI).cos()) / 2.0));
                } else {
                    let angle = PI * (1.0 - part);
                    new.push((x + one / 2.0 + one / 2.0 * angle.cos(), -tall * (0.55 + 0.42 * angle.sin())));
                }
            }
            x += one;
            new.push((x, 0.0));
        }
        // On to the next letter.
        x += wide * dice.between(0.3, 0.9);
    }
    for place in &mut new {
        place.0 -= place.1 * lean;
    }

    let mut old = vec![];
    match dice.between(0.0, 3.999) as usize {
        0 => {
            // One line through the word, such as a fraction bar that was in the way.
            let (height, past) = (-tall * dice.between(0.25, 0.75), x * dice.between(0.0, 0.3));
            old.push(vec![(-past, height), (x + past, height)]);
        }
        1 => {
            // x + 1, as large as the word.
            let size = (x / 31.0, tall / 14.0);
            let strokes: [&[Place]; 5] = [
                &[(0.0, 4.0), (9.0, 14.0)],
                &[(9.0, 4.0), (0.0, 14.0)],
                &[(14.0, 9.0), (23.0, 9.0)],
                &[(18.5, 4.5), (18.5, 13.5)],
                &[(28.0, 3.0), (31.0, 0.0), (31.0, 14.0)],
            ];
            for stroke in strokes {
                let mut places = vec![];
                for place in stroke {
                    places.push((place.0 * size.0, place.1 * size.1 - tall));
                }
                old.push(places);
            }
        }
        2 => {
            // A row of crosses.
            let mut left = 0.0;
            while left < x {
                old.push(vec![(left, -0.9 * tall), (left + 0.6 * tall, -0.1 * tall)]);
                old.push(vec![(left + 0.6 * tall, -0.9 * tall), (left, -0.1 * tall)]);
                left += 0.9 * tall;
            }
        }
        _ => {
            // Short strokes: minus signs and ones.
            let mut left = 0.1 * tall;
            while left < x {
                old.push(vec![(left, -0.5 * tall), (left + 0.5 * tall, -0.5 * tall)]);
                old.push(vec![(left + 0.8 * tall, -0.85 * tall), (left + 0.8 * tall, -0.15 * tall)]);
                left += 1.1 * tall;
            }
        }
    }
    (new, old, 130.0)
}

/// A wave or a coil along an axis that is as long as it or longer, often with tick marks. Each half of
/// a wave is 0.15 to 0.8 times as wide as the wave is tall.
fn over_an_axis(dice: &mut Dice, kind: &str) -> (Vec<Place>, Vec<Vec<Place>>, f64) {
    let turns = dice.between(3.0, 12.0);
    let tall = dice.between(10.0, 50.0);
    let mut wide = turns * 2.0 * tall * dice.between(0.15, 0.8);
    let mut loops = 0.0;
    let mut fades = 0.0;
    if kind == "coil" {
        // Each loop moves on by 0.2 to 0.8 times its height, and is round or narrow.
        wide = turns * tall * dice.between(0.2, 0.8);
        loops = tall * dice.between(0.1, 0.5);
    } else if dice.between(0.0, 1.0) < 0.3 {
        fades = dice.between(0.3, 0.9);
    }
    let mut new = vec![];
    for i in 0..=900 {
        let part = i as f64 / 900.0;
        let angle = part * turns * 2.0 * PI;
        new.push((wide * part + loops * angle.cos(), -angle.sin() * tall / 2.0 * (1.0 - fades * part)));
    }
    let past = (wide * dice.between(0.0, 0.1), wide * dice.between(0.0, 0.4));
    let mut old = vec![vec![(-past.0, 0.0), (wide + past.1, 0.0)]];
    if dice.between(0.0, 1.0) < 0.5 {
        old.push(vec![(0.0, -0.7 * tall), (0.0, 0.7 * tall)]);
    }
    if dice.between(0.0, 1.0) < 0.6 {
        let ticks = dice.between(3.0, 12.0).round();
        for i in 1..=ticks as usize {
            let x = wide * i as f64 / ticks;
            old.push(vec![(x, -2.5), (x, 2.5)]);
        }
    }
    (new, old, 170.0)
}

/// A spring or a resistor in a physics drawing, over the wire or over a few short strokes.
fn spring(dice: &mut Dice) -> (Vec<Place>, Vec<Vec<Place>>, f64) {
    let passes = dice.between(6.0, 20.0).round();
    let tall = dice.between(8.0, 30.0);
    let wide = passes * tall * dice.between(0.15, 0.5);
    let wire = dice.between(0.0, 0.3) * wide;
    let mut new = vec![(-wire, 0.0), (0.0, 0.0)];
    for i in 0..passes as usize {
        let mut y = tall / 2.0;
        if i % 2 == 0 {
            y = -tall / 2.0;
        }
        new.push((wide * (i as f64 + 0.5) / passes, y));
    }
    new.extend([(wide, 0.0), (wide + wire, 0.0)]);
    let mut old = vec![];
    if dice.between(0.0, 1.0) < 0.5 {
        old.push(vec![(-wire, 0.0), (wide + wire, 0.0)]);
    } else {
        for i in 0..4 {
            let x = wide * (i as f64 + 0.3) / 4.0;
            old.push(vec![(x, -0.3 * tall), (x + 0.4 * tall, 0.3 * tall)]);
        }
    }
    (new, old, 170.0)
}

/// Going over an underline 5 to 12 times, to make it bold. It stays within 1.5 points of the line.
fn underline(dice: &mut Dice) -> (Vec<Place>, Vec<Vec<Place>>, f64) {
    let wide = dice.between(12.0, 200.0);
    let passes = dice.between(5.0, 12.0).round() as usize;
    let loose = dice.between(0.2, 1.5);
    let mut new = vec![];
    for i in 0..=passes {
        let mut x = wide;
        if i % 2 == 0 {
            x = 0.0;
        }
        new.push((x + dice.between(-2.0, 2.0), dice.between(-loose, loose)));
    }
    let mut old = vec![vec![(0.0, 0.0), (wide, 0.0)]];
    // The word above it, close to the line.
    let mut left = 0.0;
    while left + 9.0 < wide {
        old.push(vec![(left, -13.0), (left + 9.0, -2.0)]);
        old.push(vec![(left + 9.0, -13.0), (left, -2.0)]);
        left += 13.0;
    }
    (new, old, 300.0)
}
