//! Kills a program that is writing, over and over, and checks what survived.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nibla_core::{Change, Channel, Library, List, Page, Place, Stroke, Uuid};

const FOLDER: &str = "NIBLA_CRASH_TEST_FOLDER";

fn numbered_stroke(number: u64) -> Stroke {
    let wave = |scale: i64| (0..80).map(|i| 9000 + (i * scale + number as i64) % 977).collect();
    let points = [(Channel::X, wave(31)), (Channel::Y, wave(17)), (Channel::T, (0..80).map(|i| i * 4).collect())];
    Stroke {
        id: Uuid::from_u128(number.into()),
        tool: "pen".into(),
        color: "#1a1a1aff".into(),
        width: 140,
        dash: "solid".into(),
        start: number,
        points: BTreeMap::from(points),
    }
}

/// Not a test of its own: `killing_the_app…` runs this in a second program and kills it.
#[test]
#[ignore = "started by the test below"]
fn writer() {
    let Ok(folder) = std::env::var(FOLDER) else { return };
    let library = Library::open(folder).unwrap();
    let page = library.pages(library.contents(None).unwrap()[0].id).unwrap()[0].id;
    let mut number = library.page(page).unwrap().list(List::Items).len() as u64;
    loop {
        let entry = numbered_stroke(number).to_entry().unwrap();
        library.change(page, vec![Change::Add { list: List::Items, entry, place: Place::End }]);
        println!("\nsent {number}");
        number += 1;
        std::thread::sleep(Duration::from_millis(3));
    }
}

#[test]
fn killing_the_app_loses_at_most_the_last_second() {
    // Three apps at once, each killed five times at different moments.
    let apps: Vec<_> = (0..3).map(|app| std::thread::spawn(move || kill_repeatedly(app))).collect();
    let lost = apps.into_iter().map(|app| app.join().unwrap()).max();
    println!("most strokes lost in one kill: {}", lost.unwrap());
}

/// How many times `rewriter` replaces each stroke, making it a little wider every time.
const REWRITES: i64 = 20;

