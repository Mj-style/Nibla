import Foundation
import XCTest

@testable import NiblaCore

final class StrokeRecorderTests: XCTestCase {
    private func recorder(_ first: PenSample) -> StrokeRecorder {
        StrokeRecorder(first, start: Date(timeIntervalSince1970: 1_800_000_000.5), color: "#000000ff", width: 1.4)
    }

    func testUsesTheUnitsOfTheSharedFormat() throws {
        func pencil(_ force: Double, _ altitude: Double, _ azimuth: Double, _ roll: Double) -> PenSample.Pencil {
            .init(force: force, altitude: altitude * .pi / 180, azimuth: azimuth * .pi / 180, roll: roll * .pi / 180)
        }
        var recorder = recorder(PenSample(x: 90, y: 1.234, time: 50, pencil: pencil(0.5, 45, -90, -180)))
        recorder.add(PenSample(x: 90.111, y: -2, time: 50.0042, pencil: pencil(1.2, 95, 359.9, 181)))
        let stroke = recorder.stroke
        XCTAssertEqual(stroke.start, 1_800_000_000_500)
        XCTAssertEqual(stroke.width, 140)
        XCTAssertEqual(
            stroke.points,
            Points(
                x: [9000, 9011], y: [123, -200], t: [0, 4], force: [500, 1000], altitude: [45, 90],
                azimuth: [270, 0], roll: [-180, 180]))
        XCTAssertNoThrow(try Entry.fromStroke(stroke: stroke))
    }

    func testAFingerHasOnlyPositionAndTime() {
        var recorder = recorder(PenSample(x: 1, y: 1, time: 0))
        recorder.add(PenSample(x: 2, y: 2, time: 0.01))
        XCTAssertEqual(recorder.stroke.points, Points(x: [100, 200], y: [100, 200], t: [0, 10]))
    }

    func testOddSamplesNeverMakeAStrokeTheCoreRefuses() throws {
        var recorder = recorder(PenSample(x: 1, y: 1, time: 5, pencil: .init(force: 0, altitude: 1, azimuth: 1, roll: 0)))
        recorder.add(PenSample(x: 1, y: 1, time: 5.02))
        recorder.add(PenSample(x: 1, y: 1, time: 5.01))
        XCTAssertEqual(recorder.stroke.points.t, [0, 20, 20])
        XCTAssertNoThrow(try Entry.fromStroke(stroke: recorder.stroke))
    }

    func testValuesThatAreNotNumbersDoNotCrash() throws {
        for odd in [Double.nan, .infinity, -.infinity] {
            let pencil = PenSample.Pencil(force: odd, altitude: odd, azimuth: odd, roll: odd)
            var recorder = recorder(PenSample(x: odd, y: odd, time: 0, pencil: pencil))
            recorder.add(PenSample(x: 1, y: odd, time: odd, pencil: pencil))
            XCTAssertNoThrow(try Entry.fromStroke(stroke: recorder.stroke))
        }
    }

    func testAPencilThatCannotFeelForceSavesNone() throws {
        let recorder = recorder(PenSample(x: 1, y: 1, time: 0, pencil: .init(force: nil, altitude: 1, azimuth: 1, roll: 0)))
        XCTAssertNil(recorder.stroke.points.force)
        XCTAssertEqual(recorder.stroke.points.altitude, [57])
        XCTAssertNoThrow(try Entry.fromStroke(stroke: recorder.stroke))
    }

    func testALongStrokeIsAddedOnceThenReplaced() throws {
        var recorder = recorder(PenSample(x: 1, y: 1, time: 0))
        XCTAssertNil(recorder.cancelled())
        guard case .add(.items, _, .end)? = try recorder.unsent() else { return XCTFail() }
        XCTAssertNil(try recorder.unsent())
        recorder.add(PenSample(x: 2, y: 1, time: 1))
        guard case .replace(.items, let entry)? = try recorder.unsent() else { return XCTFail() }
        XCTAssertEqual(try entry.stroke(), recorder.stroke)
        guard case .remove(.items, let id)? = recorder.cancelled() else { return XCTFail() }
        XCTAssertEqual(id, recorder.stroke.id)
    }
}
