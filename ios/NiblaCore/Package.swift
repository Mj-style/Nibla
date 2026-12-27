// swift-tools-version: 6.0
import PackageDescription

// The Rust core as a Swift module. `scripts/build-core.sh` fills both Built folders,
// which aren't in git. On Linux the same tests run without a Mac.
#if os(Linux)
let core = Target.systemLibrary(name: "NiblaCoreFFI", path: "Built/ffi")
let link: [LinkerSetting] = [
    .unsafeFlags(["-L\(Context.packageDirectory)/Built/ffi"]), .linkedLibrary("nibla_swift"), .linkedLibrary("m"),
]
#else
let core = Target.binaryTarget(name: "NiblaCoreFFI", path: "Built/NiblaCoreFFI.xcframework")
let link: [LinkerSetting] = []
#endif

let package = Package(
    name: "NiblaCore",
    platforms: [.iOS(.v18)],
    products: [.library(name: "NiblaCore", targets: ["NiblaCore"])],
    targets: [
        core,
        .target(name: "NiblaCore", dependencies: ["NiblaCoreFFI"], linkerSettings: link),
        .testTarget(name: "NiblaCoreTests", dependencies: ["NiblaCore"]),
    ]
)
