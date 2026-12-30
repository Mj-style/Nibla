import Foundation
import XCTest

@testable import NiblaCore

private func stroke(at x: Int64 = 1000, start: UInt64 = 5) -> Stroke {
    Stroke(
        id: UUID(), tool: "pen", color: "#000000ff", width: 140, dash: "solid", start: start,
        points: Points(x: [x, x + 100], y: [2000, 2100], t: [0, 4]))
}

private func temporaryFolder() -> URL {
    FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
}

/// Shows the page a test has already put in the library.
private struct ThisPage: StartPage {
    let ref: PageRef
    func page(in library: Library) throws -> PageRef { ref }
}

final class CanvasTests: XCTestCase {
    @MainActor
    private func draw(_ stroke: Stroke, on page: OpenPage) throws {
        page.send(.add(list: .items, entry: try .fromStroke(stroke: stroke), place: .end))
        page.finish(stroke)
    }

    /// A library holding one page that says it is version 2.
    private func newerPage(in folder: URL) throws -> (PageRef, String) {
        let id = UUID()
        let saved = try Entry.fromStroke(stroke: stroke()).json()
        let json = """
            {"format":"nibla.page","version":2,"id":"\(id.uuidString.lowercased())","size":{"width":30000,"height":40000},\
            "paper":{"kind":"plain","color":"#fffdf8ff","pattern":"blank"},\
            "items":[\(saved),{"kind":"hologram","glow":3}]}
            """
        let library = try Library.open(folder: folder.path)
        let notebook = try library.newNotebook(name: "Newer", color: nil, parent: nil, pages: [try Page.parse(json: json)])
        return (PageRef(notebook: notebook, page: id), try library.page(id: id).json())
    }

    @MainActor
    func testInkOnAPageComesBackAfterClosing() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        var page: OpenPage? = OpenPage(folder: folder)
        await page?.open()
        XCTAssertEqual(page?.isOpen, true)
        XCTAssertEqual(page?.canEdit, true)
        XCTAssertEqual(page?.status, "Saved")
        XCTAssertEqual(page?.size, PageSize(width: 612, height: 792))
        let drawn = stroke()
        try draw(drawn, on: XCTUnwrap(page))
        await page?.save()
        XCTAssertEqual(page?.status, "Saved")
        page = nil
        let again = OpenPage(folder: folder)
        await again.open()
        XCTAssertEqual(again.strokes, [drawn])
    }

    @MainActor
    func testALibraryThatWontOpenSaysWhyAndIsTriedAgain() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        // A file where the folder should be.
        try Data("in the way".utf8).write(to: folder)
        let page = OpenPage(folder: folder)
        await page.open()
        XCTAssertFalse(page.isOpen)
        XCTAssertTrue(page.hasFailed)
        XCTAssertTrue(page.status.hasPrefix("Couldn't open the page: "), page.status)
        XCTAssertGreaterThan(page.status.count, "Couldn't open the page: ".count)

        try FileManager.default.removeItem(at: folder)
        await page.open()
        XCTAssertTrue(page.isOpen)
        XCTAssertFalse(page.hasFailed)
        XCTAssertEqual(page.status, "Saved")
    }

    @MainActor
    func testAPageFromANewerNiblaOpensButIsNeverChanged() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let (ref, before) = try newerPage(in: folder)
        let page = OpenPage(folder: folder, start: ThisPage(ref: ref))
        await page.open()
        XCTAssertTrue(page.isOpen)
        XCTAssertFalse(page.canEdit)
        XCTAssertEqual(page.strokes.count, 1)
        XCTAssertEqual(page.size, PageSize(width: 300, height: 400))
        XCTAssertEqual(page.paper, .plain(color: "#fffdf8ff"))
        XCTAssertEqual(page.status, "Made by a newer Nibla, so it can be read but not changed")

        try draw(stroke(), on: page)
        await page.save()
        XCTAssertEqual(page.strokes.count, 1)
        XCTAssertEqual(page.status, "Made by a newer Nibla, so it can be read but not changed")
        XCTAssertEqual(try Library.open(folder: folder.path).page(id: ref.page).json(), before)
    }

    /// Replacing a stroke that isn't on the page is something the core hands back.
    @MainActor
    func testInkTheCoreHandsBackIsShownAndKept() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        var page: OpenPage? = OpenPage(folder: folder)
        await page?.open()
        let lost = stroke()
        page?.send(.replace(list: .items, entry: try .fromStroke(stroke: lost)))
        await page?.save()
        XCTAssertEqual(page?.strokes, [lost])
        XCTAssertEqual(page?.status.hasPrefix("Nibla has a bug: "), true)
        XCTAssertEqual(page?.status.hasSuffix("The ink is kept on this iPad."), true)

        // More ink saving fine must not hide that something went wrong.
        let fine = stroke(at: 3000, start: 9)
        try draw(fine, on: XCTUnwrap(page))
        await page?.save()
        XCTAssertEqual(page?.status.hasPrefix("Nibla has a bug: "), true)

        page = nil
        let again = OpenPage(folder: folder)
        await again.open()
        XCTAssertEqual(again.strokes.sorted { $0.start < $1.start }, [lost, fine])
        XCTAssertEqual(again.status, "Some ink couldn't be put on the page. It is kept on this iPad.")
    }

    /// A palm that is taken back must not come back from the kept ink.
    @MainActor
    func testInkTakenBackIsForgotten() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        var page: OpenPage? = OpenPage(folder: folder)
        await page?.open()
        let palm = stroke()
        page?.send(.replace(list: .items, entry: try .fromStroke(stroke: palm)))
        page?.send(.remove(list: .items, id: palm.id))
        await page?.save()
        XCTAssertEqual(page?.strokes, [])
        page = nil
        let again = OpenPage(folder: folder)
        await again.open()
        XCTAssertEqual(again.strokes, [])
    }

    /// Going to the background saves and keeps what was handed back, without waiting for `save`.
    @MainActor
    func testFlushSavesAndKeeps() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        var page: OpenPage? = OpenPage(folder: folder)
        await page?.open()
        let lost = stroke()
        page?.send(.replace(list: .items, entry: try .fromStroke(stroke: lost)))
        await page?.flush()
        XCTAssertEqual(page?.strokes, [lost])
        page = nil
        let again = OpenPage(folder: folder)
        await again.open()
        XCTAssertEqual(again.strokes, [lost])
    }

    func testPageSizesAndColorsAreRead() {
        XCTAssertEqual(PageSize.of(#"{"width":30000,"height":40050}"#), PageSize(width: 300, height: 400.5))
        XCTAssertEqual(PageSize.of("null"), .letter)
        XCTAssertEqual(PageSize.of(#"{"width":0,"height":-1}"#), .letter)
        XCTAssertEqual(PageSize.of(nil), .letter)
        XCTAssertEqual(InkColor("#ff8000ff"), InkColor(red: 1, green: 128.0 / 255, blue: 0, alpha: 1))
        XCTAssertNil(InkColor("#fff"))
        XCTAssertNil(InkColor("#+1234567"))
        XCTAssertNil(InkColor("black"))
    }
}
