use std::fmt;
use std::io::ErrorKind;

use uuid::Uuid;

use crate::Fingerprint;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The page or stroke breaks the shared format. Says how.
    Broken(String),
    NoSuchPage(Uuid),
    /// No folder or notebook in the library has this id.
    NotInLibrary(Uuid),
    /// This is a notebook where a folder is needed, or the other way round.
    WrongKind(Uuid),
    /// A folder can't go inside itself.
    IntoItself(Uuid),
    /// This is deleted, or is inside something that is. Restore it first.
    Deleted(Uuid),
    /// The page is already in the library.
    PageExists(Uuid),
    /// A change named an item, line or hint that isn't in that list.
    NoSuchEntry(Uuid),
    /// A change added something whose id is already on the page.
    EntryExists(Uuid),
    /// No PDF or image in the library has this fingerprint.
    NoSuchFile(Fingerprint),
    /// The file isn't a PDF, PNG or JPEG.
    UnsupportedFile,
    /// A newer Nibla made this page. It can be shown, but not changed.
    NewerPage,
    /// A newer Nibla made this library.
    NewerLibrary,
    /// The file is a database, but not one of ours.
    NotALibrary,
    /// Something saved earlier was damaged on the disk. Says what. An edit to a damaged page is
    /// handed back with this, and the page isn't written to.
    Damaged(String),
    /// The device has no room left.
    Full,
    /// Something else is using the library.
    Busy,
    /// The device couldn't read or write for another reason.
    Storage(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Broken(why) => write!(f, "this isn't a valid Nibla page: {why}"),
            Error::NoSuchPage(id) => write!(f, "there is no page {id}"),
            Error::NotInLibrary(id) => write!(f, "there is no folder or notebook {id}"),
            Error::WrongKind(id) => write!(f, "{id} is the wrong kind: a folder, not a notebook, or the reverse"),
            Error::IntoItself(id) => write!(f, "folder {id} can't go inside itself"),
            Error::Deleted(id) => write!(f, "{id} is deleted"),
            Error::PageExists(id) => write!(f, "page {id} is already in the library"),
            Error::NoSuchEntry(id) => write!(f, "{id} is not on the page"),
            Error::EntryExists(id) => write!(f, "{id} is already on the page"),
            Error::NoSuchFile(file) => write!(f, "file {file} is not in the library"),
            Error::UnsupportedFile => write!(f, "this file isn't a PDF, PNG or JPEG"),
            Error::NewerPage => write!(f, "this page needs a newer Nibla"),
            Error::NewerLibrary => write!(f, "this library needs a newer Nibla"),
            Error::NotALibrary => write!(f, "this file isn't a Nibla library"),
            Error::Damaged(why) => write!(f, "something saved is damaged: {why}"),
            Error::Full => write!(f, "the device is full"),
            Error::Busy => write!(f, "something else is using the library"),
            Error::Storage(why) => write!(f, "the device couldn't save or read: {why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::{Error as Sql, ErrorCode};
        // Trying again never helps against damage, so it must not look like a device that can't
        // save right now. Values of the wrong kind and broken rules between rows count too,
        // because the library never stores those.
        match error {
            Sql::Utf8Error(..)
            | Sql::InvalidColumnType(..)
            | Sql::FromSqlConversionFailure(..)
            | Sql::IntegralValueOutOfRange(..)
            | Sql::QueryReturnedNoRows => return Error::Damaged(error.to_string()),
            _ => {}
        }
        match error.sqlite_error_code() {
            Some(ErrorCode::DiskFull) => Error::Full,
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Error::Busy,
            Some(
                ErrorCode::DatabaseCorrupt
                | ErrorCode::NotADatabase
                | ErrorCode::ConstraintViolation
                | ErrorCode::TypeMismatch
                | ErrorCode::TooBig,
            ) => Error::Damaged(error.to_string()),
            _ => Error::Storage(error.to_string()),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Error::Full,
            _ => Error::Storage(error.to_string()),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Error::Broken(error.to_string())
    }
}
