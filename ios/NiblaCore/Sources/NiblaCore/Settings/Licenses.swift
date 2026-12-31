import Foundation

/// One row of the license screen. The words are those of `docs/licenses.md`, and a test
/// keeps the two the same.
public struct License: Sendable {
    public let item, use, license: String
    /// Where its source is, if the license asks us to say.
    public var source: URL?
}

/// What the license screen shows.
public protocol LicenseList {
    var licenses: [License] { get }
}

/// What is inside the app today. Add a row when something new ships.
public struct AppLicenses: LicenseList {
    public init() {}

    public var licenses: [License] {
        [
            License(item: "rusqlite 0.44.0, with libsqlite3-sys 0.41.0", use: "Talks to the database", license: "MIT"),
            License(item: "SQLite (inside libsqlite3-sys)", use: "The database", license: "Public domain"),
            License(item: "flate2 1.1.11", use: "Compresses strokes", license: "MIT or Apache-2.0"),
            License(item: "serde 1.0.230, serde_json 1.0.157", use: "Reads and writes JSON", license: "MIT or Apache-2.0"),
            License(
                item: "sha2 0.11.3", use: "Names stored PDFs and images by their SHA-256 fingerprint",
                license: "MIT or Apache-2.0"),
            License(item: "uuid 1.30.0", use: "Makes ids", license: "MIT or Apache-2.0"),
            License(
                item: "Smaller crates that those bring in", use: "Parts of the core",
                license: "MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0 and is only used while building"),
            License(
                item: "MathNote OCR code, commit 410741e (0.2.1)", use: "Handwriting reader, rewritten in Rust in reader/",
                license: "Apache-2.0"),
            License(item: "Pillow 13.0.0", use: "reader/src/mathnote/draw.rs follows its drawing steps", license: "MIT-CMU"),
            License(item: "libm 0.2.16", use: "Math functions in the reader", license: "MIT, with parts from others"),
            License(
                item: "UniFFI 0.33.0 (uniffi and the uniffi_* crates)",
                use: "Writes the link between Swift and Rust. Part of it is inside the app", license: "MPL-2.0",
                source: URL(string: "https://github.com/mozilla/uniffi-rs")),
            License(
                item: "Smaller crates that UniFFI brings in", use: "Mostly tools used while building",
                license: "MIT, Apache-2.0 or Zlib, except unicode-ident, which adds Unicode-3.0, and target-lexicon, "
                    + "which is Apache-2.0 with an LLVM exception"),
        ]
    }
}
