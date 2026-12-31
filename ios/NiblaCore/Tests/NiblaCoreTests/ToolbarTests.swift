import Foundation
import XCTest

@testable import NiblaCore

final class ToolbarTests: XCTestCase {
    func testTheStandardPenDrawsStrokesTheCoreAccepts() throws {
        let pen = PenStyle.standard
        XCTAssertEqual(pen.color, "#000000ff")
        XCTAssertEqual(pen.width, 1.4)
        let recorder = StrokeRecorder(PenSample(x: 1, y: 1, time: 0), start: .now, color: pen.color, width: pen.width)
        XCTAssertEqual(recorder.stroke.width, 140)
        XCTAssertNoThrow(try Entry.fromStroke(stroke: recorder.stroke))
        XCTAssertNotNil(InkColor(pen.color))
    }

    // MARK: Where the tools go

    func testLettingGoNearASidePutsTheToolsThere() {
        XCTAssertEqual(ToolPlace.whereLetGo(x: 0, width: 1000), .left)
        XCTAssertEqual(ToolPlace.whereLetGo(x: 159, width: 1000), .left)
        XCTAssertEqual(ToolPlace.whereLetGo(x: 161, width: 1000), .top)
        XCTAssertEqual(ToolPlace.whereLetGo(x: 500, width: 1000), .top)
        XCTAssertEqual(ToolPlace.whereLetGo(x: 839, width: 1000), .top)
        XCTAssertEqual(ToolPlace.whereLetGo(x: 841, width: 1000), .right)
        // A finger can leave the area before it lets go.
        XCTAssertEqual(ToolPlace.whereLetGo(x: -40, width: 1000), .left)
        XCTAssertEqual(ToolPlace.whereLetGo(x: 1200, width: 1000), .right)
    }

    func testTheToolsNeverCoverThePage() {
        for width in [320.0, 507, 820, 1180] {
            let area = CGRect(x: 16, y: 100, width: width, height: 700)
            for place in ToolPlace.allCases {
                var size = CGSize(width: 48, height: 430)
                if place == .top {
                    size = CGSize(width: min(520, width), height: 48)
                }
                let (tools, page) = place.frames(in: area, tools: size)
                XCTAssertFalse(tools.intersects(page), "\(place), \(width) wide")
                XCTAssertTrue(area.contains(tools), "\(place), \(width) wide")
                XCTAssertTrue(area.contains(page), "\(place), \(width) wide")
            }
        }
    }

    func testEachPlaceHasTheGapsOfTheDesign() {
        let area = CGRect(x: 0, y: 0, width: 1000, height: 700)
        let row = CGSize(width: 500, height: 48)
        let column = CGSize(width: 48, height: 430)
        let top = ToolPlace.top.frames(in: area, tools: row)
        XCTAssertEqual(top.tools, CGRect(x: 250, y: 0, width: 500, height: 48))
        XCTAssertEqual(top.page, CGRect(x: 0, y: 56, width: 1000, height: 644))
        let left = ToolPlace.left.frames(in: area, tools: column)
        XCTAssertEqual(left.tools, CGRect(x: 0, y: 0, width: 48, height: 430))
        XCTAssertEqual(left.page, CGRect(x: 62, y: 0, width: 938, height: 700))
        let right = ToolPlace.right.frames(in: area, tools: column)
        XCTAssertEqual(right.tools, CGRect(x: 952, y: 0, width: 48, height: 430))
        XCTAssertEqual(right.page, CGRect(x: 0, y: 0, width: 938, height: 700))
    }

    func testAnAreaSmallerThanTheToolsLeavesNoPageButNothingBreaks() {
        let area = CGRect(x: 0, y: 0, width: 30, height: 30)
        for place in ToolPlace.allCases {
            let page = place.frames(in: area, tools: CGSize(width: 48, height: 48)).page
            XCTAssertGreaterThanOrEqual(page.width, 0)
            XCTAssertGreaterThanOrEqual(page.height, 0)
        }
    }

    // MARK: What is chosen

    @MainActor
    func testTheFirstLaunchStartsAsTheDesignHasIt() throws {
        let choices = ToolChoices(saved: try emptySettings())
        XCTAssertEqual(choices.place, .top)
        XCTAssertFalse(choices.isHidden)
        XCTAssertEqual(choices.penColor, "#22356fff")
        XCTAssertEqual(choices.penMillimeters, 0.5)
        XCTAssertEqual(choices.inHand, .pen)
        XCTAssertNil(choices.openMenu)
    }

    @MainActor
    func testChoicesAreThereAfterARelaunch() throws {
        let saved = try emptySettings()
        let before = ToolChoices(saved: saved)
        before.place = .right
        before.isHidden = true
        before.penColor = "#b5342fff"
        before.setPenThickness(0.9)

        let after = ToolChoices(saved: saved)
        XCTAssertEqual(after.place, .right)
        XCTAssertTrue(after.isHidden)
        XCTAssertEqual(after.penColor, "#b5342fff")
        XCTAssertEqual(after.penMillimeters, 0.9)
    }

    @MainActor
    func testTwoWindowsDoNotUndoEachOthersChoices() throws {
        let saved = try emptySettings()
        let one = ToolChoices(saved: saved)
        let other = ToolChoices(saved: saved)
        one.place = .left
        other.penColor = "#2b6b4fff"
        let after = ToolChoices(saved: saved)
        XCTAssertEqual(after.place, .left)
        XCTAssertEqual(after.penColor, "#2b6b4fff")
    }

