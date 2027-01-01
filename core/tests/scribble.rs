//! Scribble to erase: a quick scribble takes the ink under it, and everything else keeps its ink.
//!
//! Every drawing here was made up in code. No person drew them.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::time::{Duration, Instant};

use nibla_core::{Channel, Entry, Stroke, Uuid, erase};

// `lib.rs` doesn't list this file yet. It finds `Stroke` and `erase` through the lines above.
#[path = "../src/scribble.rs"]
mod scribble;

#[path = "scribble/make.rs"]
mod make;

use make::{Dice, Moment};
use scribble::erased_by;

const NOTHING: [Uuid; 0] = [];

/// A place in whole points, which are easier to picture than hundredths.
type Place = (f64, f64);

fn pen(moments: &[Moment]) -> Stroke {
    let (mut x, mut y, mut t) = (vec![], vec![], vec![]);
    for moment in moments {
        x.push(moment.0.round() as i64);
        y.push(moment.1.round() as i64);
        t.push(moment.2.round() as i64);
    }
    Stroke {
        id: Uuid::new_v4(),
        tool: "pen".into(),
        color: "#1a1a1aff".into(),
        width: 140,
        dash: "solid".into(),
        start: 1_798_390_832_800,
        points: BTreeMap::from([(Channel::X, x), (Channel::Y, y), (Channel::T, t)]),
    }
}

/// A stroke with straight sides through these places, drawn at this many points a second.
fn at_speed(speed: f64, places: &[Place]) -> Stroke {
    let mut moments = vec![(places[0].0 * 100.0, places[0].1 * 100.0, 0.0)];
    let mut time = 0.0;
    for pair in places.windows(2) {
        let (x, y) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
        let takes = (x * x + y * y).sqrt() / speed * 1000.0;
        let steps = (takes / 4.0).ceil().max(1.0);
        for step in 1..=steps as usize {
            let part = step as f64 / steps;
            moments.push(((pair[0].0 + x * part) * 100.0, (pair[0].1 + y * part) * 100.0, time + takes * part));
        }
        time += takes;
    }
    pen(&moments)
}

/// As quick as a hurried scribble, so only the shape and the ink under it can keep it from being one.
fn quick(places: &[Place]) -> Stroke {
    at_speed(250.0, places)
}

/// Part of an ellipse. Angles are in turns, and a whole circle is 1.
fn arc(center: Place, across: f64, down: f64, from: f64, to: f64) -> Vec<Place> {
    let mut places = vec![];
    for i in 0..=60 {
        let angle = (from + (to - from) * i as f64 / 60.0) * TAU;
        places.push((center.0 + across * angle.cos(), center.1 + down * angle.sin()));
    }
    places
}

/// Goes back and forth between the lines y = top and y = bottom, from x = left to x = right.
fn zigzag(left: f64, top: f64, right: f64, bottom: f64, passes: usize) -> Vec<Place> {
    let mut places = vec![];
    for i in 0..=passes {
        let mut y = bottom;
        if i % 2 == 0 {
            y = top;
        }
        places.push((left + (right - left) * i as f64 / passes as f64, y));
    }
    places
}

/// "x + 1" about 14 points tall, with its top left corner here. 5 strokes.
fn term(left: f64, top: f64) -> Vec<Stroke> {
    let places: [&[Place]; 5] = [
        &[(0.0, 4.0), (9.0, 14.0)],
        &[(9.0, 4.0), (0.0, 14.0)],
        &[(14.0, 9.0), (23.0, 9.0)],
        &[(18.5, 4.5), (18.5, 13.5)],
        &[(28.0, 3.0), (31.0, 0.0), (31.0, 14.0)],
    ];
    let mut strokes = vec![];
    for one in places {
        let mut moved = vec![];
        for place in one {
            moved.push((place.0 + left, place.1 + top));
        }
        strokes.push(quick(&moved));
    }
    strokes
}

fn items(strokes: &[Stroke]) -> Vec<Entry> {
    let mut items = vec![];
    for stroke in strokes {
        items.push(stroke.to_entry().unwrap());
    }
    items
}

fn ids(strokes: &[Stroke]) -> Vec<Uuid> {
    let mut ids = vec![];
    for stroke in strokes {
        ids.push(stroke.id);
    }
    ids
}

#[track_caller]
fn keeps(stroke: &Stroke, ink: &[Stroke]) {
    assert_eq!(erased_by(stroke, &items(ink)), NOTHING, "ink was lost");
}

