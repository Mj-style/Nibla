import Foundation
import XCTest

@testable import NiblaCore

let paper = ##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##
let letter = #"{"width":61200,"height":79200}"#

final class LibraryTests: XCTestCase {
    private var folder = URL(fileURLWithPath: "/")

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: folder)  // Not every test makes one.
    }

    private func open() throws -> Library { try Library.open(folder: folder.path) }

    private func libraryWithPage() throws -> (Library, UUID) {
        let library = try open()
        let page = try Page.blank(size: letter, paper: paper)
        _ = try library.newNotebook(name: "Test", color: nil, parent: nil, pages: [page])
        return (library, page.id())
    }

    private func object(_ json: String) throws -> NSDictionary {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? NSDictionary)
    }

    func testEveryExamplePageComesBackWithNothingLost() throws {
        let formats = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../../formats/examples").standardized
        var saved: [UUID: NSDictionary] = [:]
        var library: Library? = try open()
        for file in try FileManager.default.contentsOfDirectory(at: formats, includingPropertiesForKeys: nil) {
            let json = try String(contentsOf: file, encoding: .utf8)
            let before = try object(json)
            guard before["format"] as? String == "nibla.page" else { continue }
            let page = try Page.parse(json: json)
            _ = try library?.newNotebook(name: file.lastPathComponent, color: nil, parent: nil, pages: [page])
            saved[page.id()] = before
        }
        XCTAssertGreaterThanOrEqual(saved.count, 4)
        library = nil  // Closes it, so the next one reads from the disk.
        let reopened = try open()
        for (id, before) in saved {
            XCTAssertEqual(try object(reopened.page(id: id).json()), before)
        }
    }

    func testStrokesComeBackExactly() throws {
        var (library, page): (Library?, UUID) = try libraryWithPage()
        let pencil = Stroke(
            id: UUID(), tool: "pen", color: "#1a1a1aff", width: 140, dash: "dashed", start: 1_798_390_832_800,
            points: Points(
                x: [9000, 9210, -5], y: [1, 2, 3], t: [0, 4, 9], force: [10, 11, 12], altitude: [20, 21, 22],
                azimuth: [30, 31, 32], roll: [-40, 41, 42], width: [50, 51, 52]))
        var finger = pencil
        finger.id = UUID()
        finger.points = Points(x: [1], y: [2], t: [0])
        for stroke in [pencil, finger] {
            try library?.change(page: page, changes: [.add(list: .items, entry: .fromStroke(stroke: stroke), place: .end)])
        }
        library = nil
        let entries = try open().page(id: page).list(list: .items)
        XCTAssertEqual(try entries.map { try $0.stroke() }, [pencil, finger])
        XCTAssertEqual(entries.map { $0.kind() }, ["stroke", "stroke"])
        XCTAssertEqual(entries.map { $0.id() }, [pencil.id, finger.id])
    }

    func testChangesArriveInOrder() throws {
        let (library, page) = try libraryWithPage()
        let (a, b, c) = (UUID(), UUID(), UUID())
        func entry(_ id: UUID, _ note: String) throws -> Entry {
            try .parse(json: #"{"id":"\#(id.uuidString.lowercased())","note":"\#(note)"}"#)
        }
        try library.change(page: page, changes: [
            .add(list: .items, entry: entry(a, "a"), place: .end),
            .add(list: .items, entry: entry(b, "b"), place: .start),
            .add(list: .items, entry: entry(c, "c"), place: .after(b)),
            .replace(list: .items, entry: entry(a, "new")),
            .set(field: "bookmark", json: #"{"note":"é"}"#),
        ])
        var read = try library.page(id: page)
        XCTAssertEqual(read.list(list: .items).map { $0.id() }, [b, c, a])
        XCTAssertTrue(try XCTUnwrap(read.list(list: .items).last).json().contains("new"))
        XCTAssertEqual(read.field(name: "bookmark"), #"{"note":"é"}"#)
        XCTAssertTrue(read.list(list: .lines).isEmpty)

        library.change(page: page, changes: [.remove(list: .items, id: c), .set(field: "bookmark", json: nil)])
        read = try library.page(id: page)
        XCTAssertEqual(read.list(list: .items).map { $0.id() }, [b, a])
        XCTAssertNil(read.field(name: "bookmark"))
    }

    func testChangingAStrokeKeepsWhatANewerNiblaAdded() throws {
        let id = UUID()
        let newer = try Entry.parse(json: ##"""
            {"id":"\##(id.uuidString.lowercased())","kind":"stroke","tool":"pen","color":"#000000ff","width":100,
            "dash":"solid","start":5,"glow":7,"points":{"x":[1,1],"y":[2,0],"t":[0,3],"tilt":[8,9]}}
            """##)
        var stroke = try newer.stroke()
        XCTAssertEqual(stroke.points.x, [1, 2])
        stroke.points.x = [10, 20]
        let moved = try newer.withStroke(stroke: stroke).withField(field: "color", json: ##""#ff0000ff""##)
        let json = try object(moved.json())
        XCTAssertEqual(json["glow"] as? Int, 7)
        XCTAssertEqual((json["points"] as? NSDictionary)?["tilt"] as? [Int], [8, 9])
        XCTAssertEqual(try moved.stroke().points.x, [10, 20])
        XCTAssertEqual(try moved.stroke().color, "#ff0000ff")
    }

    func testErrorsSayWhatWentWrong() throws {
        let (library, page) = try libraryWithPage()
        let missing = UUID()
        XCTAssertThrowsError(try library.page(id: missing)) { XCTAssertEqual($0 as? NiblaError, .NoSuchPage(missing)) }
        XCTAssertThrowsError(try Page.parse(json: "not a page")) {
            guard case .Broken = $0 as? NiblaError else { return XCTFail("\($0)") }
        }
        XCTAssertNil(library.trouble())
        XCTAssertEqual(describe(error: .Full), "the device is full")
        XCTAssertEqual(describe(error: .UnsupportedFile), "this file isn't a PDF, PNG or JPEG")
        let fingerprint = String(repeating: "0f", count: 32)
        XCTAssertEqual(describe(error: .NoSuchFile(fingerprint)), "file \(fingerprint) is not in the library")

        // A change that makes no sense is handed back with its ink.
        let stroke = Stroke(
            id: UUID(), tool: "pen", color: "#000000ff", width: 100, dash: "solid", start: 0,
            points: Points(x: [1], y: [2], t: [0]))
        try library.change(page: page, changes: [.replace(list: .items, entry: .fromStroke(stroke: stroke))])
        try library.save()
        let rejected = library.takeRejected()
        XCTAssertEqual(rejected.map(\.page), [page])
        XCTAssertEqual(rejected.map(\.why), [.NoSuchEntry(stroke.id)])
        guard case .replace(.items, let entry)? = rejected.first?.changes.first else { return XCTFail() }
        XCTAssertEqual(try entry.stroke(), stroke)
        XCTAssertTrue(library.takeRejected().isEmpty)
    }

    /// The core's own tests cover a page that isn't saved yet, which needs a failing disk.
    func testASavedPageSaysSo() throws {
        let (library, page) = try libraryWithPage()
        library.change(page: page, changes: [.set(field: "bookmark", json: #"{"note":"a"}"#)])
        try library.save()
        let read = try library.page(id: page)
        XCTAssertEqual(read.field(name: "bookmark"), #"{"note":"a"}"#)
        XCTAssertFalse(read.hasUnsavedChanges())
    }

    func testFoldersNotebooksAndPages() throws {
        let library = try open()
        let math = try library.newFolder(name: "Math", color: "#ff0000ff", parent: nil)
        let pages = try (0..<3).map { _ in try Page.blank(size: "null", paper: paper) }
        let book = try library.newNotebook(name: "Week 1", color: nil, parent: math, pages: pages)
        let ids = pages.map { $0.id() }
        let listing = try library.listing(id: book)
        XCTAssertEqual(listing.name, "Week 1")
        XCTAssertEqual(listing.kind, .notebook)
        XCTAssertEqual(listing.parent, math)
        XCTAssertEqual(listing.pages, 3)
        XCTAssertEqual(try library.contents(folder: nil).map(\.color), ["#ff0000ff"])
        XCTAssertEqual(try library.contents(folder: math).map(\.id), [book])

        try library.rename(id: book, name: "Week 2")
        try library.recolor(id: book, color: "#00ff00ff")
        try library.moveTo(ids: [book], parent: nil)
        XCTAssertEqual(try library.contents(folder: nil).map(\.name), ["Math", "Week 2"])
        XCTAssertEqual(try library.listing(id: book).color, "#00ff00ff")
        XCTAssertThrowsError(try library.moveTo(ids: [math], parent: book)) {
            XCTAssertEqual($0 as? NiblaError, .WrongKind(book))
        }

        try library.movePages(pages: [ids[2]], notebook: book, place: .start)
        try library.deletePages(pages: [ids[1]])
        XCTAssertEqual(try library.pages(notebook: book).map(\.id), [ids[2], ids[0]])
        XCTAssertEqual(try library.deletedPages(notebook: book).map(\.id), [ids[1]])
        try library.restorePages(pages: [ids[1]])
        let extra = try Page.blank(size: "null", paper: paper)
        try library.addPages(notebook: book, place: .after(ids[2]), pages: [extra])
        XCTAssertEqual(try library.pages(notebook: book).count, 4)
        XCTAssertEqual(try library.pages(notebook: book)[1].id, extra.id())

        try library.delete(ids: [book])
        XCTAssertEqual(try library.deleted().map(\.id), [book])
        XCTAssertNotNil(try library.listing(id: book).deleted)
        try library.restore(ids: [book])
        XCTAssertTrue(try library.deleted().isEmpty)
    }

    func testWaitingForTheDiskHappensOffTheMainThread() async throws {
        let (library, page) = try libraryWithPage()
        let (id, onMain) = try await offMain { (try library.page(id: page).id(), Thread.isMainThread) }
        XCTAssertEqual(id, page)
        XCTAssertFalse(onMain)
        do {
            _ = try await offMain { try library.page(id: UUID()) }
            XCTFail("it must pass errors on")
        } catch is NiblaError {}
    }
}
