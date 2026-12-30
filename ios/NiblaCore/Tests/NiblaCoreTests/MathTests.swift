import Foundation
import XCTest

@testable import NiblaCore

final class MathTests: XCTestCase {
    func testAPageGivesItsLinesOfMath() throws {
        let example = URL(fileURLWithPath: #filePath)
            .appendingPathComponent("../../../../../formats/examples/typed-slip.json").standardized
        let page = try Page.parse(json: String(contentsOf: example, encoding: .utf8))
        XCTAssertEqual(page.mathLines.count, 5)
    }
}