#[track_caller]
fn takes(stroke: &Stroke, ink: &[Stroke]) {
    assert_eq!(erased_by(stroke, &items(ink)), ids(ink));
}

/// Every stroke here is drawn right over old writing, in many sizes and proportions.
/// So the shape alone must save what is under it.
#[track_caller]
fn keeps_what_is_under(name: &str, shape: &[Place]) {
    for wide in [6.0, 12.0, 20.0, 34.0, 60.0] {
        for tall in [10.0, 16.0, 30.0, 50.0] {
            let mut places = vec![];
            for place in shape {
                places.push((100.0 + place.0 * wide, 100.0 + place.1 * tall));
            }
            let (right, bottom) = (100.0 + wide, 100.0 + tall);
            let mut ink = vec![
                quick(&[(100.0, 100.0), (right, bottom)]),
                quick(&[(right, 100.0), (100.0, bottom)]),
                quick(&[(100.0, (100.0 + bottom) / 2.0), (right, (100.0 + bottom) / 2.0)]),
                quick(&[((100.0 + right) / 2.0, 100.0), ((100.0 + right) / 2.0, bottom)]),
            ];
            ink.extend(term(right / 2.0 + 34.0, bottom / 2.0 + 43.0));
            assert_eq!(erased_by(&quick(&places), &items(&ink)), NOTHING, "{name}, {wide} by {tall}");
        }
    }
}

// ---------- a scribble takes ink ----------

#[test]
fn a_quick_scribble_takes_what_is_under_it() {
    let ink = term(100.0, 100.0);
    takes(&quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11)), &ink);
}

#[test]
fn back_and_forth_along_the_term_works_too() {
    let mut places = vec![];
    for i in 0..9 {
        let mut x = 134.0;
        if i % 2 == 0 {
            x = 97.0;
        }
        places.push((x, 98.0 + i as f64 * 2.2));
    }
    takes(&quick(&places), &term(100.0, 100.0));
}

#[test]
fn only_covered_strokes_go_and_they_keep_the_order_of_the_page() {
    let mut ink = term(100.0, 100.0);
    let near = term(150.0, 100.0);
    let fraction_bar = quick(&[(90.0, 117.0), (190.0, 117.0)]);
    let gone = ids(&ink);
    ink.splice(2..2, near);
    ink.insert(0, fraction_bar);
    assert_eq!(erased_by(&quick(&zigzag(98.0, 98.0, 134.0, 118.0, 11)), &items(&ink)), gone);
}

#[test]
fn a_scribble_in_the_page_does_not_name_itself() {
    let mut ink = term(100.0, 100.0);
    let gone = ids(&ink);
    let scribble = quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11));
    ink.push(scribble.clone());
    assert_eq!(erased_by(&scribble, &items(&ink)), gone);
}

#[test]
fn a_dot_goes_with_the_rest() {
    // 3.5, and the scribble passes on both sides of the point without touching it.
    let mut three = arc((104.0, 103.5), 4.0, 3.5, -0.4, 0.25);
    three.extend(arc((104.0, 110.5), 4.0, 3.5, -0.25, 0.4));
    let five = [(122.0, 100.0), (116.0, 100.0), (116.0, 106.0), (121.0, 107.0), (121.0, 113.0), (115.0, 114.0)];
    let ink = [quick(&three), quick(&[(111.9, 113.6), (112.1, 113.6)]), quick(&five)];
    takes(&quick(&zigzag(99.0, 98.0, 124.0, 116.0, 7)), &ink);
}

#[test]
fn highlighter_under_a_scribble_goes_but_a_highlighter_never_scribbles() {
    let mut ink = term(100.0, 100.0);
    let mut band = quick(&[(101.0, 107.0), (131.0, 107.0)]);
    band.tool = "highlighter".into();
    band.width = 1600;
    ink.push(band);
    let mut scribble = quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11));
    takes(&scribble, &ink);
    scribble.tool = "highlighter".into();
    keeps(&scribble, &ink);
}

#[test]
fn far_from_the_first_page_nothing_changes() {
    let mut ink = term(100.0, 100.0);
    ink.push(quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11)));
    for stroke in &mut ink {
        for channel in [Channel::X, Channel::Y] {
            for value in stroke.points.get_mut(&channel).unwrap() {
                *value -= 999_000_000;
            }
        }
    }
    let scribble = ink.pop().unwrap();
    takes(&scribble, &ink);
}

