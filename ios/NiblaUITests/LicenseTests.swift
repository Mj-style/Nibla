import XCTest

final class LicenseTests: XCTestCase {
    /// What the list holds is tested without a simulator. This checks that it can be reached.
    @MainActor
    func testTheLicenseScreenOpensAndCloses() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()

        let button = app.buttons["Licenses"]
        XCTAssertTrue(button.waitForExistence(timeout: 30))
        XCTAssertGreaterThanOrEqual(button.frame.height, 44)
        button.tap()
        XCTAssertTrue(app.staticTexts["SQLite (inside libsqlite3-sys)"].waitForExistence(timeout: 15))
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = "licenses"
        screenshot.lifetime = .keepAlways
        add(screenshot)

        app.buttons["Done"].tap()
        XCTAssertTrue(button.waitForExistence(timeout: 15))
    }
}
