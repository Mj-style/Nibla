#!/usr/bin/env bash
# Builds the Rust core and the handwriting reader into ios/NiblaCore/Built, as one library,
# and writes the Swift that calls them.
# Run it before opening the app in Xcode, and again whenever core/ or reader/ changes.
# Usage: build-core.sh [ios|linux]
#   ios    for iPads and their simulators. Needs a Mac.
#   linux  for running the Swift tests of the link without a Mac.
set -euo pipefail

cd "$(dirname "$0")/../core"
out=../ios/NiblaCore/Built
swift=../ios/NiblaCore/Sources/NiblaCore/Built
export IPHONEOS_DEPLOYMENT_TARGET=18.0 # The same as in the Xcode project.

rm -rf "$out" "$swift"
mkdir -p "$out/ffi" "$swift"

library() { echo "target/$1/release/libnibla_swift.a"; }

case ${1:-ios} in
ios) targets=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios) ;;
linux) targets=("$(rustc -vV | sed -n 's/^host: //p')") ;;
*) echo "error: unknown platform $1" >&2; exit 1 ;;
esac
rustup target add "${targets[@]}"
cargo build --locked --release -p nibla-swift "${targets[@]/#/--target=}"

# Both kinds of library hold the same description of the core, so any one will do.
bindgen() { cargo run --locked -p nibla-swift --features bindgen --bin bindgen -- "$(library "${targets[0]}")" "$@"; }
bindgen "$swift" --swift-sources
bindgen "$out/ffi" --headers
bindgen "$out/ffi" --modulemap --module-name NiblaCoreFFI --modulemap-filename module.modulemap

if [[ ${1:-ios} == linux ]]; then
  cp "$(library "${targets[0]}")" "$out/ffi/"
  # The written one asks for Apple's own modules, which Linux doesn't have.
  echo 'module NiblaCoreFFI { header "NiblaCoreFFI.h" }' >"$out/ffi/module.modulemap"
else
  # One file for both kinds of simulator: Apple Silicon Macs and Intel Macs.
  mkdir -p "$out/simulator"
  lipo -create "$(library aarch64-apple-ios-sim)" "$(library x86_64-apple-ios)" \
    -output "$out/simulator/libnibla_swift.a"
  xcodebuild -create-xcframework \
    -library "$(library aarch64-apple-ios)" -headers "$out/ffi" \
    -library "$out/simulator/libnibla_swift.a" -headers "$out/ffi" \
    -output "$out/NiblaCoreFFI.xcframework"
fi