// ---------- the edge cases of the card ----------

#[test]
fn a_capital_sigma_takes_nothing() {
    keeps_what_is_under("sigma", &[(1.0, 0.0), (0.0, 0.0), (0.6, 0.5), (0.0, 1.0), (1.0, 1.0)]);
    let hooked = [(1.0, 0.15), (1.0, 0.0), (0.0, 0.0), (0.5, 0.5), (0.0, 1.0), (1.0, 1.0), (1.0, 0.85)];
    keeps_what_is_under("sigma with hooks", &hooked);
}

#[test]
fn matrix_dots_take_nothing_and_stay_under_shading() {
    // Three dots, and each is a little jitter of the pen that turns many times.
    let mut ink = vec![];
    for i in 0..3 {
        ink.push(quick(&[(100.0 + i as f64 * 8.0, 100.0), (100.2 + i as f64 * 8.0, 100.1)]));
    }
    for center in [(100.0, 100.0), (108.0, 100.0), (116.0, 100.0)] {
        keeps(&quick(&zigzag(center.0 - 1.0, center.1 - 1.0, center.0 + 1.0, center.1 + 1.0, 14)), &ink);
        keeps(&quick(&arc(center, 1.5, 1.5, 0.0, 8.0)), &ink);
    }
    // The same dots in a big region that is shaded in one quick stroke.
    keeps(&quick(&zigzag(60.0, 70.0, 160.0, 130.0, 20)), &ink);
}

#[test]
fn hatching_takes_nothing() {
    // Line by line, each its own stroke.
    let mut ink = term(110.0, 110.0);
    for i in 0..14 {
        let x = 90.0 + i as f64 * 5.0;
        let line = quick(&[(x, 130.0), (x + 12.0, 100.0)]);
        keeps(&line, &ink);
        ink.push(line);
    }
    // In one quick stroke: a region with a label in it, and its edges.
    let label = term(150.0, 140.0);
    let mut ink = label;
    ink.push(quick(&[(100.0, 100.0), (240.0, 100.0), (240.0, 200.0), (100.0, 200.0), (100.0, 100.0)]));
    keeps(&quick(&zigzag(102.0, 102.0, 238.0, 198.0, 9)), &ink);
}

#[test]
fn a_word_crossed_out_on_purpose_stays() {
    let ink = term(100.0, 100.0);
    keeps(&quick(&[(97.0, 108.0), (136.0, 106.0)]), &ink);
    keeps(&quick(&[(97.0, 108.0), (136.0, 106.0), (97.0, 110.0)]), &ink);
    keeps(&quick(&[(97.0, 108.0), (136.0, 106.0), (97.0, 110.0), (136.0, 109.0)]), &ink);
    // A big X in one stroke, and a wavy line along the middle.
    keeps(&quick(&[(97.0, 98.0), (136.0, 116.0), (136.0, 98.0), (97.0, 116.0)]), &ink);
    keeps(&quick(&zigzag(97.0, 106.0, 136.0, 111.0, 12)), &ink);
    // A thick bar through it, drawn back and forth. The minus or plus under it must not go alone.
    let mut bar = vec![];
    for i in 0..8 {
        let mut x = 136.0;
        if i % 2 == 0 {
            x = 97.0;
        }
        bar.push((x, 107.0 + i as f64 * 0.6));
    }
    keeps(&quick(&bar), &ink);
}

#[test]
fn a_scribble_over_empty_paper_stays() {
    let scribble = quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11));
    keeps(&scribble, &[]);
    keeps(&scribble, &term(200.0, 100.0));
    keeps(&scribble, &term(100.0, 120.0));
}

// ---------- other things people draw ----------

