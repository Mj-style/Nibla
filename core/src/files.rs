//! PDFs and images. Each is a file of its own next to the database, named by its
//! fingerprint, so a 500-page PDF is stored once however many pages show it.
//!
//! A file is copied under a temporary name and renamed once all of it is on the
//! disk, so a file under its real name is always whole.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{Error, Library, Result};

/// What an unfinished copy's name ends with.
const UNFINISHED: &str = "part";

/// An unfinished copy this old was left by a crash. A newer one may still be growing.
const ABANDONED: Duration = Duration::from_secs(24 * 60 * 60);

/// Files are copied in pieces this big, so a huge one doesn't have to fit in memory.
const PIECE: u64 = 256 * 1024;

/// The SHA-256 of a file, which is its name in the library and on a page's paper.
/// Two files with the same contents have the same fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    /// Paper that shows one page of this file, as JSON for [`Page::blank`](crate::Page::blank).
    /// Pages count from 1, and an image has only page 1.
    pub fn paper(&self, page: u32) -> Result<String> {
        if page == 0 {
            return Err(Error::Broken("a file's pages count from 1".into()));
        }
        Ok(format!(r#"{{"kind":"file","file":"{self}","page":{page}}}"#))
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Only the exact form the shared format allows, so it's always safe as a file name.
impl FromStr for Fingerprint {
    type Err = Error;

    fn from_str(text: &str) -> Result<Fingerprint> {
        let digit = |letter: u8| match letter {
            b'0'..=b'9' => Some(letter - b'0'),
            b'a'..=b'f' => Some(letter - b'a' + 10),
            _ => None,
        };
        let digits: Option<Vec<u8>> = text.bytes().map(digit).collect();
        let bytes = digits.map(|digits| digits.chunks(2).map(|pair| pair.iter().fold(0, |n, d| n * 16 + d)).collect());
        bytes
            .filter(|_| text.len() == 64)
            .and_then(|bytes: Vec<u8>| bytes.try_into().ok())
            .map(Fingerprint)
            .ok_or_else(|| Error::Broken(format!("{text:?} is not a file's fingerprint")))
    }
}

/// These read and write whole files, so call them off the app's main thread.
/// Ink is still saved while a file is being added.
impl Library {
    /// Copies a PDF, PNG or JPEG into the library. It's on the disk when this returns.
    /// Adding the same file again is harmless, and repairs the copy if it was damaged.
    ///
    /// Only the start of the file is checked, so a PDF may still turn out to be broken or locked.
    pub fn add_file(&self, source: impl Read) -> Result<Fingerprint> {
        self.files.add(source)
    }

    /// Where a file is, for the app to draw. Never change it, and never save this path:
    /// iOS can move the app's folder between launches.
    pub fn file(&self, fingerprint: Fingerprint) -> Result<PathBuf> {
        self.files.find(fingerprint)
    }
}

pub(crate) struct Files {
    folder: PathBuf,
}

impl Files {
    pub fn open(library: &Path) -> Files {
        let files = Files { folder: library.join("files") };
        files.clear_abandoned();
        files
    }

    fn add(&self, mut source: impl Read) -> Result<Fingerprint> {
        let mut piece = vec![];
        source.by_ref().take(1024).read_to_end(&mut piece)?;
        if !is_supported(&piece) {
            return Err(Error::UnsupportedFile);
        }
        fs::create_dir_all(&self.folder)?;
        self.folder.parent().map_or(Ok(()), flush_folder)?;
        let copy = Unfinished(self.folder.join(format!("{}.{UNFINISHED}", Uuid::new_v4())));
        let mut file = File::create_new(&copy.0)?;
        let mut hash = Sha256::new();
        while !piece.is_empty() {
            hash.update(&piece);
            file.write_all(&piece)?;
            piece.clear();
            source.by_ref().take(PIECE).read_to_end(&mut piece)?;
        }
        // The contents first and then the name, so that losing power can't leave a name without contents.
        file.sync_all()?;
        drop(file);
        let fingerprint = Fingerprint(hash.finalize().into());
        fs::rename(&copy.0, self.path(fingerprint))?;
        flush_folder(&self.folder)?;
        Ok(fingerprint)
    }

    fn find(&self, fingerprint: Fingerprint) -> Result<PathBuf> {
        let path = self.path(fingerprint);
        if path.try_exists()? { Ok(path) } else { Err(Error::NoSuchFile(fingerprint)) }
    }

    fn path(&self, fingerprint: Fingerprint) -> PathBuf {
        self.folder.join(fingerprint.to_string())
    }

    /// Gives back the space of copies that a crash cut short. A failure here only
    /// wastes space, so it mustn't stop the library from opening.
    fn clear_abandoned(&self) {
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = file.path();
            if path.extension().is_some_and(|end| end == UNFINISHED) {
                let age = file.metadata().and_then(|about| about.modified()).map(|time| time.elapsed());
                if matches!(age, Ok(Ok(age)) if age > ABANDONED) {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}

/// A copy that is removed again unless it gets its real name.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Goes by what the file starts with, because its name can be wrong. Only kinds that
/// both an iPad and Chrome can draw, so the app must turn an iPhone's HEIC photos into JPEG.
fn is_supported(start: &[u8]) -> bool {
    start.starts_with(b"\x89PNG\r\n\x1a\n")
        || start.starts_with(b"\xff\xd8\xff")
        // PDF readers allow other bytes before the header, within the first 1024.
        || start.windows(5).any(|bytes| bytes == b"%PDF-")
}

/// Makes sure new names in a folder survive losing power.
fn flush_folder(folder: &Path) -> Result<()> {
    // Windows can't do this for a folder, and Nibla only runs its tests there.
    if cfg!(unix) {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}
