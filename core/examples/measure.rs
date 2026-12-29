//! Measures speed and size on made-up ink:
//! `cargo run --release --example measure -- 100000` for a library of 100,000 pages.
//! Add the path of a PDF and its number of pages to measure opening that too.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use nibla_core::{Change, Channel, Entry, Library, List, Page, Place, Stroke, Uuid};

const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

/// Small, repeatable random numbers from -1 to 1.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 20_001) as f64 / 10_000.0 - 1.0
    }
}

/// Wanders like a pen: 80 points, about a third of a second at 240 points a second.
fn stroke(random: &mut Random) -> Entry {
    let (mut x, mut y, mut angle, mut force) = (30_000.0, 40_000.0, random.next() * 3.0, 300.0);
    let mut points: BTreeMap<Channel, Vec<i64>> = BTreeMap::new();
    for i in 0..80 {
        angle += random.next() * 0.2;
        let speed = 35.0 + random.next() * 10.0;
        x += speed * f64::cos(angle);
        y += speed * f64::sin(angle);
        force = f64::clamp(force + random.next() * 17.0, 0.0, 1000.0);
        let tilt = 55.0 + random.next();
        let lean = 40.0 + random.next();
        let time = i as f64 * 1000.0 / 240.0;
        for (channel, value) in [
            (Channel::X, x),
            (Channel::Y, y),
            (Channel::T, time),
            (Channel::Force, force),
            (Channel::Altitude, tilt),
            (Channel::Azimuth, lean),
        ] {
            points.entry(channel).or_default().push(value.round() as i64);
        }
    }
    let (tool, color, dash) = ("pen".into(), "#1a1a1aff".into(), "solid".into());
    let stroke = Stroke { id: Uuid::new_v4(), tool, color, width: 140, dash, start: 1_798_390_832_800, points };
    stroke.to_entry().unwrap()
}

fn add(entry: Entry) -> Change {
    Change::Add { list: List::Items, entry, place: Place::End }
}

fn middle_and_worst(mut times: Vec<Duration>) -> String {
    times.sort();
    format!("{:.2?} typical, {:.2?} at worst", times[times.len() / 2], times[times.len() - 1])
}

fn main() {
    let pages: usize = std::env::args().nth(1).map_or(1000, |n| n.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    let size = || std::fs::metadata(folder.path().join("library.sqlite")).unwrap().len() / 1000;
    let mut random = Random(42);

    // Fill the library with light pages. The ink is reused, because only its size matters.
    let started = Instant::now();
    let blank = Page::blank("null", PAPER).unwrap().to_json();
    let ink: Vec<String> = (0..5).map(|_| stroke(&mut random).json().to_owned()).collect();
    let light = blank.replace(r#""items":[]"#, &format!(r#""items":[{}]"#, ink.join(",")));
    let id = Page::parse(&light).unwrap().id().to_string();
    let copy = || Page::parse(&light.replace(&id, &Uuid::new_v4().to_string())).unwrap();
    for first in (0..pages).step_by(500) {
        let batch: Vec<Page> = (first..pages.min(first + 500)).map(|_| copy()).collect();
        library.new_notebook(&format!("Notebook {first}"), None, None, &batch).unwrap();
    }
    println!("{pages} light pages added in {:.1?}, {} KB", started.elapsed(), size());

    let page = Page::blank("null", PAPER).unwrap();
    let notebook = library.new_notebook("Full", None, None, std::slice::from_ref(&page)).unwrap();
    let mut handing_over = vec![];
    let mut saving = vec![];
    for _ in 0..500 {
        let change = vec![add(stroke(&mut random))];
        let started = Instant::now();
        library.change(page.id(), change);
        handing_over.push(started.elapsed());
        library.save().unwrap();
        saving.push(started.elapsed());
    }
    println!("the pen waits {}", middle_and_worst(handing_over));
    println!("a stroke is on the disk after {}", middle_and_worst(saving));

    drop(library);
    let started = Instant::now();
    let library = Library::open(folder.path()).unwrap();
    println!("library opens in {:.2?}", started.elapsed());
    let times = (0..20).map(|_| {
        let started = Instant::now();
        assert_eq!(library.contents(None).unwrap().len(), pages.div_ceil(500) + 1);
        started.elapsed()
    });
    println!("the home page lists its notebooks in {}", middle_and_worst(times.collect()));
    let times = (0..20).map(|_| {
        let started = Instant::now();
        let read = library.page(page.id()).unwrap();
        assert_eq!(read.list(List::Items).len(), 500);
        started.elapsed()
    });
    println!("a full page of 500 strokes opens in {}", middle_and_worst(times.collect()));

    if let Some(pdf) = std::env::args().nth(2) {
        let count = std::env::args().nth(3).map_or(1, |n| n.parse().unwrap());
        let started = Instant::now();
        let file = library.add_file(std::fs::File::open(&pdf).unwrap()).unwrap();
        println!(
            "a PDF of {} KB is stored in {:.1?}",
            std::fs::metadata(&pdf).unwrap().len() / 1000,
            started.elapsed()
        );
        let started = Instant::now();
        let sheets: Vec<Page> = (1..=count)
            .map(|n| Page::blank(r#"{"width":61200,"height":79200}"#, &file.paper(n).unwrap()).unwrap())
            .collect();
        let notebook = library.new_notebook("PDF", None, None, &sheets).unwrap();
        println!("its {count} pages are added in {:.1?}", started.elapsed());
        let started = Instant::now();
        let first = library.pages(notebook).unwrap()[0].id;
        library.page(first).unwrap();
        library.file(file).unwrap();
        println!("after that, its first page is found in {:.2?}", started.elapsed());
    }

    let before = size();
    let full = library.page(page.id()).unwrap();
    let json = full.to_json();
    for _ in 0..20 {
        let copy = json.replacen(&page.id().to_string(), &Uuid::new_v4().to_string(), 1);
        library.add_pages(notebook, Place::End, &[Page::parse(&copy).unwrap()]).unwrap();
    }
    drop(library);
    println!("a full page takes {} KB, or {} KB as plain JSON", (size() - before) / 20, json.len() / 1000);
}
