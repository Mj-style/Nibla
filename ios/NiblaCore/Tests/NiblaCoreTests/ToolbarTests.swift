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
}
