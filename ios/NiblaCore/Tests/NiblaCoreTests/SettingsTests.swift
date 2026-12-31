import Foundation
import XCTest

@testable import NiblaCore

/// The rows of `docs/licenses.md` that are not inside the app, one name for each row.
/// A new row fails the test until it is added here or to the license screen.
private let notInTheApp = [
    "Compute Engine 0.238.0",
    "complex.js 2.4.3, @arnog/colors 0.8.2",
    "Code from other projects, rewritten inside Compute Engine 0.238.0: SymPy, Fungrim, Richardson.jl, enumeratio",
    "opensymbolicrules-ts, rewritten inside Compute Engine 0.238.0",
    "PCG3D and numbers from Cephes, inside Compute Engine 0.238.0",
    "Links in Compute Engine's prime number code",
    "esbuild 0.28.2, with its program for each kind of computer (@esbuild/…)",
    "SymPy 1.14.0, with mpmath 1.3.0",
    "MathNote OCR weights: v9_combined, mixed_v10 (tree_subset and tree_gnn)",
    "MathNote OCR training data",
    "serde 1.0.230, serde_json 1.0.157",  // The reader's own row. The core's is on the screen.
    "Smaller crates that those bring in",  // The reader's too.
    "Handy",
    "GitHub's own build steps (checkout, upload-artifact, download-artifact, upload-pages-artifact, deploy-pages)",
    "Sideloadly",
    "MathWriting",
    "CROHME",
    "[UJI Pen Characters, version 2](https://archive.ics.uci.edu/dataset/177), by F. Prat, M. Castro, D. Llorens, A. Marzal and J. Vilar",
    "[HWRT database of handwritten symbols](https://zenodo.org/records/50022), by Martin Thoma",
    "ajv 8.21.0",
    "tempfile 3.27.0",
    "pytest 9.2.0",
    "ReportLab 5.2.0",
    "Bitstream Vera fonts, from ReportLab",
    "Pillow 13.0.0",
    "pypdf 7.4.2",
    "charset-normalizer, pluggy, iniconfig",
    "Pygments, packaging",
    "Poppler",
    "Test sets in testsets/",
    "frontend-design skill",
    "design-critique and accessibility-review skills, with .claude/CONNECTORS.md",
    "ipados-design-guidelines skill",
    "grill-me, grilling, grill-with-docs and domain-modeling skills",
]

private struct Row: Hashable {
    let item, use, license: String
}

final class SettingsTests: XCTestCase {
    /// The table in `docs/licenses.md`, without the code marks and the links to license texts.
    private func documented() throws -> [Row] {
        let file = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../../docs/licenses.md").standardized
        let text = try String(contentsOf: file, encoding: .utf8).replacingOccurrences(of: "`", with: "")
        var rows: [Row] = []
        var inTable = false
        for line in text.split(whereSeparator: \.isNewline) {
            if line.hasPrefix("| ---") {
                inTable = true
                continue
            }
            if !inTable || !line.hasPrefix("|") {
                inTable = false
                continue
            }
            let cells = line.split(separator: "|").map { $0.trimmingCharacters(in: .whitespaces) }
            let license = cells[2].components(separatedBy: ", [notice](")[0]
            rows.append(Row(item: cells[0], use: cells[1], license: license))
        }
        return rows
    }

    func testTheScreenListsEveryShippedItem() throws {
        let documented = try documented()
        let shown = AppLicenses().licenses
        XCTAssertGreaterThan(documented.count, 40)
        for license in shown {
            let row = Row(item: license.item, use: license.use, license: license.license)
            XCTAssertTrue(documented.contains(row), "licenses.md has no row like: \(row)")
        }
        let known = (shown.map(\.item) + notInTheApp).sorted()
        let all = documented.map(\.item).sorted()
        XCTAssertEqual(
            known, all,
            "Only in licenses.md: \(Set(all).subtracting(known)). Only in the app or this test: \(Set(known).subtracting(all))")
    }

    /// The MPL asks us to say where UniFFI's source is.
    func testUniFFILinksToItsSource() {
        let uniffi = AppLicenses().licenses.first { $0.item.hasPrefix("UniFFI ") }
        XCTAssertEqual(uniffi?.source?.absoluteString, "https://github.com/mozilla/uniffi-rs")
    }
}
