import XCTest

/// The toolbar as a writer meets it. The rules behind it are tested without a simulator, in
/// `ios/NiblaCore/Tests/NiblaCoreTests/ToolbarTests.swift`.
final class ToolbarTests: XCTestCase {
    private let everyButton = [
        "Move tools", "Pen", "Ink blue", "Black", "Red", "Green", "Thin", "Medium", "Thick", "Hide tools",
    ]

    /// The tools end at the top, where the other tests expect them.
    private let places = ["Left side", "Right side", "Top"]

    /// The app as the last test left it, and the settings it was started with. Starting it takes
    /// a slow Mac about 17 seconds, so a test that needs the same settings carries on with it.
    @MainActor private static var opened: (app: XCUIApplication, arguments: [String])?

    override func setUp() {
        continueAfterFailure = false
    }

    /// A failed test may leave a menu open, so the next one starts the app again.
    override func tearDown() {
        if testRun?.hasSucceeded != true {
            // XCTest calls this on the main thread, but doesn't say so to the compiler.
            MainActor.assumeIsolated { Self.opened = nil }
        }
    }

    // MARK: Reaching every button

    @MainActor
    func testEveryButtonIsLargeEnoughAndNeverCoversThePage() {
        let app = open()
        for place in places {
            move(app, to: place)
            for name in everyButton {
                let button = app.buttons[name]
                XCTAssertTrue(button.exists, "\(name) is missing at the \(place)")
                XCTAssertTrue(button.isHittable, "\(name) can't be tapped at the \(place)")
                checkSize(of: button, "\(name) at the \(place)")
            }
            checkNothingIsCovered(in: app, "tools at the \(place)")
            keepScreenshot(of: app, named: "tools at the \(place)")
        }
    }

    @MainActor
    func testEveryButtonCanBeReachedSideways() {
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        let app = open()
        XCTAssertTrue(waitUntil { app.frame.width > app.frame.height }, "the iPad is still upright")
        for place in places {
            move(app, to: place)
            for name in everyButton {
                XCTAssertTrue(app.buttons[name].isHittable, "\(name) can't be tapped at the \(place)")
            }
            checkNothingIsCovered(in: app, "sideways, tools at the \(place)")
            keepScreenshot(of: app, named: "sideways, tools at the \(place)")
        }
    }

    /// The narrowest window iPadOS gives an app is 320 points wide.
    @MainActor
    func testEveryButtonCanBeReachedInANarrowWindow() {
        let app = open(["-toolbar.test-width", "320"])
        for place in places {
            move(app, to: place)
            checkTheAreaIsNarrow(in: app)
            reachEveryButton(in: app, place: place, "narrow, \(place)")
            checkNothingIsCovered(in: app, "narrow, \(place)")
        }
    }

    @MainActor
    func testEveryButtonCanBeReachedWithTheLargestText() {
        let app = open(["-toolbar.test-width", "320"] + largestText)
        for place in places {
            move(app, to: place)
            checkTheAreaIsNarrow(in: app)
            reachEveryButton(in: app, place: place, "largest text, \(place)")
            checkNothingIsCovered(in: app, "largest text, \(place)")
        }
    }

    // MARK: Choosing

    @MainActor
    func testColorsAndWidthsShowWhichIsChosen() {
        let app = open()
        app.buttons["Red"].tap()
        XCTAssertTrue(app.buttons["Red"].isSelected)
        XCTAssertFalse(app.buttons["Green"].isSelected)
        app.buttons["Thick"].tap()
        XCTAssertTrue(app.buttons["Thick"].isSelected)
        XCTAssertFalse(app.buttons["Medium"].isSelected)
        draw(in: app)
        app.buttons["Green"].tap()
        XCTAssertFalse(app.buttons["Red"].isSelected)
        app.buttons["Thin"].tap()
        draw(in: app, from: 0.5)
        keepScreenshot(of: app, named: "a thick red line and a thin green one")
    }

