//! The door that JavaScript uses. Text goes in and out as UTF-8 JSON. A bug in the reader
//! ends this whole program, and Chrome then gets an error from the call.
//!
//! The iPad app must not come in here, because there the same bug would end the app and lose
//! ink. It uses `LineReader` in `core/swift/src/lib.rs`, which turns a bug into an error. So
//! only the browser build gives these functions their C names.
//!
//! JavaScript copies bytes into memory from `nibla_alloc`. Every buffer the caller gets
//! has to be handed back with `nibla_free`.

use serde::Deserialize;

use crate::mathnote::MathNote;
use crate::{Reader, Stroke};

/// The handwriting model that the apps use.
pub type Model = MathNote;

/// Bytes owned by the caller until they call `nibla_free`.
#[repr(C)]
pub struct Buffer {
    pub data: *mut u8,
    pub len: usize,
}

impl Buffer {
    const EMPTY: Self = Self { data: std::ptr::null_mut(), len: 0 };

    fn new(bytes: Vec<u8>) -> Self {
        let bytes = Box::leak(bytes.into_boxed_slice());
        Self { data: bytes.as_mut_ptr(), len: bytes.len() }
    }
}

/// `[{"id": "...", "x": [..], "y": [..]}]`, with whole positions rather than changes.
#[derive(Deserialize)]
struct Sent {
    id: String,
    x: Vec<f64>,
    y: Vec<f64>,
}

/// Memory for the caller to write into.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn nibla_alloc(len: usize) -> *mut u8 {
    Buffer::new(vec![0; len]).data
}

/// # Safety
/// `data` and `len` must come from this library, and must not be used afterwards.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub unsafe extern "C" fn nibla_free(data: *mut u8, len: usize) {
    if !data.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, len)));
    }
}

/// Loads the weights. Returns null if they can't be used.
///
/// # Safety
/// `weights` must point to `len` readable bytes.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub unsafe extern "C" fn nibla_reader_new(weights: *const u8, len: usize) -> *mut Model {
    if weights.is_null() {
        return std::ptr::null_mut();
    }
    match Model::load(std::slice::from_raw_parts(weights, len)) {
        Ok(reader) => Box::into_raw(Box::new(reader)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `reader` must come from `nibla_reader_new`, and must not be used afterwards.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub unsafe extern "C" fn nibla_reader_free(reader: *mut Model) {
    if !reader.is_null() {
        drop(Box::from_raw(reader));
    }
}

/// Reads one line and writes its `reading` as JSON into `out`. `out` is left empty if
/// nothing could be read or the strokes aren't valid.
///
/// # Safety
/// `reader` must come from `nibla_reader_new`, `strokes` must point to `len` readable
/// bytes, and `out` to a `Buffer`.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub unsafe extern "C" fn nibla_read(reader: *const Model, strokes: *const u8, len: usize, out: *mut Buffer) {
    if out.is_null() {
        return;
    }
    // JavaScript can't promise an aligned address.
    out.write_unaligned(Buffer::EMPTY);
    if reader.is_null() || strokes.is_null() {
        return;
    }
    if let Some(json) = read_json(&*reader, std::slice::from_raw_parts(strokes, len)) {
        out.write_unaligned(Buffer::new(json));
    }
}

fn read_json(reader: &dyn Reader, strokes: &[u8]) -> Option<Vec<u8>> {
    let sent: Vec<Sent> = serde_json::from_slice(strokes).ok()?;
    if sent.iter().any(|s| s.x.len() != s.y.len()) {
        return None;
    }
    let strokes: Vec<Stroke> =
        sent.into_iter().map(|s| Stroke { id: s.id, points: s.x.into_iter().zip(s.y).collect() }).collect();
    serde_json::to_vec(&reader.read(&strokes)?).ok()
}
