import Foundation

// A stroke's channels cross between Swift and Rust as plain bytes, smallest byte first,
// which is how iPads, Macs and PCs already hold numbers. `Values` in core/swift/src/lib.rs
// is the other side.

func values(from bytes: Data) -> [Int64] {
    [Int64](unsafeUninitializedCapacity: bytes.count / 8) { space, count in
        count = bytes.copyBytes(to: space) / 8
    }
}

func bytes(of values: [Int64]) -> Data {
    values.withUnsafeBytes { Data($0) }
}
