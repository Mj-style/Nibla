//! Kills a program that is writing, over and over, and checks what survived.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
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

/// Gives back the most strokes that were lost in one kill.
fn kill_repeatedly(app: u64) -> usize {
    let folder = tempfile::tempdir().unwrap();
    let page = Page::blank("null", r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##).unwrap();
    Library::open(folder.path()).unwrap().new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();

    let mut worst = 0;
    for round in 0..5 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["writer", "--exact", "--ignored", "--nocapture"])
            .env(FOLDER, folder.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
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