#[test]
fn letters_take_nothing() {
    keeps_what_is_under("m", &[(0.0, 0.0), (0.0, 1.0), (0.25, 0.0), (0.5, 1.0), (0.75, 0.0), (1.0, 1.0)]);
    keeps_what_is_under("w", &[(0.0, 0.0), (0.25, 1.0), (0.5, 0.0), (0.75, 1.0), (1.0, 0.0)]);
    keeps_what_is_under("M", &[(0.0, 1.0), (0.0, 0.0), (0.5, 1.0), (1.0, 0.0), (1.0, 1.0)]);
    keeps_what_is_under("3", &[(0.0, 0.0), (1.0, 0.2), (0.3, 0.5), (1.0, 0.75), (0.0, 1.0)]);
    let flat = [(1.0, 0.0), (0.0, 0.15), (0.8, 0.3), (0.1, 0.5), (0.8, 0.6), (0.0, 0.8), (1.0, 0.95)];
    keeps_what_is_under("flat xi", &flat[..6]);
    // The whole letter is about as wide as it is half tall.
    let mut xi = vec![];
    for place in flat {
        xi.push((place.0 * 0.6, place.1));
    }
    for tall in [10.0, 16.0, 30.0, 50.0] {
        let mut places = vec![];
        for place in &xi {
            places.push((100.0 + place.0 * tall, 100.0 + place.1 * tall));
        }
        keeps(&quick(&places), &[quick(&[(100.0, 100.0), (100.0 + tall * 0.6, 100.0 + tall)])]);
    }
    let round_m = [
        vec![(0.0, 0.0), (0.0, 1.0)],
        arc((0.25, 0.3), 0.25, 0.3, 0.5, 1.0),
        vec![(0.5, 1.0)],
        arc((0.75, 0.3), 0.25, 0.3, 0.5, 1.0),
        vec![(1.0, 1.0)],
    ];
    keeps_what_is_under("round m", &round_m.concat());
}

#[test]
fn an_m_with_a_curl_at_each_end_takes_nothing() {
    // The curls make it turn back as often as a short scribble. Only its looser passes tell them apart.
    for size in [0.8, 1.0, 1.5, 2.0] {
        let tall = 14.0 * size;
        let m = zigzag(99.0, 99.0, 99.0 + tall * 1.8, 99.0 + tall, 6);
        keeps(&quick(&m), &term(100.0, 100.0));
    }
}

#[test]
fn a_square_root_and_an_integral_take_nothing() {
    keeps_what_is_under("root", &[(0.0, 0.6), (0.1, 0.5), (0.2, 1.0), (0.35, 0.0), (1.0, 0.0), (1.0, 0.1)]);
    let mut integral = arc((0.75, 0.15), 0.25, 0.15, 0.0, -0.5);
    integral.extend(arc((0.25, 0.85), 0.25, 0.15, 0.0, 0.5));
    keeps_what_is_under("integral", &integral);
}

#[test]
fn slow_shading_takes_nothing() {
    let ink = term(100.0, 100.0);
    let shading = zigzag(98.0, 98.0, 134.0, 116.0, 11);
    takes(&quick(&shading), &ink);
    for speed in [5.0, 20.0, 40.0, 60.0] {
        keeps(&at_speed(speed, &shading), &ink);
    }
    // Long passes can be fast and still be careful shading.
    let word = quick(&[(100.0, 100.0), (300.0, 110.0)]);
    let mut wide = vec![];
    for i in 0..9 {
        let mut x = 302.0;
        if i % 2 == 0 {
            x = 98.0;
        }
        wide.push((x, 98.0 + i as f64 * 1.8));
    }
    takes(&at_speed(1000.0, &wide), std::slice::from_ref(&word));
    keeps(&at_speed(500.0, &wide), &[word]);
}

#[test]
fn a_box_or_ring_around_an_answer_takes_nothing() {
    let ink = term(100.0, 100.0);
    let corners = [(95.0, 95.0), (137.0, 95.0), (137.0, 119.0), (95.0, 119.0)];
    let mut places = vec![];
    for i in 0..=20 {
        places.push(corners[i % 4]);
        // Once around is the usual. Going over it again and again still isn't scribbling.
        if i >= 4 {
            keeps(&quick(&places), &ink);
        }
    }
    for turns in 1..8 {
        keeps(&quick(&arc((116.0, 107.0), 24.0, 14.0, 0.0, turns as f64)), &ink);
        // So tight that it runs through the writing.
        keeps(&quick(&arc((116.0, 107.0), 13.0, 8.0, 0.0, turns as f64)), &ink);
    }
}

