//! Writes the Swift side of the link. `scripts/build-core.sh` runs this.

fn main() {
    uniffi::uniffi_bindgen_swift()
}