    @MainActor
    func testDamagedSettingsStartAgain() throws {
        let saved = try emptySettings()
        saved.set("bottom", forKey: "toolbar.place")
        saved.set("purple", forKey: "toolbar.pen-color")
        saved.set(Double.nan, forKey: "toolbar.pen-millimeters")
        let choices = ToolChoices(saved: saved)
        XCTAssertEqual(choices.place, .top)
        XCTAssertEqual(choices.penColor, "#22356fff")
        XCTAssertEqual(choices.penMillimeters, 0.5)

        saved.set(500.0, forKey: "toolbar.pen-millimeters")
        XCTAssertEqual(ToolChoices(saved: saved).penMillimeters, 2)
        saved.set(-1.0, forKey: "toolbar.pen-millimeters")
        XCTAssertEqual(ToolChoices(saved: saved).penMillimeters, 0.2)
    }

    @MainActor
    func testTheSliderLandsOnTenthsSoTheRowCanShowTheChoice() throws {
        let choices = ToolChoices(saved: try emptySettings())
        choices.setPenThickness(0.2 + 0.1)
        XCTAssertEqual(choices.penMillimeters, 0.3)
        choices.setPenThickness(0.8731)
        XCTAssertEqual(choices.penMillimeters, 0.9)
        for thickness in PenThickness.inRow {
            choices.setPenThickness(thickness.millimeters)
            XCTAssertEqual(choices.penMillimeters, thickness.millimeters)
        }
    }

    @MainActor
    func testASecondTapOpensTheMenuAndHidingClosesIt() throws {
        let choices = ToolChoices(saved: try emptySettings())
        choices.tap(.pen)
        XCTAssertEqual(choices.openMenu, .pen)
        choices.hide()
        XCTAssertTrue(choices.isHidden)
        XCTAssertNil(choices.openMenu)
    }

    // MARK: What the pen writes

    @MainActor
    func testEveryColorAndThicknessMakesAStrokeTheCoreAccepts() throws {
        XCTAssertEqual(PenColor.all.count, 12)
        XCTAssertEqual(PenColor.inRow.map(\.name), ["Ink blue", "Black", "Red", "Green"])
        let choices = ToolChoices(saved: try emptySettings())
        // Half a millimeter is 1.417 points, and 2 mm is 5.669.
        let widths: [(Double, Int64)] = [(0.2, 57), (0.3, 85), (0.5, 142), (0.9, 255), (2, 567)]
        for color in PenColor.all {
            choices.penColor = color.hex
            for (millimeters, width) in widths {
                choices.setPenThickness(millimeters)
                let pen = choices.pen
                let first = PenSample(x: 1, y: 1, time: 0)
                let stroke = StrokeRecorder(first, start: .now, color: pen.color, width: pen.width).stroke
                XCTAssertEqual(stroke.color, color.hex)
                XCTAssertEqual(stroke.width, width)
                XCTAssertNoThrow(try Entry.fromStroke(stroke: stroke))
            }
        }
    }

    private func emptySettings() throws -> UserDefaults {
        try XCTUnwrap(UserDefaults(suiteName: "toolbar-tests-\(UUID().uuidString)"))
    }
}

#if canImport(UIKit)
import SwiftUI
import UIKit

/// Moving the tools must leave the page view alone, or a stroke being written would be lost.
/// These need a simulator.
final class ToolsLayoutTests: XCTestCase {
    @MainActor
    func testMovingAndHidingTheToolsKeepsTheSamePageView() throws {
        let made = Made()
        let choices = ToolChoices(saved: try XCTUnwrap(UserDefaults(suiteName: "toolbar-tests-\(UUID().uuidString)")))
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 800, height: 600))
        let host = UIHostingController(rootView: Example(choices: choices, made: made))
        window.rootViewController = host
        window.isHidden = false
        settle(host.view)
        let page = try XCTUnwrap(made.pages.first)
        XCTAssertEqual(page.frame.width, 800, accuracy: 0.5)
        XCTAssertEqual(page.frame.height, host.view.safeAreaLayoutGuide.layoutFrame.height - 56, accuracy: 0.5)

        for place in [ToolPlace.left, .right, .top, .left] {
            choices.place = place
            settle(host.view)
            if place == .top {
                XCTAssertEqual(page.frame.width, 800, accuracy: 0.5)
            } else {
                XCTAssertEqual(page.frame.width, 738, accuracy: 0.5)
            }
            choices.isHidden = true
            settle(host.view)
            choices.isHidden = false
            settle(host.view)
        }
        XCTAssertEqual(made.pages.count, 1, "the page view was built again")
        XCTAssertNotNil(page.window)
    }

    @MainActor
    private func settle(_ view: UIView) {
        RunLoop.main.run(until: .now + 0.1)
        view.setNeedsLayout()
        view.layoutIfNeeded()
    }

    /// Counts the page views that were built.
    @MainActor
    private final class Made {
        var pages: [UIView] = []
    }

    private struct Page: UIViewRepresentable {
        let made: Made

        func makeUIView(context: Context) -> UIView {
            let view = UIView()
            made.pages.append(view)
            return view
        }

        func updateUIView(_ view: UIView, context: Context) {}
    }

    private struct Example: View {
        let choices: ToolChoices
        let made: Made

        private var place: ToolPlace {
            if choices.isHidden {
                return .top
            } else {
                return choices.place
            }
        }

        var body: some View {
            ToolsLayout(place: place) {
                Page(made: made)
                VStack {
                    if choices.isHidden {
                        Text("Show tools")
                    } else {
                        Color.blue.frame(width: 48, height: 48)
                    }
                }
            }
        }
    }
}
#endif