#[test]
fn a_resistor_and_a_spring_keep_the_drawing_around_them() {
    let mut ink = vec![
        quick(&[(20.0, 100.0), (100.0, 100.0)]),                // the wire before it
        quick(&[(150.0, 100.0), (220.0, 100.0)]),               // and after it
        quick(&[(100.0, 60.0), (100.0, 140.0)]),                // a wall
        quick(&[(150.0, 90.0), (170.0, 90.0), (170.0, 110.0)]), // part of a block
    ];
    ink.extend(term(115.0, 78.0));
    let mut resistor = vec![(95.0, 100.0), (100.0, 100.0)];
    resistor.extend(zigzag(102.0, 94.0, 148.0, 106.0, 9));
    resistor.extend([(150.0, 100.0), (156.0, 100.0)]);
    keeps(&quick(&resistor), &ink);
    let mut spring = vec![];
    for i in 0..=400 {
        let angle = i as f64 / 400.0 * 9.0 * TAU;
        spring.push((104.0 + i as f64 / 9.0 + 4.0 * angle.cos(), 100.0 + 7.0 * angle.sin()));
    }
    keeps(&quick(&spring), &ink);
    // A spring or resistor drawn over one long line, such as a wire or an axis.
    let axis = [quick(&[(60.0, 100.0), (200.0, 100.0)])];
    keeps(&quick(&resistor), &axis);
    keeps(&quick(&spring), &axis);
}

#[test]
fn hatching_up_to_a_line_keeps_the_line() {
    // The ground or a wall in a physics drawing, hatched in one quick stroke that runs past it a little.
    for past in [0.0, 1.0, 2.0] {
        for tall in [12.0, 16.0, 24.0] {
            for passes in [6, 10, 16] {
                let hatching = zigzag(101.0, 100.0 - past, 160.0, 100.0 + tall - past, passes);
                keeps(&quick(&hatching), &[quick(&[(100.0, 100.0), (161.0, 100.0)])]);
                let mut beside_a_wall = vec![];
                for place in hatching {
                    beside_a_wall.push((place.1, place.0));
                }
                keeps(&quick(&beside_a_wall), &[quick(&[(100.0, 100.0), (100.0, 161.0)])]);
            }
        }
    }
    // The area between a curve and an axis.
    let curve = quick(&arc((130.0, 130.0), 30.0, 30.0, 0.55, 0.95));
    let axis = quick(&[(100.0, 130.0), (160.0, 130.0)]);
    let mut shading = vec![];
    for i in 0..=12 {
        let x = 104.0 + i as f64 * 4.3;
        let mut y = 131.0;
        if i % 2 == 0 {
            y = 129.0 - (900.0 - (x - 130.0) * (x - 130.0)).sqrt();
        }
        shading.push((x, y));
    }
    keeps(&quick(&shading), &[curve, axis]);
}

// ---------- broken or strange strokes ----------

#[test]
fn too_little_to_judge_takes_nothing() {
    let ink = term(100.0, 100.0);
    let good = quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11));
    takes(&good, &ink);

    keeps(&pen(&[(11_000.0, 11_000.0, 0.0)]), &ink);
    keeps(&pen(&[(11_000.0, 11_000.0, 0.0), (11_000.0, 11_000.0, 9.0)]), &ink);

    let count = good.points[&Channel::X].len();
    let mut times = vec![vec![], vec![0; count], vec![0; count - 1], vec![7; count]];
    let mut backward = good.points[&Channel::T].clone();
    backward[count / 2] = 0;
    times.push(backward);
    for time in times {
        let mut stroke = good.clone();
        stroke.points.insert(Channel::T, time);
        keeps(&stroke, &ink);
    }
    for channel in [Channel::X, Channel::Y, Channel::T] {
        let mut stroke = good.clone();
        stroke.points.remove(&channel);
        keeps(&stroke, &ink);
        stroke.points.insert(channel, vec![]);
        keeps(&stroke, &ink);
    }
}

#[test]
fn huge_numbers_take_nothing_and_never_crash() {
    // Places are whole numbers, so "not a number" can't be written down. Huge ones can.
    let ink = term(100.0, 100.0);
    let good = quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11));
    for channel in [Channel::X, Channel::Y, Channel::T] {
        for huge in [i64::MAX, i64::MIN, 1_000_000_001, -1_000_000_001] {
            for at in [0, 20, good.points[&channel].len() - 1] {
                let mut stroke = good.clone();
                stroke.points.get_mut(&channel).unwrap()[at] = huge;
                keeps(&stroke, &ink);
            }
        }
    }
    let mut everywhere = good.clone();
    for (i, x) in everywhere.points.get_mut(&Channel::X).unwrap().iter_mut().enumerate() {
        *x = -1_000_000_000;
        if i % 2 == 0 {
            *x = 1_000_000_000;
        }
    }
    keeps(&everywhere, &ink);
    let mut broad = good.clone();
    for width in [i64::MIN, 0, i64::MAX] {
        broad.width = width;
        keeps(&broad, &term(100.0, 120.0));
    }
}