/// Not a test of its own, like `writer`. It rewrites each stroke before starting the next.
#[test]
#[ignore = "started by the test below"]
fn rewriter() {
    let Ok(folder) = std::env::var(FOLDER) else { return };
    let library = Library::open(folder).unwrap();
    let page = library.pages(library.contents(None).unwrap()[0].id).unwrap()[0].id;
    let mut number = library.page(page).unwrap().list(List::Items).len() as u64;
    loop {
        let mut stroke = numbered_stroke(number);
        let entry = stroke.to_entry().unwrap();
        library.change(page, vec![Change::Add { list: List::Items, entry, place: Place::End }]);
        for _ in 0..REWRITES {
            stroke.width += 1;
            library.change(page, vec![Change::Replace { list: List::Items, entry: stroke.to_entry().unwrap() }]);
        }
        println!("\nsent {number}");
        number += 1;
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn killing_the_app_while_it_rewrites_strokes_keeps_them_whole_and_in_order() {
    let folder = tempfile::tempdir().unwrap();
    let page = Page::blank("null", r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##).unwrap();
    Library::open(folder.path()).unwrap().new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    let mut before = 0;
    for round in 0..6 {
        let mut child = start("rewriter", folder.path());
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map(Result::unwrap);
        lines.find(|line| line.starts_with("sent ")).unwrap();
        std::thread::sleep(Duration::from_millis(100 + round * 37));
        child.kill().unwrap();
        child.wait().unwrap();

        let library = Library::open(folder.path()).unwrap();
        let saved = library.page(page.id()).unwrap();
        let saved = saved.list(List::Items);
        assert!(saved.len() > before, "no stroke was saved, so this proved nothing");
        for (number, entry) in saved.iter().enumerate() {
            let mut stroke = Stroke::from_entry(entry).unwrap();
            let finished = numbered_stroke(number as u64).width + REWRITES;
            // The last stroke of each round may have been cut off while it was being rewritten.
            if number + 1 == saved.len() {
                assert!(stroke.width <= finished);
                stroke.width = finished;
                library
                    .change(page.id(), vec![Change::Replace { list: List::Items, entry: stroke.to_entry().unwrap() }]);
            }
            assert_eq!(stroke.width, finished, "stroke {number} is old, but a later one was saved");
            stroke.width -= REWRITES;
            assert_eq!(stroke, numbered_stroke(number as u64), "stroke {number} is damaged");
        }
        before = saved.len();
        library.save().unwrap();
    }
}

/// A PDF that takes a while to write, different for each number.
fn numbered_pdf(number: u64) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    pdf.extend(number.to_le_bytes().iter().cycle().take(5_000_000));
    pdf
}

/// Not a test of its own, like `writer`.
#[test]
#[ignore = "started by the test below"]
fn importer() {
    let Ok(folder) = std::env::var(FOLDER) else { return };
    let library = Library::open(folder).unwrap();
    let mut number = library.contents(None).unwrap().len() as u64;
    loop {
        let pdf = numbered_pdf(number);
        println!("\nadding {number}");
        let pdf = library.add_file(&pdf[..]).unwrap();
        let page = Page::blank(r#"{"width":61200,"height":79200}"#, &pdf.paper(1).unwrap()).unwrap();
        library.new_notebook(&number.to_string(), None, None, &[page]).unwrap();
        println!("\nadded {number}");
        number += 1;
    }
}

#[test]
fn killing_the_app_while_it_adds_a_file_never_leaves_a_broken_one() {
    let folder = tempfile::tempdir().unwrap();
    let mut cut_short = 0;
    for round in 0..6 {
        let mut child = start("importer", folder.path());
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map(Result::unwrap);
        // Killed at a different moment of the second file each time.
        let added = lines.find_map(|line| line.strip_prefix("added ")?.parse::<usize>().ok()).unwrap();
        lines.find(|line| line.starts_with("adding ")).unwrap();
        std::thread::sleep(Duration::from_millis(round * 6));
        child.kill().unwrap();
        child.wait().unwrap();

        let library = Library::open(folder.path()).unwrap();
        let notebooks = library.contents(None).unwrap();
        assert!(notebooks.len() > added, "a finished PDF was lost");
        for notebook in notebooks {
            let page = library.page(library.pages(notebook.id).unwrap()[0].id).unwrap();
            let paper: serde_json::Value = serde_json::from_str(page.field("paper").unwrap()).unwrap();
            let file = library.file(paper["file"].as_str().unwrap().parse().unwrap()).unwrap();
            assert!(std::fs::read(file).unwrap() == numbered_pdf(notebook.name.parse().unwrap()));
        }
        // A file can be whole without a notebook yet, but never the other way round.
        for file in std::fs::read_dir(folder.path().join("files")).unwrap().map(Result::unwrap) {
            let name = file.file_name().into_string().unwrap();
            if name.ends_with(".part") {
                cut_short += 1;
                std::fs::remove_file(file.path()).unwrap();
            } else {
                let bytes = std::fs::read(file.path()).unwrap();
                assert_eq!(library.add_file(&bytes[..]).unwrap().to_string(), name);
            }
        }
    }
    assert!(cut_short > 0, "no kill landed while a file was being copied, so this proved nothing");
    println!("{cut_short} of 6 kills landed while a file was being copied");
}

/// Runs one of the writers above in a second program.
fn start(writer: &str, folder: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args([writer, "--exact", "--ignored", "--nocapture"])
        .env(FOLDER, folder)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Gives back the most strokes that were lost in one kill.
fn kill_repeatedly(app: u64) -> usize {
    let folder = tempfile::tempdir().unwrap();
    let page = Page::blank("null", r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##).unwrap();
    Library::open(folder.path()).unwrap().new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();

    let mut worst = 0;
    for round in 0..5 {
        let mut child = start("writer", folder.path());
        let mut sent = vec![];
        let mut kill_at = None;
        for line in BufReader::new(child.stdout.take().unwrap()).lines() {
            let line = line.unwrap();
            let Some(number) = line.strip_prefix("sent ") else { continue };
            sent.push((number.parse::<usize>().unwrap(), Instant::now()));
            let kill_at = *kill_at.get_or_insert(Instant::now() + Duration::from_millis(60 + (round * 3 + app) * 97));
            if Instant::now() >= kill_at {
                break;
            }
        }
        let killed = Instant::now();
        child.kill().unwrap(); // SIGKILL, so the app gets no chance to tidy up.
        child.wait().unwrap();

        let library = Library::open(folder.path()).unwrap();
        let saved = library.page(page.id()).unwrap();
        let saved = saved.list(List::Items);
        for (number, entry) in saved.iter().enumerate() {
            assert_eq!(
                Stroke::from_entry(entry).unwrap(),
                numbered_stroke(number as u64),
                "stroke {number} is damaged"
            );
        }
        for (number, at) in &sent {
            let age = killed - *at;
            assert!(
                *number < saved.len() || age < Duration::from_secs(1),
                "lost stroke {number}, sent {age:?} earlier"
            );
        }
        worst = worst.max((sent.last().unwrap().0 + 1).saturating_sub(saved.len()));
    }
    worst
}
