//! Puts pages through the core and writes them out again, so `formats/validate.mjs`
//! can check them: `cargo run --example resave -- out-folder page.json …`
//! It also writes `new.json`, a page the core made itself.

use std::collections::BTreeMap;
use std::path::Path;

use nibla_core::{Change, Channel, Library, List, Page, Place, Stroke, Uuid};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, files) = args.split_first().ok_or("say where to write the pages")?;
    let folder = tempfile::tempdir()?;
    let library = Library::open(folder.path())?;
    let notebook = library.new_notebook("Resaved", None, None, &[])?;
    std::fs::create_dir_all(out)?;

    for file in files {
        let page = Page::parse(&std::fs::read_to_string(file)?)?;
        library.add_pages(notebook, Place::End, std::slice::from_ref(&page))?;
        let name = Path::new(file).file_name().ok_or("not a file")?;
        std::fs::write(Path::new(out).join(name), library.page(page.id())?.to_json())?;
    }

    // Sized to fit the made-up ink below. The real starting paper is in formats/examples/lined-with-margin.json.
    let paper = r##"{"kind":"plain","color":"#ffffffff","pattern":"lined","patternColor":"#a9c6e8ff","spacing":2400,"margin":{"x":5000,"color":"#e58a8aff"}}"##;
    let page = Page::blank(r#"{"width":61200,"height":79200}"#, paper)?;
    library.add_pages(notebook, Place::End, std::slice::from_ref(&page))?;
    for row in 0..20 {
        let along = |f: fn(f64) -> f64| (0..60).map(move |i| f(i as f64 / 6.0) as i64);
        let points = BTreeMap::from([
            (Channel::X, along(|i| 6000.0 + 800.0 * i).collect()),
            (Channel::Y, along(|i| 9000.0 + 600.0 * i.sin()).map(|y| y + row * 2400).collect()),
            (Channel::T, (0..60).map(|i| i * 4).collect()),
            (Channel::Force, along(|i| 500.0 + 300.0 * i.cos()).collect()),
        ]);
        let stroke = Stroke {
            id: Uuid::new_v4(),
            tool: "pen".into(),
            color: "#1a1a1aff".into(),
            width: 140,
            dash: "solid".into(),
            start: 1_798_390_800_000 + row as u64 * 1000,
            points,
        };
        library
            .change(page.id(), vec![Change::Add { list: List::Items, entry: stroke.to_entry()?, place: Place::End }]);
    }
    std::fs::write(Path::new(out).join("new.json"), library.page(page.id())?.to_json())?;
    Ok(())
}
