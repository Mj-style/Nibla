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
        guard case .add(.items, _, .end)? = try recorder.unsent()?.change() else { return XCTFail() }
        XCTAssertNil(recorder.unsent())
        recorder.add(PenSample(x: 2, y: 1, time: 1))
        guard case .replace(.items, let entry)? = try recorder.unsent()?.change() else { return XCTFail() }
        XCTAssertEqual(try entry.stroke(), recorder.stroke)
        guard case .remove(.items, let id)? = recorder.cancelled() else { return XCTFail() }
        XCTAssertEqual(id, recorder.stroke.id)
    }

    func testALateCorrectionChangesOnePointAndIsSentAgain() throws {
        func pencil(_ force: Double?) -> PenSample.Pencil {
            .init(force: force, altitude: 1, azimuth: 1, roll: 0)
        }
        var recorder = recorder(PenSample(x: 1, y: 1, time: 0, pencil: pencil(0.1)))
        recorder.add(PenSample(x: 2, y: 2, time: 0.004, pencil: pencil(0.1)))
        _ = recorder.unsent()
        // The same values again are no news.
        recorder.correct(point: 0, with: PenSample(x: 1, y: 1, time: 9, pencil: pencil(0.1)))
        XCTAssertNil(recorder.unsent())
        recorder.correct(point: 0, with: PenSample(x: 1.5, y: 1, time: 9, pencil: pencil(0.7)))
        XCTAssertEqual(recorder.stroke.points.force, [700, 100])
        XCTAssertEqual(recorder.stroke.points.x, [150, 200])
        XCTAssertEqual(recorder.stroke.points.t, [0, 4])
        XCTAssertEqual(recorder.unsent()?.isNew, false)
        // What a correction leaves out, or gets wrong, keeps its value.
        recorder.correct(point: 0, with: PenSample(x: .nan, y: .nan, time: 9, pencil: pencil(nil)))
        recorder.correct(point: 7, with: PenSample(x: 5, y: 5, time: 9))
        XCTAssertNil(recorder.unsent())
    }

    /// The core refuses such a color, and then the stroke would be on screen but never saved.
    func testAColorTheCoreCannotReadNeverCostsInk() throws {
        for (color, saved) in [("#FF8000FF", "#ff8000ff"), ("black", "#000000ff"), ("", "#000000ff")] {
            var recorder = StrokeRecorder(PenSample(x: 1, y: 1, time: 0), start: .now, color: color, width: 0)
            XCTAssertEqual(recorder.stroke.color, saved)
            XCTAssertNoThrow(try recorder.unsent()?.change())
        }
    }
}
