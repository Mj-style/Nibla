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
            MainActor.assumeIsolated {
                Self.opened = nil
                // A failed test stops at once, without its own way back.
                XCUIDevice.shared.orientation = .portrait
            }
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

    /// The page screen keeps 16 points free on each side, so the narrowest window leaves 288.
    @MainActor
    func testEveryButtonCanBeReachedAt288PointsWithTheLargestText() {
        let app = open(["-toolbar.test-width", "288"] + largestText)
        for place in places {
            move(app, to: place)
            checkTheAreaIsNarrow(in: app, 288)
            // So little of the row shows at once that it has to go in smaller steps.
            reachEveryButton(in: app, place: place, "288 points, largest text, \(place)", from: 0.45, by: 0.17, tries: 14)
            checkNothingIsCovered(in: app, "288 points, largest text, \(place)")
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
            // A tap beside a menu closes it, and that is all it does.
            let strokes = app.staticTexts["strokes"].label
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.9)).tap()
            XCTAssertTrue(waitUntil { !thickness.exists }, "the menu stayed open at the \(place)")
            // Finger ink counts after a second.
            RunLoop.current.run(until: .now + 2)
            XCTAssertEqual(app.staticTexts["strokes"].label, strokes, "the tap left a dot at the \(place)")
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

    // MARK: Ink while the tools change

    /// The app itself moves the tools a second after the stroke begins, as the other hand could.
    @MainActor
    func testAStrokeKeepsItsShapeWhileTheToolsMove() throws {
        try writeALine(whileTheToolsGoFrom: "top", to: "left", color: "#d000d0ff")
        try writeALine(whileTheToolsGoFrom: "left", to: "right", color: "#ff7700ff")
    }

    @MainActor
    func testAStrokeKeepsItsShapeWhileTheToolsHide() throws {
        try writeALine(whileTheToolsGoFrom: "right", to: "hide", color: "#7700ffff")
    }

    /// The page can't stay where it is when its window gets another size. What was written
    /// until then must stay, and the rest must not bend it.
    @MainActor
    func testAStrokeKeepsItsShapeWhenTheWindowGetsNarrow() throws {
        let app = openForAStroke("top", "narrow", color: "#00a0a0ff")
        let count = app.staticTexts["strokes"]
        let before = count.label
        writeALine(in: app, at: 0.35)
        XCTAssertTrue(waitUntil { self.page(of: app).frame.width < 321 }, "the window never got narrow")
        keepScreenshot(of: app, named: "a line while the window got narrow")
        XCTAssertTrue(waitUntil { count.label != before }, "the stroke is lost")
        // The page still takes ink, and the tools still move.
        let after = count.label
        app.buttons["Black"].tap()
        draw(in: app, from: 0.5)
        XCTAssertTrue(waitUntil { count.label != after }, "the page stopped taking ink")
        move(app, to: "Left side")
        move(app, to: "Top")
        try checkTheSavedLine(in: app, 0x00a0a0, "while the window got narrow")
    }

    @MainActor
    func testAStrokeKeepsItsShapeWhenTheIPadTurns() throws {
        let app = openForAStroke("top", "turn", color: "#008800ff")
        let count = app.staticTexts["strokes"]
        let before = count.label
        writeALine(in: app, at: 0.35)
        XCTAssertTrue(waitUntil { app.frame.width > app.frame.height }, "the iPad never turned")
        keepScreenshot(of: app, named: "a line while the iPad turned")
        XCTAssertTrue(waitUntil { count.label != before }, "the stroke is lost")
        try checkTheSavedLine(in: app, 0x008800, "while the iPad turned")
    }

    /// iPadOS may take a short stroke for the tap that closes the menu, so this writes both.
    @MainActor
    func testAStrokeWithThePenMenuOpenLeavesInk() throws {
        try writeALineOverTheMenu(openForAStroke("right", "nothing", color: "#ff0088ff"), at: 0.85, 0xff0088, "menu at the right")
        let app = openForAStroke("top", "nothing", color: "#0044ffff")
        try writeALineOverTheMenu(app, at: 0.85, 0x0044ff, "menu at the top")

        let count = app.staticTexts["strokes"]
        let thickness = app.sliders["Thickness"]
        for way in [CGVector(dx: 30, dy: 0), CGVector(dx: 0, dy: 14)] {
            let before = count.label
            app.buttons["Pen"].tap()
            XCTAssertTrue(appears(thickness))
            let start = page(of: app).coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.7))
            start.press(forDuration: 0, thenDragTo: start.withOffset(way), withVelocity: .default, thenHoldForDuration: 0)
            XCTAssertTrue(waitUntil { !thickness.exists }, "a stroke by \(way) left the menu open")
            XCTAssertTrue(waitUntil { count.label != before }, "a stroke by \(way) left no ink")
        }
    }

    /// In a narrow window iPadOS shows the menu as a sheet, which covers the lower half.
    @MainActor
    func testAStrokeAboveThePenMenuAsASheetLeavesInk() throws {
        let app = openForAStroke("top", "nothing", color: "#88cc00ff", ["-toolbar.test-compact", "YES"])
        try writeALineOverTheMenu(app, at: 0.2, 0x88cc00, "menu as a sheet")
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
        let app = open(["-toolbar.place", "top", "-toolbar.test-dark", "YES", "-toolbar.pen-color", "#1c1e22ff"])
        app.buttons["Pen"].tap()
        XCTAssertTrue(appears(app.sliders["Thickness"]))
        XCTAssertLessThan(try brightness(atTheEdgeOf: app), 0.3, "the screen isn't dark")
        keepScreenshot(of: app, named: "pen menu, dark")
    }

    /// In a narrow window the grip starts close to the left side.
    @MainActor
    func testASmallDragInANarrowWindowLeavesTheToolsAtTheTop() {
        let app = open(["-toolbar.test-width", "288"])
        move(app, to: "Top")
        let grip = app.buttons["Move tools"]
        let middle = grip.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        for way in [CGVector(dx: -8, dy: 40), CGVector(dx: 14, dy: 0), CGVector(dx: 0, dy: 60)] {
            middle.press(forDuration: 0.1, thenDragTo: middle.withOffset(way), withVelocity: .slow, thenHoldForDuration: 0.3)
            RunLoop.current.run(until: .now + 0.5)
            XCTAssertEqual(grip.valueText, "Top", "after a drag by \(way)")
        }
        middle.press(
            forDuration: 0.1, thenDragTo: middle.withOffset(CGVector(dx: -24, dy: 0)), withVelocity: .slow,
            thenHoldForDuration: 0.3)
        XCTAssertTrue(waitUntil { grip.valueText == "Left side" }, "a real drag to the left does nothing")
        move(app, to: "Top")
    }

    // MARK: Lines that must stay straight

    /// Starts the app for one line in a color that nothing else on the screen has. `change` is
    /// what happens a second after the stroke begins.
    @MainActor
    private func openForAStroke(_ place: String, _ change: String, color: String, _ more: [String] = []) -> XCUIApplication {
        let app = open(
            [
                "-toolbar.place", place, "-toolbar.hidden", "NO", "-toolbar.test-during-stroke", change, "-toolbar.pen-color",
                color,
            ] + more)
        // A thin line has no dot of its full color on a small page.
        app.buttons["Thick"].tap()
        return app
    }

    /// Writes a level line that takes about 3.5 seconds, over 0.6 of the page's width.
    @MainActor
    private func writeALine(in app: XCUIApplication, at height: Double) {
        let page = self.page(of: app)
        page.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: height)).press(
            forDuration: 0.05, thenDragTo: page.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: height)),
            withVelocity: XCUIGestureVelocity(rawValue: 120), thenHoldForDuration: 0.1)
    }

    @MainActor
    private func writeALine(whileTheToolsGoFrom place: String, to change: String, color: String) throws {
        let app = openForAStroke(place, change, color: color)
        let before = app.staticTexts["strokes"].label
        writeALine(in: app, at: 0.35)
        XCTAssertTrue(waitUntil { app.staticTexts["strokes"].label != before }, "the stroke is lost")
        let show = app.buttons["Show tools"]
        if change == "hide" {
            XCTAssertTrue(appears(show), "the tools never hid")
        } else {
            let grip = app.buttons["Move tools"]
            XCTAssertTrue(waitUntil { grip.valueText.lowercased() == "\(change) side" }, "the tools never moved")
        }
        RunLoop.current.run(until: .now + 1)
        keepScreenshot(of: app, named: "a line while the tools went from \(place) to \(change)")
        let code = try XCTUnwrap(Int(color.dropFirst().prefix(6), radix: 16))
        let ink = try self.ink(code, in: app)
        // Hidden tools are saved, and would be missing from the next test.
        if change == "hide" {
            show.tap()
        }
        move(app, to: "Top")
        XCTAssertLessThan(ink.height, 0.012, "the stroke is bent: \(ink), \(place) to \(change)")
        XCTAssertEqual(ink.width, 0.6, accuracy: 0.02, "the stroke has a jump: \(ink), \(place) to \(change)")
    }

    /// Starts the app again, for an upright page of full size, and because only saved ink counts.
    /// Part of the line may be missing, because it ended when the page changed its size.
    @MainActor
    private func checkTheSavedLine(in app: XCUIApplication, _ color: Int, _ name: String) throws {
        XCTAssertTrue(waitUntil { app.staticTexts["status"].label == "Saved" })
        let app = open(["-toolbar.place", "top"])
        XCTAssertTrue(waitUntil { app.frame.width < app.frame.height }, "the iPad is still sideways")
        keepScreenshot(of: app, named: "the line written \(name), after a relaunch")
        let ink = try self.ink(color, in: app)
        XCTAssertLessThan(ink.height, 0.012, "the stroke is bent: \(ink), \(name)")
        XCTAssertEqual(ink.minX, 0.2, accuracy: 0.02, "the beginning is missing: \(ink), \(name)")
        XCTAssertGreaterThan(ink.width, 0.05, "what was written is lost: \(ink), \(name)")
    }

    @MainActor
    private func writeALineOverTheMenu(_ app: XCUIApplication, at height: Double, _ color: Int, _ name: String) throws {
        let before = app.staticTexts["strokes"].label
        app.buttons["Pen"].tap()
        let thickness = app.sliders["Thickness"]
        XCTAssertTrue(appears(thickness), "no \(name)")
        keepScreenshot(of: app, named: "before a stroke, \(name)")
        writeALine(in: app, at: height)
        XCTAssertTrue(waitUntil { !thickness.exists }, "the stroke left the menu open, \(name)")
        XCTAssertTrue(waitUntil { app.staticTexts["strokes"].label != before }, "the stroke left no ink, \(name)")
        keepScreenshot(of: app, named: "after a stroke, \(name)")
        let ink = try self.ink(color, in: app)
        XCTAssertLessThan(ink.height, 0.012, "the stroke is bent: \(ink), \(name)")
        XCTAssertEqual(ink.width, 0.6, accuracy: 0.02, "part of the stroke is missing: \(ink), \(name)")
    }

    /// The box around all ink of one color, in parts of the page's width and height.
    @MainActor
    private func ink(_ color: Int, in app: XCUIApplication) throws -> CGRect {
        let page = self.page(of: app).frame
        let image = try XCTUnwrap(XCUIScreen.main.screenshot().image.cgImage)
        let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
        let drawing = try XCTUnwrap(
            CGContext(
                data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4,
                space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        drawing.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        let dots = try XCTUnwrap(drawing.data).assumingMemoryBound(to: UInt8.self)
        let scale = Double(image.width) / app.frame.width
        let wanted = [color >> 16 & 255, color >> 8 & 255, color & 255]
        // The page's border isn't ink.
        let area = CGRect(
            x: page.minX * scale, y: page.minY * scale, width: page.width * scale, height: page.height * scale
        ).insetBy(dx: 6, dy: 6)
        var found = CGRect.null
        for y in Int(area.minY)..<Int(area.maxY) {
            for x in Int(area.minX)..<Int(area.maxX) {
                let dot = dots + (y * image.width + x) * 4
                var isInk = true
                for part in 0..<3 where abs(Int(dot[part]) - wanted[part]) > 30 {
                    isInk = false
                }
                if isInk {
                    found = found.union(CGRect(x: x, y: y, width: 1, height: 1))
                }
            }
        }
        XCTAssertFalse(found.isNull, "no ink of this color on the page")
        return CGRect(
            x: (found.minX / scale - page.minX) / page.width, y: (found.minY / scale - page.minY) / page.height,
            width: found.width / scale / page.width, height: found.height / scale / page.height)
    }

    // MARK: Helpers

    @MainActor
    private func page(of app: XCUIApplication) -> XCUIElement {
        app.descendants(matching: .any)["page"]
    }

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
    private func reachEveryButton(
        in app: XCUIApplication, place: String, _ name: String, from start: Double = 0.55, by step: Double = 0.25,
        tries: Int = 8
    ) {
        keepScreenshot(of: app, named: name)
        var left = everyButton
        for _ in 0..<tries {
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
                from = CGVector(dx: start, dy: 0.5)
                to = CGVector(dx: start - step, dy: 0.5)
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
    private func checkTheAreaIsNarrow(in app: XCUIApplication, _ width: Double = 320) {
        let tools = app.otherElements["tools"].frame
        let page = app.descendants(matching: .any)["page"].frame
        XCTAssertLessThan(tools.union(page).width, width + 1, "tools \(tools), page \(page)")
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
