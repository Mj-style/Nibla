//! Scores the reader on a folder of saved Nibla pages.
//!
//!     cargo run --release --bin score -- data/samples/mathnote
//!
//! Add `--list` to see every line that was read wrong.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nibla_reader::mathnote::MathNote;
use nibla_reader::page::Page;
use nibla_reader::score::{score_page, Score};

fn main() -> Result<(), String> {
    let (flags, folders): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let ([folder], true) = (&folders[..], flags.iter().all(|f| f == "--list")) else {
        return Err("name one folder of pages, and add --list to see the mistakes".into());
    };
    let weights = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/mathnote.safetensors");
    let weights = std::fs::read(weights).map_err(|_| "run `python3 tools/get_mathnote.py` first")?;
    let reader = MathNote::load(&weights)?;

    let entries = std::fs::read_dir(folder).map_err(|e| format!("{folder}: {e}"))?;
    let mut pages: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
    pages.retain(|p| p.extension().is_some_and(|e| e == "json"));
    pages.sort();

    let waiting = Mutex::new(pages.iter());
    let done = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let Some(path) = waiting.lock().expect("no worker crashed").next() else {
                    break;
                };
                let start = Instant::now();
                let page = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| Page::parse(&t));
                let result = page.and_then(|p| score_page(&reader, &p));
                done.lock().expect("no worker crashed").push((path, result, start.elapsed()));
            });
        }
    });

    let mut done = done.into_inner().expect("no worker crashed");
    done.sort_by_key(|d| d.0);
    let (mut total, mut times) = (Score::default(), Vec::new());
    for (path, result, time) in done {
        let (score, wrong) = result.map_err(|e| format!("{}: {e}", path.display()))?;
        if !flags.is_empty() {
            for (truth, read) in wrong {
                println!("{}\n  written: {truth}\n  read:    {read}", path.display());
            }
        }
        times.push(time);
        total.add(score);
    }
    if total.lines == 0 {
        return Err(format!("no lines to score, and {} that nobody has checked", total.unchecked));
    }
    print(&total, times);
    Ok(())
}

fn print(s: &Score, mut times: Vec<Duration>) {
    let share = |part: usize, all: usize| 100.0 * part as f64 / all.max(1) as f64;
    println!("Lines                          {}", s.lines);
    println!("Read exactly right             {} ({:.1}%)", s.right, share(s.right, s.lines));
    println!("Right, if lookalikes count     {} ({:.1}%)", s.right_shapes, share(s.right_shapes, s.lines));
    println!("Not read at all                {}", s.unread);
    println!("Some strokes left out          {}", s.partly_read);
    println!("Skipped, never checked         {}", s.unchecked);
    println!("Mistakes per 100 symbols       {:.1}", share(s.mistakes, s.symbols));
    times.sort();
    if let Some(slowest) = times.last() {
        println!("Time per page                  {:.0?} usually, {slowest:.0?} at most", times[times.len() / 2]);
    }
    let mut mixups: Vec<_> = s.mixups.iter().collect();
    mixups.sort_by_key(|(_, times)| std::cmp::Reverse(**times));
    println!("\nMost common mix-ups (written, read, times)");
    for ((written, read), times) in mixups.into_iter().take(15) {
        let name = |t: &str| {
            if t.is_empty() {
                "nothing".to_string()
            } else {
                t.to_string()
            }
        };
        println!("  {:<14}{:<14}{times}", name(written), name(read));
    }
}
