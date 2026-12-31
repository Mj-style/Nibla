import Foundation
import XCTest

@testable import NiblaCore

/// The notes core and the handwriting reader are in one library. These use both at once.
final class ReaderTests: XCTestCase {
    private var folder = URL(fileURLWithPath: "/")

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: folder)
    }

    /// The real weights, which aren't in git. Without them these tests fail, and never skip.
    private func weights() throws -> URL {
        let file = URL(fileURLWithPath: #filePath)
            .appendingPathComponent("../../../../../reader/data/mathnote.safetensors").standardized
        if !FileManager.default.fileExists(atPath: file.path) {
            XCTFail("Run `python3 reader/tools/get_mathnote.py` first")
        }
        return file
    }

    private func stroke(_ x: [Int64], _ y: [Int64]) -> Stroke {
        Stroke(
            id: UUID(), tool: "pen", color: "#1a1a1aff", width: 140, dash: "solid", start: 1_798_390_832_800,
            points: Points(x: x, y: y, t: x.indices.map { Int64($0) }))
    }

    /// Made-up strokes, not anyone's handwriting: 1 + 1, in hundredths of a point.
    private func onePlusOne() -> [Stroke] {
        let y: [Int64] = [1400, 1200, 1000, 2000, 3000]
        return [
            stroke([500, 700, 900, 900, 900], y),
            stroke([2000, 2500, 3000], [2200, 2200, 2200]),
            stroke([2500, 2500, 2500], [1700, 2200, 2700]),
            stroke([3500, 3700, 3900, 3900, 3900], y),
        ]
    }

    private func libraryFolder() -> String { folder.appendingPathComponent("library").path }

    /// Puts the strokes on a new page, without waiting for them to be saved.
    private func write(_ strokes: [Stroke], in library: Library) throws -> UUID {
        let page = try Page.blank(size: letter, paper: paper)
        _ = try library.newNotebook(name: "Test", color: nil, parent: nil, pages: [page])
        for stroke in strokes {
            try library.change(
                page: page.id(), changes: [.add(list: .items, entry: .fromStroke(stroke: stroke), place: .end)])
        }
        return page.id()
    }

    private func savedStrokes(on page: UUID) throws -> [Stroke] {
        try Library.open(folder: libraryFolder()).page(id: page).list(list: .items).map { try $0.stroke() }
    }

    func testSavesStrokesAndReadsThemInOneProcess() throws {
        let reader = try LineReader.open(file: weights().path)
        let strokes = onePlusOne()
        var library: Library? = try Library.open(folder: libraryFolder())
        let page = try write(strokes, in: XCTUnwrap(library))
        let line = try XCTUnwrap(library).page(id: page).list(list: .items)

        let reading = try XCTUnwrap(reader.read(strokes: line))
        XCTAssertEqual(reading.latex, "1+1")
        XCTAssertEqual(reading.unread, [])
        let json = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(reading.json.utf8)) as? [String: Any])
        let symbols = try XCTUnwrap(json["symbols"] as? [[String: Any]])
        let ids = strokes.map { $0.id.uuidString.lowercased() }
        XCTAssertEqual(symbols.map { $0["strokes"] as? [String] }, [[ids[0]], [ids[1], ids[2]], [ids[3]]])

        try library?.save()
        library = nil  // Closes it, so the next one reads from the disk.
        XCTAssertEqual(try savedStrokes(on: page), strokes)
        XCTAssertNil(try reader.read(strokes: []))
    }

    func testMissingOrDamagedWeightsAreAnErrorAndInkIsStillSaved() throws {
        let strokes = onePlusOne()
        var library: Library? = try Library.open(folder: libraryFolder())
        let page = try write(strokes, in: XCTUnwrap(library))

        let file = folder.appendingPathComponent("weights")
        XCTAssertThrowsError(try LineReader.open(file: file.path)) { error in
            XCTAssertEqual(error as? ReaderError, .MissingWeights)
        }
        let whole = try Data(contentsOf: weights())
        for damaged in [Data(), whole.prefix(1000), whole.dropLast(1)] {
            try damaged.write(to: file)
            XCTAssertThrowsError(try LineReader.open(file: file.path)) { error in
                guard let error = error as? ReaderError, case .DamagedWeights = error else {
                    return XCTFail("\(error)")
                }
                XCTAssertTrue(describeReader(error: error).hasPrefix("the handwriting reader's file is damaged"))
            }
        }

        try library?.save()
        library = nil
        XCTAssertEqual(try savedStrokes(on: page), strokes)
    }
}
