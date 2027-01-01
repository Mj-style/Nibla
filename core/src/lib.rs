//! Saves and opens Nibla's notes. Start with [`Library`].
//!
//! Pages follow the shared format in `formats/README.md`. How they are kept on
//! disk is explained in `docs/adr/0005-a-library-is-one-database.md`.

pub mod erase;
mod error;
mod files;
mod ink;
mod library;
mod order;
mod page;
mod rebuild;
pub mod shapes;
mod shelf;
pub mod smooth;
mod store;

pub use error::{Error, Result};
pub use files::Fingerprint;
pub use ink::{Channel, Stroke};
pub use library::{Library, Rejected};
pub use page::{Change, DamagedEntry, Entry, List, Page, Place};
pub use shelf::{Kind, Listing, PageListing};
pub use uuid::Uuid;
