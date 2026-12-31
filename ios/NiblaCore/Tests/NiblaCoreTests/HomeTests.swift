import Foundation
import XCTest

@testable import NiblaCore

final class HomeTests: XCTestCase {
    func testFirstLaunchMakesOnePageAndLaterLaunchesShowIt() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let library = try Library.open(folder: folder.path)
        // A folder that sorts first is not a notebook.
        _ = try library.newFolder(name: "A folder", color: nil, parent: nil)
        let first = try FirstPage().page(in: library)
        let second = try FirstPage().page(in: library)
        XCTAssertEqual(first, second)
        XCTAssertEqual(try library.listing(id: first.notebook).name, "Quick note")
        XCTAssertEqual(try library.pages(notebook: first.notebook).map(\.id), [first.page])
        XCTAssertEqual(try library.contents(folder: nil).count, 2)
    }
}
