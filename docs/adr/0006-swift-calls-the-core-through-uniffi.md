# Swift calls the core through UniFFI

Swift can't call Rust directly. Both can speak C, but C only knows numbers and raw memory. UniFFI, a tool Mozilla makes for its own apps, writes the C layer and the Swift on top of it from one Rust file, `core/swift/src/lib.rs`. So in Swift the core looks like ordinary Swift: `try library.page(id: id)`.

We chose it because this is where a small mistake would crash the app or damage ink. Freeing memory twice or reading a list with the wrong length are typical ones. UniFFI's code for this is used in many apps, and its Swift can't drift away from our Rust, because it's written again on every build.

## Considered Options

- **Our own C layer**: no new license, but we would write and test all the memory handling ourselves, for about 30 calls.
- **swift-bridge**: does the same job under MIT or Apache-2.0, but fewer projects use it.
- **Sending everything as JSON through one C function**: small and safe, but every call would be converted twice, and Swift couldn't check that we ask for things that exist.

## Consequences

- UniFFI is under MPL-2.0. [licenses.md](../licenses.md) says what that asks of us.
- `core/swift` only translates. Rules about notes stay in the core, so the Chrome site gets them too.
- The Swift that UniFFI writes isn't in git. `scripts/build-core.sh` makes it, and has to run before the app is built.
- UniFFI hands over lists one number at a time. A full page has hundreds of thousands, so the points of a stroke cross as plain bytes instead. On made-up ink on a cloud Linux machine, that cut reading a page of 500 strokes with 200 points each from 266 ms to 50 ms.
- The same tests run on Linux and on a simulated iPad, so most mistakes show up without waiting for a Mac.