#[test]
fn other_items_and_broken_strokes_are_skipped() {
    let ink = term(100.0, 100.0);
    let mut page = items(&ink);
    let typed = r#"{"kind":"typed","id":"6f0c1f5e-3c43-4a45-9a8b-5d4f6a1f0c11","x":10500,"y":10500}"#;
    page.push(Entry::parse(typed).unwrap());
    let broken = r#"{"kind":"stroke","id":"6f0c1f5e-3c43-4a45-9a8b-5d4f6a1f0c12","points":{}}"#;
    page.push(Entry::parse(broken).unwrap());
    assert_eq!(erased_by(&quick(&zigzag(98.0, 98.0, 134.0, 116.0, 11)), &page), ids(&ink));
}

#[test]
fn very_long_strokes_take_little_time() {
    let ink = term(100.0, 100.0);
    // A million points, which is more than an hour of writing.
    let mut moments = vec![];
    for i in 0..1_000_000 {
        let mut y = 40 - i % 40;
        if i % 40 < 20 {
            y = i % 40;
        }
        moments.push((9_800.0 + i as f64 / 300.0, 9_800.0 + y as f64 * 90.0, i as f64 / 260.0));
    }
    let long = pen(&moments);
    // A scribble with as many points as are ever looked at, over a full page and a huge stroke.
    let mut ragged = vec![];
    for i in 0..10_000 {
        let pass = i as f64 / 500.0;
        let y = (pass * PI).cos();
        ragged.push((11_600.0 + 1_800.0 * i as f64 / 10_000.0, 10_700.0 + 1_000.0 * y, i as f64 / 5.0));
    }
    let scribble = pen(&ragged);
    let mut full = vec![];
    for i in 0..1000 {
        full.extend(term(100.0 + (i % 7) as f64, 100.0 + (i / 7 % 4) as f64));
    }
    full.push(long.clone());
    let (ink, full) = (items(&ink), items(&full));

    let start = Instant::now();
    assert_eq!(erased_by(&long, &ink), NOTHING);
    erased_by(&scribble, &full);
    let took = start.elapsed();
    // It takes about 3 seconds on a busy laptop without optimization.
    assert!(took < Duration::from_secs(20), "it took {took:?}");
}

// ---------- made scribbles ----------

/// How many of 100 scribbles over writing take all of it, and nothing of the writing beside it.
fn found(seed: u64) -> (usize, String) {
    let mut dice = Dice::new(seed);
    let mut found = 0;
    let mut missed = String::new();
    for i in 0..100 {
        // One to four terms in a row, in a size from small to large. One more stays beside them, and a
        // whole line of them below.
        let terms = dice.between(1.0, 4.99) as usize;
        let scale = dice.between(0.7, 1.7);
        let mut aimed = vec![];
        let mut beside = vec![];
        for row in 0..2 {
            for k in 0..terms + 1 {
                for mut stroke in term(k as f64 * 42.0, row as f64 * 30.0) {
                    for channel in [Channel::X, Channel::Y] {
                        for value in stroke.points.get_mut(&channel).unwrap() {
                            *value = (*value as f64 * scale) as i64;
                        }
                    }
                    if row == 0 && k < terms {
                        aimed.push(stroke);
                    } else {
                        beside.push(stroke);
                    }
                }
            }
        }
        let right = (terms as f64 * 42.0 - 11.0) * 100.0 * scale;
        let made = make::scribble(&mut dice, [0.0, 0.0, right, 1400.0 * scale]);
        let gone = ids(&aimed);
        aimed.extend(beside);
        let named = erased_by(&pen(&made.moments), &items(&aimed));
        if named == gone {
            found += 1;
        } else {
            let (passes, angle) = (made.passes, made.angle.to_degrees());
            missed += &format!("{i}: {} of {} strokes, {passes} passes at {angle:.0}\n", named.len(), gone.len());
        }
    }
    (found, missed)
}

#[test]
fn at_least_95_of_100_made_scribbles_are_found() {
    // The limits, and how loose the made scribbles are, were chosen with seeds 1 to 20. This one
    // wasn't looked at until both were fixed.
    let (found, missed) = found(2_027_015);
    assert!(found >= 95, "only {found} of 100 were found\n{missed}");
}
