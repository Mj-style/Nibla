//! Keeping PDFs and images in the library, and pages that use them as paper.

use std::fs::{File, read, read_dir, write};
use std::io::{Error as IoError, Read};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use nibla_core::{Change, Error, Fingerprint, Library, Page};
use serde_json::Value;

const PDF: &[u8] = b"%PDF-1.7\nnot a whole PDF, but the core only looks at the start\n%%EOF\n";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nthe rest of the image";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0the rest of the photo";
const SIZE: &str = r#"{"width":61200,"height":79200}"#;
const PAPER: &str = r##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##;

fn library() -> (tempfile::TempDir, Library) {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    (folder, library)
}

/// Every file kept beside the database, finished or not.
fn stored(folder: &Path) -> Vec<String> {
    let Ok(files) = read_dir(folder.join("files")) else { return vec![] };
    files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect()
}

#[test]
fn files_come_back_exactly_as_they_were() {
    let (folder, library) = library();
    // Longer than any buffer, so it has to be copied in pieces.
    let long: Vec<u8> = PDF.iter().copied().cycle().take(3_000_001).collect();
    // PDF readers allow other bytes before the header.
    let late = [&[b'\n'; 1000], PDF].concat();
    let added: Vec<_> =
        [PDF, PNG, JPEG, &long, &late].map(|bytes| (library.add_file(bytes).unwrap(), bytes)).into_iter().collect();
    drop(library);

    let library = Library::open(folder.path()).unwrap();
    for (fingerprint, bytes) in added {
        assert!(read(library.file(fingerprint).unwrap()).unwrap() == bytes);
    }
}

#[test]
fn a_file_is_named_by_its_sha_256() {
    let (_folder, library) = library();
    // Worked out with `sha256sum`.
    let expected = "cf9683b2d958f5e7d1c9672be9cea6d63e635d72ee4bf8ad5ac876427541e761";
    assert_eq!(library.add_file(PDF).unwrap().to_string(), expected);
}

#[test]
fn a_file_is_whole_from_the_moment_it_has_its_name() {
    let long: Vec<u8> = PDF.iter().copied().cycle().take(5_000_000).collect();
    let (_elsewhere, other) = library();
    let name = other.add_file(&long[..]).unwrap().to_string();
    let (folder, library) = library();
    let path = folder.path().join("files").join(name);
    std::thread::scope(|scope| {
        let first_seen = scope.spawn(|| {
            let started = Instant::now();
            loop {
                if let Ok(file) = std::fs::metadata(&path) {
                    return file.len();
                }
                assert!(started.elapsed() < Duration::from_secs(60), "the file never got its name");
            }
        });
        library.add_file(&long[..]).unwrap();
        assert_eq!(first_seen.join().unwrap(), long.len() as u64);
    });
}

#[test]
fn the_same_file_is_stored_once() {
    let (folder, library) = library();
    let first = library.add_file(PDF).unwrap();
    assert_eq!(library.add_file(PDF).unwrap(), first);
    assert_eq!(stored(folder.path()), [first.to_string()]);
}

#[test]
fn adding_a_damaged_file_again_repairs_it() {
    let (_folder, library) = library();
    let pdf = library.add_file(PDF).unwrap();
    let path = library.file(pdf).unwrap();
    write(&path, vec![0; PDF.len()]).unwrap();
    library.add_file(PDF).unwrap();
    assert_eq!(read(path).unwrap(), PDF);
}

#[test]
fn anything_but_a_pdf_png_or_jpeg_is_refused() {
    let (folder, library) = library();
    let far = [&[b'\n'; 1024], PDF].concat();
    for bytes in [b"" as &[u8], b"%PD", b"GIF89a", b"plain text", b"PK\x03\x04", &far] {
        assert_eq!(library.add_file(bytes), Err(Error::UnsupportedFile));
    }
    assert!(stored(folder.path()).is_empty());
}

#[test]
fn a_file_that_stops_halfway_leaves_nothing_behind() {
    struct Unplugged;
    impl Read for Unplugged {
        fn read(&mut self, _: &mut [u8]) -> Result<usize, IoError> {
            Err(IoError::other("unplugged"))
        }
    }
    let (folder, library) = library();
    let long: Vec<u8> = PDF.iter().copied().cycle().take(1_000_000).collect();
    assert_eq!(library.add_file(long.chain(Unplugged)), Err(Error::Storage("unplugged".into())));
    assert!(stored(folder.path()).is_empty());
}

