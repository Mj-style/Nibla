import XCTest

final class LaunchTests: XCTestCase {
    @MainActor
    func testLaunchShowsWhichBuildIsRunning() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()

        XCTAssertTrue(app.staticTexts["app-name"].waitForExistence(timeout: 30))
        XCTAssertEqual(app.staticTexts["app-name"].label, "Nibla")
        // The build settings fill these in. An unfilled one would show as empty or "unknown".
        XCTAssertNotNil(app.staticTexts["version"].label.wholeMatch(of: /Version \d+/))
        XCTAssertNotNil(app.staticTexts["commit"].label.wholeMatch(of: /Build ([0-9a-f]{7}|local)/))

        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = "launch"
        screenshot.lifetime = .keepAlways
        add(screenshot)
    }

    @MainActor
    func testAppFillsTheWholeScreen() {
        let app = XCUIApplication()
        app.launch()
        XCTAssertTrue(app.staticTexts["app-name"].waitForExistence(timeout: 30))
        XCTAssertEqual(app.windows.firstMatch.frame.size, XCUIScreen.main.screenshot().image.size)
    }
}
