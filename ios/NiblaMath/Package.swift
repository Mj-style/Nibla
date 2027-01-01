// swift-tools-version: 6.0
import PackageDescription

// Runs the math bundles from math/tools/bundle.mjs in Apple's JavaScriptCore.
// Before testing, run `npm run bundle` in math/, then `node ios/NiblaMath/Tests/make-answers.mjs`.
let package = Package(
    name: "NiblaMath",
    platforms: [.iOS(.v18)],
    products: [.library(name: "NiblaMath", targets: ["NiblaMath"])],
    targets: [
        .target(name: "NiblaMath"),
        .testTarget(name: "NiblaMathTests", dependencies: ["NiblaMath"]),
    ]
)