#[test]
fn ink_is_saved_while_a_slow_file_is_being_added() {
    struct Slow<'a>(&'a Library, &'a Page, &'a [u8]);
    impl Read for Slow<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, IoError> {
            let bookmark = Change::Set { field: "bookmark".into(), json: Some(r#"{"note":""}"#.into()) };
            self.0.change(self.1.id(), vec![bookmark]);
            self.0.save().unwrap(); // Never returns if adding a file holds up saving.
            self.2.read(buffer)
        }
    }
    let (_folder, library) = library();
    let page = Page::blank("null", PAPER).unwrap();
    library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    library.add_file(Slow(&library, &page, PDF)).unwrap();
}

#[test]
fn an_opened_pdf_is_a_notebook_whose_pages_share_one_file() {
    let (folder, library) = library();
    let pdf = library.add_file(PDF).unwrap();
    let pages: Vec<Page> = (1..=500).map(|page| Page::blank(SIZE, &pdf.paper(page).unwrap()).unwrap()).collect();
    let notebook = library.new_notebook("Textbook", None, None, &pages).unwrap();
    drop(library);

    let library = Library::open(folder.path()).unwrap();
    let listed = library.pages(notebook).unwrap();
    assert_eq!(listed.len(), 500);
    for (i, page) in listed.iter().enumerate() {
        let page = library.page(page.id).unwrap();
        let paper: Value = serde_json::from_str(page.field("paper").unwrap()).unwrap();
        assert_eq!(paper, serde_json::json!({ "kind": "file", "file": pdf.to_string(), "page": i + 1 }));
        let file: Fingerprint = paper["file"].as_str().unwrap().parse().unwrap();
        assert_eq!(read(library.file(file).unwrap()).unwrap(), PDF);
    }
    assert_eq!(stored(folder.path()).len(), 1);
}

#[test]
fn a_files_pages_count_from_1() {
    let (_folder, library) = library();
    assert!(matches!(library.add_file(PDF).unwrap().paper(0), Err(Error::Broken(_))));
}

#[test]
fn a_page_whose_file_is_missing_still_opens() {
    let (_folder, library) = library();
    let missing: Fingerprint = "0123456789abcdef".repeat(4).parse().unwrap();
    let page = Page::blank(SIZE, &missing.paper(1).unwrap()).unwrap();
    library.new_notebook("Test", None, None, std::slice::from_ref(&page)).unwrap();
    library.page(page.id()).unwrap();
    assert_eq!(library.file(missing), Err(Error::NoSuchFile(missing)));
}

#[test]
fn only_the_shared_formats_spelling_is_a_fingerprint() {
    let good = "0123456789abcdef".repeat(4);
    assert_eq!(good.parse::<Fingerprint>().unwrap().to_string(), good);
    let (short, long) = (&good[1..], format!("{good}0"));
    // 64 bytes long, but not 64 letters.
    let accents = "é".repeat(32);
    for bad in ["", short, &long, &good.to_uppercase(), &good.replace('0', "+"), &accents, "../../library.sqlite"] {
        assert!(matches!(bad.parse::<Fingerprint>(), Err(Error::Broken(_))), "{bad}");
    }
}

#[test]
fn opening_the_library_clears_old_half_copied_files() {
    let (folder, library) = library();
    let pdf = library.add_file(PDF).unwrap();
    drop(library);
    let long_ago = SystemTime::now() - Duration::from_secs(3 * 24 * 60 * 60);
    let place = |name: &str, time| {
        let file = File::create(folder.path().join("files").join(name)).unwrap();
        file.set_modified(time).unwrap();
    };
    place("old.part", long_ago);
    // Another copy of the app may still be writing this one.
    place("new.part", SystemTime::now());
    File::options()
        .write(true)
        .open(folder.path().join("files").join(pdf.to_string()))
        .unwrap()
        .set_modified(long_ago)
        .unwrap();

    drop(Library::open(folder.path()).unwrap());
    let mut left = stored(folder.path());
    left.sort();
    let mut expected = [pdf.to_string(), "new.part".into()];
    expected.sort();
    assert_eq!(left, expected);
}