    @MainActor
    func testASecondTapOpensThePenMenu() {
        let app = open()
        for place in places {
            move(app, to: place)
            // The pen is in hand already, so this is the second tap.
            app.buttons["Pen"].tap()
            let thickness = app.sliders["Thickness"]
            XCTAssertTrue(appears(thickness), "no menu at the \(place)")
            for missing in ["Fountain", "Brush", "Dashed", "Smoothing"] {
                XCTAssertFalse(app.descendants(matching: .any)[missing].exists, "\(missing) doesn't work yet")
            }
            let teal = app.buttons["Teal"]
            checkSize(of: teal, "Teal")
            teal.tap()
            XCTAssertTrue(teal.isSelected)
            keepScreenshot(of: app, named: "pen menu, \(place)")
            // A tap beside a menu closes it.
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.9)).tap()
            XCTAssertTrue(waitUntil { !thickness.exists }, "the menu stayed open at the \(place)")
        }
    }

    @MainActor
    func testThePenMenuWorksWithTheLargestText() {
        let app = open(largestText)
        app.buttons["Pen"].tap()
        XCTAssertTrue(appears(app.sliders["Thickness"]))
        keepScreenshot(of: app, named: "pen menu, largest text")
        let last = app.buttons["Brown"]
        if !last.isHittable {
            app.scrollViews.containing(.slider, identifier: "Thickness").firstMatch.swipeUp()
        }
        last.tap()
        XCTAssertTrue(last.isSelected)
    }

    // MARK: Moving and hiding

    @MainActor
    func testDraggingTheGripMovesTheToolsAndKeepsTheInk() {
        let app = open()
        move(app, to: "Top")
        let page = app.descendants(matching: .any)["page"]
        let before = app.staticTexts["strokes"].label
        draw(in: app)
        let count = app.staticTexts["strokes"]
        XCTAssertTrue(waitUntil { count.label != before })
        let after = count.label
        let wide = page.frame

        drag(app.buttons["Move tools"], to: 0.03, in: app)
        XCTAssertTrue(waitUntil { app.buttons["Move tools"].valueText == "Left side" })
        checkNothingIsCovered(in: app, "after a drag to the left")
        XCTAssertGreaterThan(page.frame.minX, wide.minX, "the page should move over")
        XCTAssertEqual(count.label, after)

        drag(app.buttons["Move tools"], to: 0.97, in: app)
        XCTAssertTrue(waitUntil { app.buttons["Move tools"].valueText == "Right side" })
        checkNothingIsCovered(in: app, "after a drag to the right")
        XCTAssertEqual(count.label, after)
        draw(in: app, from: 0.5)
        XCTAssertTrue(waitUntil { count.label != after }, "the page stopped taking ink")
        keepScreenshot(of: app, named: "ink after moving the tools")

        drag(app.buttons["Move tools"], to: 0.5, in: app)
        XCTAssertTrue(waitUntil { app.buttons["Move tools"].valueText == "Top" })
    }

    /// Not everyone can drag, and VoiceOver can't.
    @MainActor
    func testATapOnTheGripOffersTheOtherPlaces() {
        let app = open()
        move(app, to: "Top")
        app.buttons["Move tools"].tap()
        let left = app.buttons["Move to the left side"]
        XCTAssertTrue(appears(left))
        keepScreenshot(of: app, named: "places for the tools")
        left.tap()
        XCTAssertTrue(waitUntil { app.buttons["Move tools"].valueText == "Left side" })
        move(app, to: "Top")
    }

    @MainActor
    func testChoicesSurviveARelaunch() {
        var app = open()
        app.buttons["Red"].tap()
        app.buttons["Thick"].tap()
        app.buttons["Move tools"].tap()
        let right = app.buttons["Move to the right side"]
        if appears(right) {
            right.tap()
        }
        XCTAssertTrue(waitUntil { app.buttons["Move tools"].valueText == "Right side" })
        app.terminate()

        app = open()
        XCTAssertEqual(app.buttons["Move tools"].valueText, "Right side")
        XCTAssertTrue(app.buttons["Red"].isSelected)
        XCTAssertTrue(app.buttons["Thick"].isSelected)
        app.buttons["Hide tools"].tap()
        XCTAssertTrue(appears(app.buttons["Show tools"]))
        app.terminate()

        app = open()
        let show = app.buttons["Show tools"]
        XCTAssertTrue(show.exists)
        XCTAssertFalse(app.buttons["Pen"].exists)
        checkSize(of: show, "Show tools")
        checkNothingIsCovered(in: app, "hidden tools", row: show)
        keepScreenshot(of: app, named: "hidden tools")
        show.tap()
        XCTAssertTrue(appears(app.buttons["Pen"]))
        XCTAssertEqual(app.buttons["Move tools"].valueText, "Right side")

        move(app, to: "Top")
        app.buttons["Ink blue"].tap()
        app.buttons["Medium"].tap()
    }

    @MainActor
    func testTheToolsInTheDark() throws {
        let app = open(["-toolbar.place", "top", "-toolbar.test-dark", "YES"])
        app.buttons["Pen"].tap()
        XCTAssertTrue(appears(app.sliders["Thickness"]))
        XCTAssertLessThan(try brightness(atTheEdgeOf: app), 0.3, "the screen isn't dark")
        keepScreenshot(of: app, named: "pen menu, dark")
    }

    // MARK: Helpers

    private let largestText = ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]

    /// Opens the app and waits for its page. A setting named in `arguments` wins over the saved one.
    /// After `terminate()` the app always starts again.
    @MainActor
    private func open(_ arguments: [String] = []) -> XCUIApplication {
        if let opened = Self.opened, opened.arguments == arguments, opened.app.state == .runningForeground {
            return opened.app
        }
        let app = XCUIApplication()
        app.launchArguments = arguments
        app.launch()
        XCTAssertTrue(appears(app.descendants(matching: .any)["page"], within: 30), "the page never opened")
        Self.opened = (app, arguments)
        return app
    }

    /// `waitForExistence` takes a second even when the element is there already, and these tests
    /// wait about 60 times.
    @MainActor
    private func appears(_ element: XCUIElement, within seconds: TimeInterval = 10) -> Bool {
        if element.exists {
            return true
        } else {
            return element.waitForExistence(timeout: seconds)
        }
    }

    /// GitHub's Macs are slow, so a change can take a while to show.
    @MainActor
    private func waitUntil(_ isTrue: () -> Bool) -> Bool {
        let end = Date.now + 15
        while Date.now < end {
            if isTrue() {
                return true
            }
            RunLoop.current.run(until: .now + 0.2)
        }
        return isTrue()
    }

    /// Starting the app again for each place would take a slow Mac too long.
    @MainActor
    private func move(_ app: XCUIApplication, to place: String) {
        let grip = app.buttons["Move tools"]
        XCTAssertTrue(appears(grip))
        if grip.valueText != place {
            grip.tap()
            let choice = app.buttons["Move to the \(place.lowercased())"]
            XCTAssertTrue(appears(choice))
            choice.tap()
        }
        XCTAssertTrue(waitUntil { grip.valueText == place })
    }

    @MainActor
    private func drag(_ grip: XCUIElement, to across: Double, in app: XCUIApplication) {
        grip.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).press(
            forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: across, dy: 0.5)),
            withVelocity: .default, thenHoldForDuration: 0.3)
    }

    @MainActor
    private func draw(in app: XCUIApplication, from height: Double = 0.2) {
        let page = app.descendants(matching: .any)["page"]
        page.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: height)).press(
            forDuration: 0.05, thenDragTo: page.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: height + 0.1)))
    }

    /// Scrolls the row until each button has been in reach.
    @MainActor
    private func reachEveryButton(in app: XCUIApplication, place: String, _ name: String) {
        keepScreenshot(of: app, named: name)
        var left = everyButton
        for _ in 0..<8 {
            for button in left where app.buttons[button].exists && app.buttons[button].isHittable {
                // A button at the edge can be cut off. It counts once all of it shows.
                let size = app.buttons[button].frame.size
                if size.width >= 43.9, size.height >= 43.9 {
                    left.removeAll { $0 == button }
                }
            }
            if left.isEmpty {
                return
            }
            let row = app.otherElements["tools"]
            let from: CGVector
            let to: CGVector
            if place == "Top" {
                from = CGVector(dx: 0.55, dy: 0.5)
                to = CGVector(dx: 0.3, dy: 0.5)
            } else {
                from = CGVector(dx: 0.5, dy: 0.6)
                to = CGVector(dx: 0.5, dy: 0.4)
            }
            // Slow, and still before it lets go. A flick rolls on to the end of the row, past
            // buttons that a person could stop at.
            row.coordinate(withNormalizedOffset: from).press(
                forDuration: 0.05, thenDragTo: row.coordinate(withNormalizedOffset: to),
                withVelocity: .slow, thenHoldForDuration: 0.3)
        }
        XCTFail("out of reach, or too small: \(left), \(name)")
    }

    /// Without this, the tests of narrow windows would pass on a wide one.
    @MainActor
    private func checkTheAreaIsNarrow(in app: XCUIApplication) {
        let tools = app.otherElements["tools"].frame
        let page = app.descendants(matching: .any)["page"].frame
        XCTAssertLessThan(tools.union(page).width, 321, "tools \(tools), page \(page)")
    }

    /// From 0, black, to 1, white, halfway down the left edge.
    @MainActor
    private func brightness(atTheEdgeOf app: XCUIApplication) throws -> Double {
        let image = try XCTUnwrap(app.screenshot().image.cgImage)
        let dot = try XCTUnwrap(image.cropping(to: CGRect(x: 2, y: image.height / 2, width: 1, height: 1)))
        // No memory is given, so the drawing makes its own. Its row may be longer than one dot.
        let drawing = try XCTUnwrap(
            CGContext(
                data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceGray(),
                bitmapInfo: CGImageAlphaInfo.none.rawValue))
        drawing.draw(dot, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        let shade = try XCTUnwrap(drawing.data).load(as: UInt8.self)
        return Double(shade) / 255
    }

    /// 44 points is the smallest size a finger can hit without care.
    @MainActor
    private func checkSize(of element: XCUIElement, _ name: String) {
        let size = element.frame.size
        // Places on screen are rounded to its dots, so a true 44 can read as 43.99.
        XCTAssertGreaterThanOrEqual(size.width, 43.9, name)
        XCTAssertGreaterThanOrEqual(size.height, 43.9, name)
    }

    /// The first line can only be covered if the tools and the page overlap.
    @MainActor
    private func checkNothingIsCovered(in app: XCUIApplication, _ name: String, row: XCUIElement? = nil) {
        let tools = (row ?? app.otherElements["tools"]).frame
        let page = app.descendants(matching: .any)["page"].frame
        XCTAssertFalse(tools.isEmpty, name)
        XCTAssertGreaterThan(page.width, 100, name)
        let shared = tools.intersection(page)
        XCTAssertTrue(shared.isNull || shared.width < 0.5 || shared.height < 0.5, "\(name): \(tools) covers \(page)")
        XCTAssertTrue(app.frame.contains(tools), "\(name): \(tools) is partly off the screen")
    }

    @MainActor
    private func keepScreenshot(of app: XCUIApplication, named name: String) {
        // The app's own picture is cut off while the iPad is sideways. The screen's isn't.
        let screenshot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        screenshot.name = name
        screenshot.lifetime = .keepAlways
        add(screenshot)
    }
}

extension XCUIElement {
    /// What VoiceOver says after the name.
    @MainActor fileprivate var valueText: String {
        value as? String ?? ""
    }
}
