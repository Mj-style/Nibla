import XCTest

final class SavingTests: XCTestCase {
    /// The promise of version 3: force-quitting loses at most the last second.
    @MainActor
    func testInkSurvivesAForceQuit() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()
        let before = try strokes(in: app)

        let page = app.descendants(matching: .any)["page"]
        page.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.3))
            .press(forDuration: 0.05, thenDragTo: page.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.5)))
        page.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7)).tap()
        // GitHub's Macs are slow, so a touch can arrive late. One that never arrives still fails.
        let count = app.staticTexts["strokes"]
        XCTAssertTrue(count.wait(for: \.label, toEqual: "\(before + 2) strokes", timeout: 15), "it says: \(count.label)")
        let saved = app.staticTexts["status"]
        XCTAssertTrue(saved.wait(for: \.label, toEqual: "Saved", timeout: 10), "it says: \(saved.label)")
        keepScreenshot(of: app, named: "before the force quit")

        app.terminate()
        app.launch()
        XCTAssertEqual(try strokes(in: app), before + 2)
        keepScreenshot(of: app, named: "after the force quit")
    }

    /// The number on screen, once the page is open.
    @MainActor
    private func strokes(in app: XCUIApplication) throws -> Int {
        XCTAssertTrue(app.descendants(matching: .any)["page"].waitForExistence(timeout: 30), "the page never opened")
        let label = app.staticTexts["strokes"].label
        return try XCTUnwrap(Int(label.prefix { $0.isNumber }), "it says: \(label)")
    }

    @MainActor
    private func keepScreenshot(of app: XCUIApplication, named name: String) {
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = name
        screenshot.lifetime = .keepAlways
        add(screenshot)
    }
}
