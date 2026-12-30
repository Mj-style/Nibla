import XCTest

@testable import NiblaCore

final class TabsTests: XCTestCase {
    func testTheOnlyTabShowsHome() {
        XCTAssertEqual(OneTab().front, .home)
    }
}
