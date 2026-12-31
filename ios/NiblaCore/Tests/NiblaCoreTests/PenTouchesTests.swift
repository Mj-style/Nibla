import Foundation
import XCTest

@testable import NiblaCore

/// A page that notes what reaches it, and fails the test if the changes don't fit together.
@MainActor
private final class PageOfNotes: InkTarget {
    var strokes: [Stroke] = []
    /// What the core would have.
    var saved: [Stroke] = []
    let size = PageSize.letter
    let canEdit = true

    func send(_ change: Change?) {
        guard let change else { return }
        switch change {
        case .add(_, let entry, _):
            // Asked once, because every question to the core takes time.
            let id = entry.id()
            XCTAssertFalse(saved.contains { $0.id == id }, "added twice")
            saved.append(try! entry.stroke())
        case .replace(_, let entry):
            let id = entry.id()
            guard let index = saved.lastIndex(where: { $0.id == id }) else {
                return XCTFail("replaced a stroke that isn't there")
            }
            saved[index] = try! entry.stroke()
        case .remove(_, let id):
            XCTAssertTrue(saved.contains { $0.id == id }, "removed a stroke that isn't there")
            saved.removeAll { $0.id == id }
        case .set:
            XCTFail("the pen doesn't change the page itself")
        }
    }

    func finish(_ stroke: Stroke) {
        if let index = strokes.lastIndex(where: { $0.id == stroke.id }) {
            strokes[index] = stroke
        } else {
            strokes.append(stroke)
        }
    }

    func refused(_ error: any Error) {
        XCTFail("refused: \(error)")
    }
}

/// Plays touches the way `PenInput` passes them on. Times are in seconds, places in points.
@MainActor
private final class Hand {
    var touches = PenTouches()
    let sender: InkSender

    init(on page: any InkTarget) {
        sender = InkSender(page: page)
    }

    func reading(
        _ x: Double, _ y: Double, _ time: Double, pencil: Bool = false, force: Double? = 0.5, radius: Double = 15,
        estimate: Int? = nil
    ) -> TouchReading {
        var measured: PenSample.Pencil?
        if pencil {
            measured = .init(force: force, altitude: 1, azimuth: 1, roll: 0)
        }
        return TouchReading(PenSample(x: x, y: y, time: time, pencil: measured), radius: radius, estimate: estimate)
    }

    func land(_ id: Int, _ x: Double, _ y: Double, at time: Double, pencil: Bool = false, radius: Double = 15) {
        land(id, reading(x, y, time, pencil: pencil, radius: radius), pencil: pencil)
    }

    func land(_ id: Int, _ reading: TouchReading, pencil: Bool) {
        let start = Date(timeIntervalSince1970: 1_800_000_000 + reading.sample.time)
        sender.perform(touches.began(id, isPencil: pencil, readings: [reading], start: start, style: .standard))
    }

    func move(_ id: Int, _ x: Double, _ y: Double, at time: Double, pencil: Bool = false, radius: Double = 15) {
        move(id, [reading(x, y, time, pencil: pencil, radius: radius)])
    }

    func move(_ id: Int, _ readings: [TouchReading], predicted: [PenSample] = []) {
        sender.perform(touches.moved([TouchMove(id: id, readings: readings, predicted: predicted)]))
    }

    func lift(_ id: Int) {
        sender.perform(touches.ended(id))
    }

    /// Goes on in a straight line, in this many moves. Gives the points it added.
    @discardableResult
    func slide(_ id: Int, from: (Double, Double), to: (Double, Double), at time: Double, moves: Int) -> [[Int64]] {
        var points: [[Int64]] = []
        for step in 1...moves {
            let part = Double(step) / Double(moves)
            let x = from.0 + (to.0 - from.0) * part
            let y = from.1 + (to.1 - from.1) * part
            move(id, x, y, at: time + 0.004 * Double(step))
            points.append([Int64((x * 100).rounded()), Int64((y * 100).rounded())])
        }
        return points
    }

    /// A line to the right, 100 points long, in a fifth of a second. Gives its x values.
    @discardableResult
    func draw(
        _ id: Int, y: Double, at time: Double, pencil: Bool = false, length: Double = 100, rise: Double = 0
    ) -> [Int64] {
        land(id, 100, y, at: time, pencil: pencil)
        var xs: [Int64] = [10_000]
        for step in 1...10 {
            let x = 100 + length * Double(step) / 10
            move(id, x, y + rise * Double(step), at: time + 0.02 * Double(step), pencil: pencil)
            xs.append(Int64((x * 100).rounded()))
        }
        lift(id)
        return xs
    }

    /// Moves through these places at an even speed and lifts. Gives the points of the stroke.
    /// `meanwhile` gets the part that is done, from 0 to 1, and the time.
    func trace(
        _ id: Int, _ shape: [Place], from start: Double, seconds: Double,
        meanwhile: @MainActor (Double, Double) -> Void = { _, _ in }
    ) -> [[Int64]] {
        var points: [[Int64]] = []
        for (step, place) in shape.enumerated() {
            let part = Double(step) / Double(shape.count - 1)
            let time = start + seconds * part
            if step == 0 {
                land(id, place.x, place.y, at: time)
            } else {
                move(id, place.x, place.y, at: time)
            }
            points.append([Int64((place.x * 100).rounded()), Int64((place.y * 100).rounded())])
            meanwhile(part, time)
        }
        lift(id)
        return points
    }

    /// Lets the time pass, and waits until the page has everything.
    func rest(until time: Double) async {
        sender.perform(touches.tick(at: time))
        await sender.finished()
    }
}

/// Random numbers that are the same on every run.
private struct Dice {
    var state: UInt64

    /// From 0 up to, but not including, `sides`.
    mutating func roll(_ sides: Int) -> Int {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return Int((state >> 33) % UInt64(sides))
    }
}

/// A place on the page.
private struct Place {
    var x: Double
    var y: Double
}

/// Small shapes as a finger draws them. Sizes are in screen points, and the first place is
/// at about (100, 50).
private enum Shape {
    /// Walks along these corners in steps of 1.5 points, the way a finger reports them.
    static func walk(_ corners: [Place]) -> [Place] {
        var places = [corners[0]]
        var now = corners[0]
        for corner in corners.dropFirst() {
            var left = hypot(corner.x - now.x, corner.y - now.y)
            while left > 1.5 {
                now.x += (corner.x - now.x) * 1.5 / left
                now.y += (corner.y - now.y) * 1.5 / left
                places.append(now)
                left = hypot(corner.x - now.x, corner.y - now.y)
            }
        }
        places.append(corners[corners.count - 1])
        return places
    }

    /// An 8 that is 15 points high and 9 wide, started where its lines cross.
    static var eight: [Place] {
        var corners: [Place] = []
        for step in 0...200 {
            let turn = Double(step) / 200 * 2 * Double.pi
            corners.append(Place(x: 100 - 4.5 * sin(2 * turn), y: 50 + 7.5 * sin(turn)))
        }
        return walk(corners)
    }

    /// A dot 14 points wide, filled from its middle.
    static var filledDot: [Place] {
        var corners: [Place] = []
        for step in 0...400 {
            let part = Double(step) / 400
            let turn = part * 4 * 2 * Double.pi
            corners.append(Place(x: 100 + 7 * part * cos(turn), y: 50 + 7 * part * sin(turn)))
        }
        return walk(corners)
    }

    static func circle(across: Double) -> [Place] {
        var corners: [Place] = []
        for step in 0...100 {
            let turn = Double(step) / 100 * 2 * Double.pi
            corners.append(Place(x: 100 + across / 2 * sin(turn), y: 50 - across / 2 * cos(turn)))
        }
        return walk(corners)
    }

    /// Two open loops, 14 points high.
    static var three: [Place] {
        var corners: [Place] = []
        for loop in [50.0, 57] {
            for step in 0...50 {
                let turn = Double(step) / 50 * Double.pi
                corners.append(Place(x: 100 + 4 * sin(turn), y: loop + 3.5 * (1 - cos(turn))))
            }
        }
        return walk(corners)
    }

    /// With a flag, 12 points high.
    static var one: [Place] {
        walk([Place(x: 100, y: 53), Place(x: 103, y: 50), Place(x: 103, y: 62)])
    }

    /// To and fro, this wide, slowly going down. It can start in the middle.
    static func zigzag(across: Double, legs: Int, fromMiddle: Bool = false) -> [Place] {
        var corners = [Place(x: 100, y: 50)]
        if fromMiddle {
            corners[0].x += across / 2
        }
        for leg in 1...legs {
            var x = 100.0
            if leg % 2 == 1 {
                x += across
            }
            corners.append(Place(x: x, y: 50 + 0.3 * Double(leg)))
        }
        return walk(corners)
    }

    /// The same drawing of the hand, on a page that is zoomed.
    static func zoomed(_ places: [Place], _ zoom: Double) -> [Place] {
        var smaller: [Place] = []
        for place in places {
            smaller.append(Place(x: 100 + (place.x - 100) / zoom, y: 50 + (place.y - 50) / zoom))
        }
        return smaller
    }
}

/// The width or the height of these points, whichever is more, in points of the page.
private func size(_ points: [[Int64]]) -> Double {
    guard let first = points.first else { return 0 }
    var (left, right, top, bottom) = (first[0], first[0], first[1], first[1])
    for point in points {
        left = min(left, point[0])
        right = max(right, point[0])
        top = min(top, point[1])
        bottom = max(bottom, point[1])
    }
    return Double(max(right - left, bottom - top)) / 100
}

private func xs(_ strokes: [Stroke]) -> [[Int64]] {
    var all: [[Int64]] = []
    for stroke in strokes {
        all.append(stroke.points.x)
    }
    return all
}

/// Every point of every stroke, as x and y.
private func places(_ strokes: [Stroke]) -> [[[Int64]]] {
    var all: [[[Int64]]] = []
    for stroke in strokes {
        var points: [[Int64]] = []
        for (x, y) in zip(stroke.points.x, stroke.points.y) {
            points.append([x, y])
        }
        all.append(points)
    }
    return all
}

/// Adds a page to the first notebook and shows it.
private struct NewPage: StartPage {
    func page(in library: Library) throws -> PageRef {
        let first = try FirstPage().page(in: library)
        let size = #"{"width":61200,"height":79200}"#
        let blank = try Page.blank(size: size, paper: ##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##)
        try library.addPages(notebook: first.notebook, place: .end, pages: [blank])
        return PageRef(notebook: first.notebook, page: blank.id())
    }
}

/// Shows the last page of the first notebook.
private struct NewestPage: StartPage {
    func page(in library: Library) throws -> PageRef {
        let first = try FirstPage().page(in: library)
        let last = try library.pages(notebook: first.notebook).last
        return PageRef(notebook: first.notebook, page: last?.id ?? first.page)
    }
}

private func temporaryFolder() -> URL {
    FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
}

final class PenTouchesTests: XCTestCase {
    /// The page and the core must agree, and hold exactly these strokes.
    @MainActor
    private func assertInk(_ page: PageOfNotes, _ hand: Hand, _ expected: [[Int64]], line: UInt = #line) {
        XCTAssertEqual(xs(page.strokes), expected, line: line)
        XCTAssertEqual(xs(page.saved), expected, line: line)
        XCTAssertEqual(page.strokes, page.saved, line: line)
        XCTAssertTrue(hand.touches.isIdle, "still waiting", line: line)
        XCTAssertTrue(hand.touches.liveInk.isEmpty, line: line)
        XCTAssertTrue(hand.sender.unfinished.isEmpty, line: line)
    }

    /// These lines are on the page once each, whole and in this order. A palm may have left a
    /// mark too, at `palmsFrom` or farther right. The page and the core must agree.
    @MainActor
    private func assertKept(
        _ page: PageOfNotes, _ hand: Hand, _ lines: [[[Int64]]], palmsFrom: Int64 = 30_000, _ note: String = "",
        line: UInt = #line
    ) {
        var written: [Stroke] = []
        for stroke in page.strokes where (stroke.points.x.first ?? 0) < palmsFrom {
            written.append(stroke)
        }
        XCTAssertEqual(places(written), lines, note, line: line)
        let shown = page.strokes.sorted { $0.id.uuidString < $1.id.uuidString }
        let saved = page.saved.sorted { $0.id.uuidString < $1.id.uuidString }
        XCTAssertEqual(shown, saved, note, line: line)
        XCTAssertTrue(hand.touches.isIdle, "still waiting " + note, line: line)
    }

    // MARK: The pencil

    @MainActor
    func testAPencilStrokeIsSavedExactly() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, hand.reading(10, 20, 5, pencil: true, force: 0.25), pencil: true)
        // One report can hold several readings.
        hand.move(1, [hand.reading(11, 21, 5.004, pencil: true), hand.reading(12.5, 22, 5.008, pencil: true, force: 1)])
        hand.lift(1)
        await hand.rest(until: 7)
        assertInk(page, hand, [[1000, 1100, 1250]])
        XCTAssertEqual(
            page.strokes.first?.points,
            Points(
                x: [1000, 1100, 1250], y: [2000, 2100, 2200], t: [0, 4, 8], force: [250, 500, 1000], altitude: [57, 57, 57],
                azimuth: [57, 57, 57], roll: [0, 0, 0]))
        XCTAssertEqual(page.strokes.first?.start, 1_800_000_005_000)
    }

    @MainActor
    func testAPencilWithoutForceStillWrites() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, hand.reading(1, 1, 0, pencil: true, force: nil), pencil: true)
        hand.move(1, [hand.reading(2, 1, 0.01, pencil: true, force: nil)])
        hand.lift(1)
        await hand.rest(until: 2)
        assertInk(page, hand, [[100, 200]])
        XCTAssertNil(page.strokes.first?.points.force)
        XCTAssertEqual(page.strokes.first?.points.altitude, [57, 57])
    }

    @MainActor
    func testPredictedPointsAreDrawnButNeverSaved() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 1, 1, at: 0, pencil: true)
        hand.move(1, [hand.reading(2, 1, 0.01, pencil: true)], predicted: [PenSample(x: 99, y: 99, time: 0.02)])
        XCTAssertEqual(hand.touches.liveInk.first?.predicted.first?.x, 99)
        XCTAssertEqual(hand.touches.liveInk.first?.stroke.points.x, [100, 200])
        hand.move(1, [hand.reading(3, 1, 0.02, pencil: true)])
        XCTAssertEqual(hand.touches.liveInk.first?.predicted.count, 0)
        hand.move(1, [], predicted: [PenSample(x: 99, y: 99, time: 0.03)])
        hand.lift(1)
        await hand.rest(until: 2)
        assertInk(page, hand, [[100, 200, 300]])
    }

    @MainActor
    func testForceIsCorrectedWhileWritingAndAfterLifting() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, hand.reading(1, 1, 0, pencil: true, force: 0.1, estimate: 70), pencil: true)
        hand.move(1, [hand.reading(2, 1, 0.01, pencil: true, force: 0.1, estimate: 71)])
        hand.sender.perform(hand.touches.corrected(70, with: hand.reading(1, 1, 0, pencil: true, force: 0.4).sample, isFinal: true))
        hand.lift(1)
        await hand.sender.finished()
        XCTAssertEqual(page.saved.first?.points.force, [400, 100], "safe before the correction comes")
        // First a better guess, then the real value.
        hand.sender.perform(hand.touches.corrected(71, with: hand.reading(2, 1, 0, pencil: true, force: 0.6).sample, isFinal: false))
        hand.sender.perform(hand.touches.corrected(71, with: hand.reading(2, 1, 0, pencil: true, force: 0.8).sample, isFinal: true))
        await hand.sender.finished()
        assertInk(page, hand, [[100, 200]])
        XCTAssertEqual(page.strokes.first?.points.force, [400, 800])
        XCTAssertEqual(page.strokes.first?.points.t, [0, 10])
    }

    @MainActor
    func testCorrectionsThatNeverComeLoseNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, hand.reading(1, 1, 0, pencil: true, force: 0.1, estimate: 1), pencil: true)
        hand.move(1, [hand.reading(2, 1, 0.01, pencil: true, force: 0.1, estimate: 2)])
        hand.lift(1)
        hand.sender.perform(hand.touches.corrected(2, with: hand.reading(2, 1, 0, pencil: true, force: 0.9).sample, isFinal: true))
        await hand.rest(until: 3)
        assertInk(page, hand, [[100, 200]])
        XCTAssertEqual(page.strokes.first?.points.force, [100, 900])
        // Far too late, and for a reading nobody knows.
        hand.sender.perform(hand.touches.corrected(1, with: hand.reading(1, 1, 0, pencil: true, force: 1).sample, isFinal: true))
        await hand.rest(until: 4)
        XCTAssertEqual(page.strokes.first?.points.force, [100, 900])
    }

    @MainActor
    func testALateCorrectionDoesNotBringBackAnErasedStroke() async throws {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, hand.reading(1, 1, 0, pencil: true, estimate: 1), pencil: true)
        hand.lift(1)
        await hand.sender.finished()
        let id = try XCTUnwrap(page.strokes.first?.id)
        page.strokes = []
        page.send(.remove(list: .items, id: id))
        hand.sender.perform(hand.touches.corrected(1, with: hand.reading(1, 1, 0, pencil: true, force: 1).sample, isFinal: true))
        await hand.rest(until: 2)
        assertInk(page, hand, [])
    }

    @MainActor
    func testACallKeepsWhatThePencilWrote() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 1, 1, at: 0, pencil: true)
        hand.move(1, 2, 1, at: 0.01, pencil: true)
        hand.sender.perform(hand.touches.cancelled(1))
        // The pen may still be down, but iPadOS says no more about it.
        hand.move(1, 3, 1, at: 0.02, pencil: true)
        await hand.rest(until: 2)
        assertInk(page, hand, [[100, 200]])
    }

    @MainActor
    func testAnEndThatNeverArrivesCostsNeitherStroke() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 1, 1, at: 0, pencil: true)
        hand.move(1, 2, 1, at: 0.01, pencil: true)
        hand.land(2, 5, 5, at: 1, pencil: true)
        hand.move(2, 6, 5, at: 1.01, pencil: true)
        // The same touch number again, as if it had lifted.
        hand.land(2, 8, 8, at: 2, pencil: true)
        hand.lift(2)
        await hand.rest(until: 4)
        assertInk(page, hand, [[100, 200], [500, 600], [800]])
    }

    // MARK: A pencil stroke that begins before the last one has ended

    /// The first stroke has two points, then the second one lands.
    @MainActor
    private func overlap(_ hand: Hand) {
        hand.land(1, hand.reading(1, 1, 0, pencil: true, force: 0.1, estimate: 1), pencil: true)
        hand.move(1, 2, 1, at: 0.01, pencil: true)
        hand.land(2, 5, 5, at: 0.05, pencil: true)
    }

    @MainActor
    func testTheLastPointsOfAPencilStrokeMayComeAfterTheNextOneBegan() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        overlap(hand)
        hand.move(1, 3, 1, at: 0.02, pencil: true)
        hand.move(2, 6, 5, at: 0.06, pencil: true)
        hand.sender.perform(hand.touches.unsent())
        hand.move(1, 4, 1, at: 0.03, pencil: true)
        hand.lift(1)
        hand.move(2, 7, 5, at: 0.07, pencil: true)
        hand.lift(2)
        await hand.rest(until: 3)
        assertInk(page, hand, [[100, 200, 300, 400], [500, 600, 700]])
    }

    @MainActor
    func testTheNextPencilStrokeMayEvenEndFirst() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        overlap(hand)
        hand.move(2, 6, 5, at: 0.06, pencil: true)
        hand.lift(2)
        await hand.sender.finished()
        XCTAssertEqual(xs(page.saved), [[100, 200], [500, 600]], "both are safe already")
        XCTAssertEqual(hand.touches.liveInk.count + page.strokes.count, 2, "both can be seen")
        // iPadOS may use the number of the second one again.
        hand.land(2, 8, 8, at: 0.1, pencil: true)
        hand.move(1, 3, 1, at: 0.02, pencil: true)
        hand.move(2, 9, 8, at: 0.11, pencil: true)
        hand.lift(1)
        hand.lift(2)
        await hand.rest(until: 3)
        assertInk(page, hand, [[100, 200, 300], [500, 600], [800, 900]])
    }

    @MainActor
    func testAPencilStrokeWhoseEndNeverComesWaitsOnlyASecond() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        overlap(hand)
        hand.move(1, 3, 1, at: 0.02, pencil: true)
        hand.lift(2)
        // It is saved while it waits, and leaving the app doesn't cut it off.
        hand.sender.perform(hand.touches.pause())
        hand.sender.sendNow()
        XCTAssertEqual(xs(page.saved), [[100, 200, 300], [500]])
        hand.move(1, 4, 1, at: 0.03, pencil: true)
        await hand.rest(until: 0.9)
        XCTAssertFalse(hand.touches.isIdle)
        await hand.rest(until: 1.1)
        assertInk(page, hand, [[100, 200, 300, 400], [500]])
        hand.move(1, 9, 1, at: 1.2, pencil: true)
        hand.lift(1)
        await hand.rest(until: 3)
        assertInk(page, hand, [[100, 200, 300, 400], [500]])
    }

    @MainActor
    func testAPencilStrokeCancelledAfterTheNextOneBeganIsKept() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        overlap(hand)
        hand.move(1, 3, 1, at: 0.02, pencil: true)
        hand.sender.perform(hand.touches.cancelled(1))
        hand.move(1, 4, 1, at: 0.03, pencil: true)
        hand.move(2, 6, 5, at: 0.06, pencil: true)
        hand.lift(2)
        await hand.rest(until: 3)
        assertInk(page, hand, [[100, 200, 300], [500, 600]])
    }

    @MainActor
    func testLateCorrectionsReachTheRightOneOfTwoPencilStrokes() async {
        for endsFirst in [true, false] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            overlap(hand)
            hand.move(1, [hand.reading(3, 1, 0.02, pencil: true, force: 0.1, estimate: 2)])
            hand.move(2, [hand.reading(6, 5, 0.06, pencil: true, force: 0.1, estimate: 3)])
            let first = hand.reading(1, 1, 0, pencil: true, force: 0.7).sample
            let second = hand.reading(3, 1, 0.02, pencil: true, force: 0.8).sample
            let other = hand.reading(6, 5, 0.06, pencil: true, force: 0.9).sample
            hand.sender.perform(hand.touches.corrected(1, with: first, isFinal: true))
            if endsFirst {
                hand.lift(1)
            }
            hand.sender.perform(hand.touches.corrected(2, with: second, isFinal: true))
            hand.lift(2)
            hand.sender.perform(hand.touches.corrected(3, with: other, isFinal: true))
            await hand.rest(until: 3)
            assertInk(page, hand, [[100, 200, 300], [500, 600]])
            XCTAssertEqual(page.strokes.first?.points.force, [700, 500, 800])
            XCTAssertEqual(page.strokes.last?.points.force, [500, 900])
        }
    }

    @MainActor
    func testClosingThePageKeepsBothPencilStrokes() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        overlap(hand)
        hand.move(1, 3, 1, at: 0.02, pencil: true)
        hand.lift(2)
        hand.sender.perform(hand.touches.stop())
        hand.sender.sendNow()
        assertInk(page, hand, [[100, 200, 300], [500]])
    }

    // MARK: A palm and a pencil

    @MainActor
    func testAPalmThatLandsAndLiftsBeforeThePencilLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.move(1, 303, 300, at: 0.1)
        hand.lift(1)
        await hand.sender.finished()
        let line = hand.draw(2, y: 50, at: 0.5, pencil: true)
        await hand.rest(until: 3)
        assertInk(page, hand, [line])
    }

    @MainActor
    func testAPalmUnderThePencilLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.sender.perform(hand.touches.unsent())
        hand.land(2, 100, 50, at: 0.6, pencil: true)
        hand.move(1, 330, 300, at: 0.61)
        hand.land(3, 320, 340, at: 0.62)
        hand.move(3, 390, 340, at: 0.63)
        hand.move(2, 110, 50, at: 0.7, pencil: true)
        hand.lift(1)
        hand.lift(2)
        hand.move(3, 200, 340, at: 0.8)
        hand.lift(3)
        await hand.rest(until: 3)
        assertInk(page, hand, [[10_000, 11_000]])
    }

    @MainActor
    func testOnceAPencilHasWrittenAPalmNeverDraws() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        let line = hand.draw(1, y: 50, at: 0, pencil: true)
        hand.draw(2, y: 300, at: 10)
        await hand.rest(until: 20)
        assertInk(page, hand, [line])
    }

    /// Someone who wrote with a finger and then picks up the pencil keeps that ink.
    @MainActor
    func testFingerWritingJustBeforeThePencilStays() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        let first = hand.draw(1, y: 50, at: 0)
        let second = hand.draw(2, y: 90, at: 0.5, pencil: true)
        await hand.rest(until: 3)
        assertInk(page, hand, [first, second])
    }

    /// A pencil shows that whatever lies on the glass is a palm, also if it drew a long line.
    @MainActor
    func testALongFingerLineThatIsStillDrawnGoesWhenThePencilLands() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 100, 300, at: 0)
        hand.slide(1, from: (100, 300), to: (180, 300), at: 0, moves: 20)
        hand.sender.perform(hand.touches.unsent())
        await hand.sender.finished()
        XCTAssertEqual(page.saved.count, 1)
        let line = hand.draw(2, y: 50, at: 0.2, pencil: true)
        hand.move(1, 200, 300, at: 0.5)
        hand.lift(1)
        await hand.rest(until: 3)
        assertInk(page, hand, [line])
    }

    /// Finger ink waits one second for a pencil, also if nothing called `tick` since.
    @MainActor
    func testShortFingerInkStaysIfThePencilLandsASecondLater() async {
        for (wait, isInk) in [(0.8, false), (1.2, true)] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            let short = hand.draw(1, y: 300, at: 0, length: 20)
            let line = hand.draw(2, y: 50, at: 0.2 + wait, pencil: true)
            await hand.rest(until: 5)
            var expected = [line]
            if isInk {
                expected = [short, line]
            }
            assertInk(page, hand, expected)
        }
    }

    /// It makes a long path, but never gets far from where it landed.
    @MainActor
    func testAPalmThatCreepsToAndFroBeforeThePencilLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        for step in 1...12 {
            hand.move(1, 300 + 12 * Double(step % 2), 300, at: 0.1 * Double(step))
        }
        hand.lift(1)
        let line = hand.draw(2, y: 50, at: 1.7, pencil: true)
        await hand.rest(until: 5)
        assertInk(page, hand, [line])
    }

    // MARK: Finger mode

    @MainActor
    func testAFingerDrawsLinesAndDots() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        let line = hand.draw(1, y: 50, at: 0)
        hand.land(2, 7, 7, at: 0.3)
        hand.lift(2)
        await hand.rest(until: 3)
        assertInk(page, hand, [line, [700]])
        XCTAssertNil(page.strokes.first?.points.altitude)
    }

    /// The palm slides a little with every stroke. Under 10 points in all, from where it
    /// landed, it leaves nothing. From 10 points on it leaves a mark.
    @MainActor
    func testAPalmThatLandsFirstDoesNotStopTheFinger() async {
        for (second, last) in [(305.0, 309.0), (308, 314)] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            hand.land(1, 300, 300, at: 0)
            hand.move(1, 302, 301, at: 0.3)
            hand.sender.perform(hand.touches.unsent())
            var expected = [hand.draw(2, y: 50, at: 1)]
            // It stays for the next stroke and for a decimal point.
            hand.move(1, second, 301, at: 1.5)
            expected.append(hand.draw(3, y: 90, at: 2))
            hand.land(4, 7, 7, at: 3)
            hand.lift(4)
            expected.append([700])
            hand.move(1, last, 301, at: 3.5)
            hand.lift(1)
            await hand.rest(until: 6)
            if last >= 310 {
                expected.append([30_000, 30_200, 30_800, 31_400])
            }
            assertInk(page, hand, expected)
        }
    }

    @MainActor
    func testADecimalPointBesideARestingPalmIsKept() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.land(2, 7, 7, at: 1)
        hand.lift(2)
        hand.move(1, 308, 300, at: 2)
        hand.lift(1)
        await hand.rest(until: 6)
        assertInk(page, hand, [[700]])
    }

    @MainActor
    func testAPalmThatSlidALittleBeforeTheFingerLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.move(1, 308, 300, at: 0.3)
        let line = hand.draw(2, y: 50, at: 1)
        hand.lift(1)
        await hand.rest(until: 6)
        assertInk(page, hand, [line])
    }

    /// A palm that slid 15 points looks just like a short finger line that is on the page, and
    /// such a line must never vanish. So it leaves a mark.
    @MainActor
    func testAPalmThatSlidFartherIsKeptLikeALine() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.move(1, 315, 300, at: 0.3)
        let line = hand.draw(2, y: 50, at: 1)
        hand.lift(1)
        await hand.rest(until: 6)
        assertInk(page, hand, [line, [30_000, 31_500]])
    }

    /// The finger touches first and the palm follows before the finger has moved.
    @MainActor
    func testAPalmThatLandsJustAfterTheFingerLosesNoPoint() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 100, 50, at: 0)
        hand.land(2, 300, 300, at: 0.05)
        hand.move(1, 104, 50, at: 0.06)
        hand.move(1, 130, 50, at: 0.1)
        hand.move(2, 302, 300, at: 0.15)
        hand.move(1, 160, 50, at: 0.2)
        hand.lift(1)
        hand.lift(2)
        await hand.rest(until: 3)
        assertInk(page, hand, [[10_000, 10_400, 13_000, 16_000]])
    }

    /// It may slide a little. If it slides 10 points it could be a finger too, so it leaves a
    /// mark. The finger's line is whole either way.
    @MainActor
    func testAPalmThatLandsDuringAStrokeLeavesNothingUnlessItSlides() async {
        for (first, second) in [(304.0, 308.0), (320, 350)] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            hand.land(1, 100, 50, at: 0)
            hand.move(1, 150, 50, at: 0.1)
            hand.land(2, 300, 300, at: 0.15)
            hand.move(1, 200, 50, at: 0.2)
            hand.move(2, first, 300, at: 0.25)
            hand.lift(1)
            hand.move(2, second, 300, at: 0.3)
            hand.lift(2)
            await hand.rest(until: 3)
            var expected: [[Int64]] = [[10_000, 15_000, 20_000]]
            if second >= 310 {
                expected.append([30_000, 32_000, 35_000])
            }
            assertInk(page, hand, expected)
        }
    }

    @MainActor
    func testAPalmRestingAloneLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.sender.perform(hand.touches.unsent())
        hand.move(1, 304, 300, at: 2)
        hand.lift(1)
        await hand.rest(until: 5)
        assertInk(page, hand, [])
    }

    @MainActor
    func testABroadTouchIsAPalmUnlessItDrawsALine() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0, radius: 60)
        hand.move(1, 308, 300, at: 0.1, radius: 60)
        hand.lift(1)
        hand.land(2, 300, 300, at: 1, radius: 12)
        hand.move(2, 305, 300, at: 1.1, radius: 60)
        hand.move(2, 308, 300, at: 1.2, radius: 60)
        hand.lift(2)
        await hand.rest(until: 5)
        assertInk(page, hand, [])
        // A thumb that flattens at the end of a long stroke was still writing.
        hand.land(3, 100, 300, at: 6)
        hand.move(3, 200, 300, at: 6.1)
        hand.move(3, 210, 300, at: 6.2, radius: 60)
        hand.lift(3)
        // One that is flat all the time writes too.
        hand.land(4, 100, 400, at: 7, radius: 60)
        hand.move(4, 106, 400, at: 7.1, radius: 60)
        hand.move(4, 112, 400, at: 7.2, radius: 60)
        hand.lift(4)
        await hand.rest(until: 9)
        assertInk(page, hand, [[10_000, 20_000, 21_000], [10_000, 10_600, 11_200]])
    }

    /// On a slow device the end of one stroke can arrive after the start of the next.
    @MainActor
    func testAStrokeThatStartsBeforeTheLastOneEndedIsKept() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 100, 50, at: 0)
        hand.move(1, 200, 50, at: 0.1)
        hand.land(2, 7, 7, at: 0.2)
        hand.lift(2)
        hand.land(3, 100, 90, at: 0.3)
        hand.lift(1)
        hand.move(3, 150, 90, at: 0.4)
        hand.lift(3)
        await hand.rest(until: 3)
        XCTAssertEqual(Set(xs(page.strokes)), [[10_000, 20_000], [700], [10_000, 15_000]])
        XCTAssertEqual(page.strokes.count, 3)
    }

    // In the next ones a palm lifts before the finger that is writing.

    /// Runs the touches with something else happening after every step: a tick, the app being
    /// left, or nothing. A line that is held back and comes back must still be saved once.
    @MainActor
    private func replay(
        line: UInt = #line, _ play: @MainActor (Hand, @MainActor (Double) async -> Void) async -> [[Int64]]
    ) async {
        for kind in ["nothing", "unsent", "tick", "pause"] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            let written = await play(hand) { time in
                if kind == "unsent" {
                    hand.sender.perform(hand.touches.unsent())
                    await hand.sender.finished()
                } else if kind == "tick" {
                    hand.sender.perform(hand.touches.tick(at: time) + hand.touches.unsent())
                } else if kind == "pause" {
                    hand.sender.perform(hand.touches.pause())
                    hand.sender.sendNow()
                }
            }
            await hand.rest(until: 100)
            assertKept(page, hand, [written], kind, line: line)
        }
    }

    @MainActor
    func testAPalmThatSlidesAndLiftsDoesNotStopTheFinger() async {
        await replay { hand, pass in
            hand.land(1, 300, 300, at: 0)
            await pass(0)
            hand.land(2, 100, 50, at: 0.5)
            var line: [[Int64]] = [[10_000, 5000]]
            await pass(0.5)
            line += hand.slide(2, from: (100, 50), to: (104, 50), at: 0.5, moves: 4)
            await pass(0.52)
            hand.slide(1, from: (300, 300), to: (312, 300), at: 0.52, moves: 12)
            await pass(0.57)
            hand.lift(1)
            await pass(0.57)
            line += hand.slide(2, from: (104, 50), to: (109, 53), at: 0.57, moves: 5)
            await pass(0.6)
            line += hand.slide(2, from: (109, 53), to: (200, 50), at: 0.6, moves: 20)
            await pass(0.7)
            line += hand.slide(2, from: (200, 50), to: (400, 50), at: 0.7, moves: 40)
            await pass(0.9)
            hand.lift(2)
            return line
        }
    }

    @MainActor
    func testAPalmTapDoesNotStopAFingerThatWaits() async {
        await replay { hand, pass in
            hand.land(1, 100, 50, at: 0)
            await pass(0.5)
            hand.land(2, 300, 300, at: 0.8)
            await pass(0.8)
            hand.move(2, 300, 300, at: 0.9)
            hand.lift(2)
            await pass(0.9)
            var line: [[Int64]] = [[10_000, 5000]]
            line += hand.slide(1, from: (100, 50), to: (120, 50), at: 1, moves: 20)
            await pass(1.1)
            line += hand.slide(1, from: (120, 50), to: (400, 80), at: 1.1, moves: 280)
            hand.lift(1)
            return line
        }
    }

    @MainActor
    func testAPalmThatBrushesThePageCostsTheFingerNothing() async {
        await replay { hand, pass in
            hand.land(1, 100, 50, at: 0)
            var line: [[Int64]] = [[10_000, 5000]]
            line += hand.slide(1, from: (100, 50), to: (130, 50), at: 0, moves: 30)
            await pass(0.15)
            hand.land(2, 300, 300, at: 0.15)
            hand.slide(2, from: (300, 300), to: (308, 300), at: 0.15, moves: 8)
            await pass(0.19)
            line += hand.slide(1, from: (130, 50), to: (136, 50), at: 0.19, moves: 6)
            hand.slide(2, from: (308, 300), to: (315, 300), at: 0.22, moves: 7)
            await pass(0.25)
            hand.lift(2)
            await pass(0.25)
            line += hand.slide(1, from: (136, 50), to: (300, 50), at: 0.3, moves: 40)
            hand.lift(1)
            return line
        }
    }

    @MainActor
    func testAPalmThatShiftsAsTheFingerLandsDoesNotStopIt() async {
        await replay { hand, pass in
            hand.land(1, 300, 300, at: 0)
            hand.land(2, 100, 50, at: 1)
            await pass(1)
            hand.move(1, 312, 300, at: 1.02)
            await pass(1.02)
            hand.lift(1)
            await pass(1.02)
            var line: [[Int64]] = [[10_000, 5000]]
            line += hand.slide(2, from: (100, 50), to: (200, 50), at: 1.03, moves: 25)
            hand.lift(2)
            return line
        }
    }

    /// The end of one stroke arrives after the start of the next, and it still moves.
    @MainActor
    func testAStrokeThatStartsWhileTheLastOneMovesIsKept() async {
        for more in [10.0, 30.0, 80.0] {
            for length in [12.0, 50.0] {
                let page = PageOfNotes()
                let hand = Hand(on: page)
                hand.land(1, 100, 50, at: 0)
                var first: [[Int64]] = [[10_000, 5000]]
                first += hand.slide(1, from: (100, 50), to: (200, 50), at: 0, moves: 20)
                hand.land(2, 100, 90, at: 0.1)
                first += hand.slide(1, from: (200, 50), to: (200 + more, 50), at: 0.1, moves: 5)
                hand.lift(1)
                var second: [[Int64]] = [[10_000, 9000]]
                second += hand.slide(2, from: (100, 90), to: (100 + length, 95), at: 0.13, moves: 10)
                hand.lift(2)
                await hand.rest(until: 3)
                assertKept(page, hand, [first, second], "\(more) and \(length)")
            }
        }
    }

    /// A finger can land flat, or be broad for a moment, and then write.
    @MainActor
    func testAFingerThatIsBroadForAMomentLosesNothing() async {
        for startsBroad in [true, false] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            if startsBroad {
                hand.land(1, 100, 50, at: 0, radius: 60)
            } else {
                hand.land(1, 100, 50, at: 0)
            }
            hand.sender.perform(hand.touches.unsent())
            hand.move(1, 105, 50, at: 0.01, radius: 60)
            var line: [[Int64]] = [[10_000, 5000], [10_500, 5000]]
            line += hand.slide(1, from: (105, 50), to: (200, 60), at: 0.01, moves: 20)
            hand.lift(1)
            await hand.rest(until: 3)
            assertKept(page, hand, [line])
        }
    }

    // In the next ones a line is on the page, or is written in a small area, and must stay.

    /// The palm lands first, and slides and lifts while the finger draws a short line.
    @MainActor
    func testAPalmThatSlidesFarDoesNotTakeAShortLineAway() async {
        for (drawn, slid, more) in [(30.0, 62.0, 35.0), (39, 79, 40), (12, 100, 1)] {
            await replay { hand, pass in
                hand.land(1, 300, 300, at: 0)
                await pass(0)
                hand.land(2, 100, 50, at: 0.1)
                var line: [[Int64]] = [[10_000, 5000]]
                line += hand.slide(2, from: (100, 50), to: (100 + drawn, 50), at: 0.1, moves: 15)
                await pass(0.16)
                hand.slide(1, from: (300, 300), to: (300 + slid, 300), at: 0.2, moves: 20)
                await pass(0.28)
                XCTAssertTrue(places(hand.touches.liveInk.map(\.stroke)).contains(line), "it can still be seen")
                hand.lift(1)
                await pass(0.28)
                XCTAssertTrue(places(hand.touches.liveInk.map(\.stroke)).contains(line), "it can still be seen")
                line += hand.slide(2, from: (100 + drawn, 50), to: (100 + drawn + more, 50), at: 0.3, moves: 15)
                hand.lift(2)
                return line
            }
        }
    }

    /// The same, but the finger is there first.
    @MainActor
    func testAPalmThatLandsAndSlidesFarDoesNotTakeAShortLineAway() async {
        await replay { hand, pass in
            hand.land(1, 100, 50, at: 0)
            var line: [[Int64]] = [[10_000, 5000]]
            line += hand.slide(1, from: (100, 50), to: (135, 50), at: 0, moves: 20)
            await pass(0.1)
            hand.land(2, 300, 300, at: 0.1)
            await pass(0.1)
            hand.slide(2, from: (300, 300), to: (380, 300), at: 0.1, moves: 20)
            await pass(0.2)
            hand.lift(2)
            await pass(0.2)
            line += hand.slide(1, from: (135, 50), to: (173, 50), at: 0.2, moves: 20)
            hand.lift(1)
            return line
        }
    }

    /// A finger lands, draws 15 points, draws 15 more and lifts. A palm lands, slides, slides
    /// again and lifts. In all 70 orders of these the finger's line is kept.
    @MainActor
    func testNoOrderOfAFarSlidingPalmLosesAShortLine() async {
        var orders = 0
        for order in 0..<256 where order.nonzeroBitCount == 4 {
            orders += 1
            for slide in [20.0, 31, 50] {
                let page = PageOfNotes()
                let hand = Hand(on: page)
                var (x, palm, time) = (100.0, 300.0, 0.0)
                var (fingerSteps, palmSteps) = (0, 0)
                var line: [[Int64]] = []
                for bit in 0..<8 {
                    time += 0.1
                    if order >> bit & 1 == 1 {
                        fingerSteps += 1
                        if fingerSteps == 1 {
                            hand.land(1, x, 50, at: time)
                            line.append([10_000, 5000])
                        } else if fingerSteps == 4 {
                            hand.lift(1)
                        } else {
                            line += hand.slide(1, from: (x, 50), to: (x + 15, 50), at: time, moves: 10)
                            x += 15
                        }
                    } else {
                        palmSteps += 1
                        if palmSteps == 1 {
                            hand.land(2, palm, 300, at: time)
                        } else if palmSteps == 4 {
                            hand.lift(2)
                        } else {
                            hand.slide(2, from: (palm, 300), to: (palm + slide, 300), at: time, moves: 10)
                            palm += slide
                        }
                    }
                }
                await hand.rest(until: 10)
                assertKept(page, hand, [line], "order \(order), slide \(slide)")
            }
        }
        XCTAssertEqual(orders, 70)
    }

    /// The palm rests there, and slides when the shape is nearly done.
    @MainActor
    func testASlidingPalmDoesNotTakeASmallShapeAway() async {
        for shape in [Shape.eight, Shape.filledDot] {
            await replay { hand, pass in
                hand.land(9, 300, 300, at: 0)
                await pass(0)
                let line = hand.trace(1, shape, from: 1, seconds: 0.6) { part, time in
                    if part >= 0.8 {
                        hand.move(9, 300 + (part - 0.8) * 125, 300, at: time)
                        let isSeen = hand.touches.liveInk.contains { $0.stroke.points.x.first == 10_000 }
                        XCTAssertTrue(isSeen, "it can be seen")
                    }
                }
                await pass(1.6)
                hand.lift(9)
                return line
            }
        }
    }

    /// Every shape here is 10 screen points or more wide or high, so it stays, however long it
    /// took, and also if a palm slides beside it.
    @MainActor
    func testSmallShapesAreKeptAtAnyZoom() async {
        let shapes = [
            "eight": Shape.eight, "filled dot": Shape.filledDot, "one": Shape.one, "three": Shape.three,
            "circle of 12": Shape.circle(across: 12), "circle of 16": Shape.circle(across: 16),
            "zigzag": Shape.zigzag(across: 30, legs: 5),
        ]
        for (name, shape) in shapes {
            for zoom in [0.5, 1, 3] {
                for seconds in [0.6, 1.0, 3.0] {
                    for hasPalm in [false, true] {
                        let page = PageOfNotes()
                        let hand = Hand(on: page)
                        hand.touches.scale = zoom
                        if hasPalm {
                            hand.land(9, 300, 300, at: 0)
                        }
                        let line = hand.trace(1, Shape.zoomed(shape, zoom), from: 1, seconds: seconds) { part, time in
                            if hasPalm, part >= 0.8 {
                                hand.move(9, 300 + (part - 0.8) * 125 / zoom, 300, at: time)
                            }
                        }
                        hand.lift(9)
                        await hand.rest(until: 9)
                        assertKept(page, hand, [line], "\(name), zoom \(zoom), \(seconds) s, palm \(hasPalm)")
                    }
                }
            }
        }
    }

    /// The limit is 10 screen points. Below it a quick mark is a dot, and a slow one is a
    /// finger that rests.
    @MainActor
    func testASlowMarkStaysFromTenPointsOn() async {
        for zoom in [0.5, 1, 3] {
            for (across, seconds, isInk) in [(9.0, 0.5, true), (9, 1.5, false), (11, 0.5, true), (11, 1.5, true)] {
                for fromMiddle in [false, true] {
                    let page = PageOfNotes()
                    let hand = Hand(on: page)
                    hand.touches.scale = zoom
                    let shape = Shape.zigzag(across: across, legs: 3, fromMiddle: fromMiddle)
                    let line = hand.trace(1, Shape.zoomed(shape, zoom), from: 1, seconds: seconds)
                    await hand.rest(until: 9)
                    var expected: [[[Int64]]] = []
                    if isInk {
                        expected.append(line)
                    }
                    assertKept(page, hand, expected, "\(across) points in \(seconds) s, zoom \(zoom), \(fromMiddle)")
                }
            }
        }
    }

    /// The finger waits, a palm taps, and then the finger writes about 140 points of ink in
    /// an area 15 points wide. The second tap comes 0.2 seconds after the first.
    @MainActor
    func testSmallWritingAfterAPalmTapIsKept() async {
        for taps in [1, 2] {
            await replay { hand, pass in
                hand.land(1, 100, 50, at: 0)
                await pass(0)
                for tap in 0..<taps {
                    let time = 0.9 + Double(tap) * 0.2
                    hand.land(20 + tap, 300, 300, at: time)
                    await pass(time)
                    hand.lift(20 + tap)
                    await pass(time)
                }
                var line: [[Int64]] = [[10_000, 5000]]
                var time = 1.2
                for place in Shape.zigzag(across: 15, legs: 9).dropFirst() {
                    time += 0.01
                    hand.move(1, place.x, place.y, at: time)
                    line.append([Int64((place.x * 100).rounded()), Int64((place.y * 100).rounded())])
                }
                await pass(time)
                hand.lift(1)
                return line
            }
        }
    }

    // In the next ones a palm lands after the finger, leaves ink and lifts. The size of the
    // finger's drawing must still count from where the finger landed.

    @MainActor
    func testAWaitingFingerIsNotMeasuredAgainAfterATap() async {
        for after in [1.0, 5, 9, 11] {
            await replay { hand, pass in
                hand.land(1, 100, 50, at: 0)
                var line: [[Int64]] = [[10_000, 5000]]
                line += hand.slide(1, from: (100, 50), to: (109, 50), at: 0.1, moves: 6)
                await pass(0.2)
                hand.land(2, 300, 300, at: 0.9)
                await pass(0.9)
                hand.lift(2)
                await pass(0.9)
                line += hand.slide(1, from: (109, 50), to: (109 + after, 50), at: 1, moves: 6)
                XCTAssertTrue(places(hand.touches.liveInk.map(\.stroke)).contains(line), "it can be seen again")
                await pass(1.1)
                hand.lift(1)
                return line
            }
        }
    }

    /// A quick loop, 9 points wide and 11 high. No part of it after the palm is that big.
    @MainActor
    func testAQuickLoopIsKeptWhenAPalmSlidesDuringIt() async {
        await replay { hand, pass in
            hand.land(1, 100, 50, at: 0)
            hand.move(1, 106, 44, at: 0.1)
            hand.move(1, 109, 50, at: 0.15)
            await pass(0.15)
            hand.land(2, 300, 300, at: 0.2)
            await pass(0.2)
            hand.slide(2, from: (300, 300), to: (312, 300), at: 0.2, moves: 6)
            await pass(0.25)
            hand.lift(2)
            await pass(0.25)
            hand.move(1, 106, 55, at: 0.35)
            hand.move(1, 100, 50, at: 0.45)
            await pass(0.45)
            hand.lift(1)
            return [[10_000, 5000], [10_600, 4400], [10_900, 5000], [10_600, 5500], [10_000, 5000]]
        }
    }

    /// The finger draws 9 points, and 9 more after each of the taps: 54 in all.
    @MainActor
    func testFiveTapsDoNotTakeALineAway() async {
        await replay { hand, pass in
            hand.land(1, 100, 50, at: 0)
            var line: [[Int64]] = [[10_000, 5000]]
            line += hand.slide(1, from: (100, 50), to: (109, 50), at: 0.1, moves: 6)
            for tap in 1...5 {
                let time = Double(tap) * 0.9
                let x = 100 + Double(tap) * 9
                hand.land(20 + tap, 300, 300, at: time)
                await pass(time)
                hand.lift(20 + tap)
                await pass(time)
                line += hand.slide(1, from: (x, 50), to: (x + 9, 50), at: time + 0.1, moves: 6)
                await pass(time + 0.2)
            }
            hand.lift(1)
            return line
        }
    }

    /// iPadOS can report the last piece of a drawing together with a palm that gets big, or
    /// with one broad reading, after a tap has hidden the drawing.
    @MainActor
    func testTheTenthPointCountsInAnEventWithOtherTouches() async {
        for fingerIsFirst in [true, false] {
            await replay { hand, pass in
                hand.land(1, 100, 50, at: 0)
                hand.move(1, 109, 50, at: 0.1)
                hand.land(2, 300, 300, at: 0.9)
                hand.lift(2)
                await pass(0.9)
                hand.land(3, 400, 300, at: 1)
                await pass(1)
                let finger = TouchMove(
                    id: 1, readings: [hand.reading(109.5, 50, 1.1, radius: 60), hand.reading(111, 50, 1.11, radius: 60)])
                let palm = TouchMove(id: 3, readings: [hand.reading(440, 300, 1.1)])
                if fingerIsFirst {
                    hand.sender.perform(hand.touches.moved([finger, palm]))
                } else {
                    hand.sender.perform(hand.touches.moved([palm, finger]))
                }
                hand.lift(3)
                await pass(1.2)
                hand.lift(1)
                return [[10_000, 5000], [10_900, 5000], [10_950, 5000], [11_100, 5000]]
            }
        }
    }

    /// Dividing by the zoom and multiplying again can give a hair less than 10.
    @MainActor
    func testExactlyTenPointsAreEnoughAtAnyZoom() async {
        for zoom in [0.4, 0.7, 1, 1.37, 2.6, 3] {
            for start in 100..<140 {
                let page = PageOfNotes()
                let hand = Hand(on: page)
                hand.touches.scale = zoom
                hand.land(1, Double(start) / zoom, 50, at: 0)
                hand.move(1, Double(start + 10) / zoom, 50, at: 1)
                hand.lift(1)
                await hand.rest(until: 9)
                XCTAssertEqual(page.strokes.count, 1, "from \(start), zoom \(zoom)")
            }
        }
    }

    // In the next ones other things happen while a finger writes in a small area.

    /// The palm slides and lifts before the finger has drawn 10 points.
    @MainActor
    func testTwoTouchesThatLandAtTheSameTimeLoseNothing() async {
        for fingerIsFirst in [true, false] {
            await replay { hand, pass in
                if fingerIsFirst {
                    hand.land(1, 100, 50, at: 0)
                    hand.land(2, 300, 300, at: 0)
                } else {
                    hand.land(2, 300, 300, at: 0)
                    hand.land(1, 100, 50, at: 0)
                }
                await pass(0)
                var line: [[Int64]] = [[10_000, 5000]]
                line += hand.slide(1, from: (100, 50), to: (106, 50), at: 0.1, moves: 4)
                hand.slide(2, from: (300, 300), to: (312, 300), at: 0.2, moves: 6)
                await pass(0.3)
                hand.lift(2)
                await pass(0.3)
                line += hand.slide(1, from: (106, 50), to: (113, 50), at: 0.4, moves: 4)
                hand.lift(1)
                return line
            }
        }
    }

    /// 300 points of ink, never more than 30 points across, by a finger that waited first.
    @MainActor
    func testWritingInASmallAreaIsKept() async {
        for earlier in [0, 2] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            var expected: [[[Int64]]] = []
            hand.land(1, 100, 50, at: 0)
            for number in 0..<earlier {
                var stroke: [[Int64]] = []
                for x in hand.draw(number + 10, y: 90, at: 0.1 + Double(number) * 0.3) {
                    stroke.append([x, 9000])
                }
                expected.append(stroke)
            }
            hand.land(2, 300, 300, at: 0.9)
            hand.lift(2)
            var line: [[Int64]] = [[10_000, 5000]]
            for leg in 0..<10 {
                let (left, right) = ((100.0, 50.0 + Double(leg)), (130.0, 50.0 + Double(leg)))
                let time = 1 + Double(leg) * 0.1
                if leg % 2 == 0 {
                    line += hand.slide(1, from: left, to: right, at: time, moves: 12)
                } else {
                    line += hand.slide(1, from: right, to: left, at: time, moves: 12)
                }
            }
            hand.lift(1)
            await hand.rest(until: 9)
            assertKept(page, hand, expected + [line], "after \(earlier) strokes")
        }
    }

    /// A palm trembles all the time. That makes a long path, but a small drawing.
    @MainActor
    func testAPalmThatTremblesForAMinuteLeavesNothing() async {
        // It first lies there alone for this long, in seconds.
        for alone in [0.0, 10, 50] {
            var random = Dice(state: 7)
            let page = PageOfNotes()
            let hand = Hand(on: page)
            var expected: [[Int64]] = []
            var time = 0.0
            hand.land(0, 300, 300, at: 0)
            /// A sixtieth of a second, in which it moves by up to 3 points from its place.
            func tremble() {
                time += 1.0 / 60
                let (x, y) = (Double(random.roll(61)) / 10 - 3, Double(random.roll(61)) / 10 - 3)
                hand.move(0, 300 + x, 300 + y, at: time)
            }
            while time < alone {
                tremble()
            }
            while time < 60 {
                let id = expected.count + 1
                let length = [100.0, 30, 12][id % 3]
                hand.land(id, 100, 50, at: time)
                var line: [Int64] = [10_000]
                for step in 1...20 {
                    tremble()
                    let x = 100 + length * Double(step) / 20
                    hand.move(id, x, 50, at: time)
                    line.append(Int64((x * 100).rounded()))
                }
                hand.lift(id)
                expected.append(line)
                for _ in 0..<random.roll(30) {
                    tremble()
                }
                hand.sender.perform(hand.touches.tick(at: time) + hand.touches.unsent())
                await Task.yield()
            }
            hand.lift(0)
            await hand.rest(until: 70)
            XCTAssertGreaterThan(expected.count, 10)
            assertInk(page, hand, expected)
        }
    }

    /// One wrong reading of a very broad touch, with no other touch there.
    @MainActor
    func testABroadReadingDoesNotTakeALineAway() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 100, 50, at: 0)
        hand.move(1, 120, 50, at: 0.1)
        hand.move(1, 138, 50, at: 0.2, radius: 60)
        hand.move(1, 140, 50, at: 0.3)
        hand.lift(1)
        await hand.rest(until: 3)
        assertInk(page, hand, [[10_000, 12_000, 13_800, 14_000]])
    }

    /// The page goes away after a line was held back and came back. The palm that slid lifts
    /// before, or is still there.
    @MainActor
    func testClosingThePageKeepsALineThatWasHeldBack() async {
        for palmLifts in [true, false] {
            let page = PageOfNotes()
            let hand = Hand(on: page)
            hand.land(1, 300, 300, at: 0)
            hand.land(2, 100, 50, at: 0.1)
            hand.sender.perform(hand.touches.unsent())
            await hand.sender.finished()
            hand.slide(1, from: (300, 300), to: (320, 300), at: 0.1, moves: 5)
            var line: [[Int64]] = [[10_000, 5000]]
            XCTAssertFalse(places(hand.touches.liveInk.map(\.stroke)).contains(line))
            if palmLifts {
                hand.lift(1)
            }
            line += hand.slide(2, from: (100, 50), to: (130, 50), at: 0.2, moves: 10)
            XCTAssertTrue(places(hand.touches.liveInk.map(\.stroke)).contains(line))
            hand.sender.perform(hand.touches.stop())
            hand.sender.sendNow()
            // Too late, the page is closed.
            hand.move(2, 140, 50, at: 0.3)
            hand.lift(2)
            assertKept(page, hand, [line])
        }
    }

    /// Several strokes beside a palm that lies still, then it lifts. It leaves no mark, also
    /// when ink is sent in the middle.
    @MainActor
    func testAPalmThatStaysForShortStrokesLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        var expected: [[Int64]] = []
        hand.land(1, 300, 300, at: 0)
        for number in 0..<6 {
            let time = 0.1 + Double(number) * 0.4
            hand.sender.perform(hand.touches.unsent())
            expected.append(hand.draw(number + 2, y: 50, at: time, length: 12))
            hand.move(1, 300 + Double(number), 300, at: time + 0.3)
            hand.sender.perform(hand.touches.tick(at: time + 0.3))
        }
        hand.lift(1)
        await hand.rest(until: 9)
        assertInk(page, hand, expected)
    }

    @MainActor
    func testAnInterruptedFingerStrokeIsTakenBack() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 100, 50, at: 0)
        hand.move(1, 200, 50, at: 0.1)
        hand.sender.perform(hand.touches.unsent())
        await hand.sender.finished()
        XCTAssertEqual(page.saved.count, 1)
        hand.sender.perform(hand.touches.cancelled(1))
        await hand.rest(until: 3)
        assertInk(page, hand, [])
    }

    /// When the page is zoomed, a small move on the page is a big one of the hand.
    @MainActor
    func testDistancesAreOnesOfTheHand() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.touches.scale = 10
        hand.land(1, 100, 50, at: 0)
        hand.move(1, 102, 50, at: 2)
        hand.lift(1)
        await hand.rest(until: 5)
        assertInk(page, hand, [[10_000, 10_200]])
    }

    // MARK: Saving

    /// Leaving the app must not wait for a palm, a correction or the preparing of a stroke.
    @MainActor
    func testPausingSavesEverythingAtOnce() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.draw(1, y: 50, at: 0)
        hand.land(2, 100, 90, at: 0.3)
        hand.move(2, 150, 90, at: 0.4)
        hand.sender.perform(hand.touches.pause())
        hand.sender.sendNow()
        XCTAssertEqual(page.strokes.count, 1)
        XCTAssertEqual(page.saved.count, 2)
        XCTAssertEqual(page.saved.last?.points.x, [10_000, 15_000])
    }

    @MainActor
    func testAStrokeGoesOnAfterAPauseAndIsSentOnce() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 1, 1, at: 0, pencil: true)
        hand.sender.perform(hand.touches.unsent())
        // Gives the preparing a chance to start, so that `sendNow` overtakes it.
        await Task.yield()
        hand.sender.perform(hand.touches.pause())
        hand.sender.sendNow()
        XCTAssertEqual(xs(page.saved), [[100]])
        hand.move(1, 2, 1, at: 1, pencil: true)
        hand.lift(1)
        await hand.rest(until: 3)
        assertInk(page, hand, [[100, 200]])
    }

    @MainActor
    func testClosingThePageKeepsTheStrokeUnderThePen() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 1, 1, at: 0, pencil: true)
        hand.move(1, 2, 1, at: 1, pencil: true)
        hand.sender.perform(hand.touches.stop())
        hand.sender.sendNow()
        assertInk(page, hand, [[100, 200]])
    }

    /// Five minutes at 240 readings a second. Preparing it must not hold up the pen.
    @MainActor
    func testAFiveMinuteStrokeIsPreparedInTheBackground() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 0, 0, at: 0, pencil: true)
        var expected: [Int64] = [0]
        for index in 1..<72_000 {
            let x = index * 7 % 50_000
            hand.move(1, Double(x) / 100, 3, at: Double(index) / 240, pencil: true)
            expected.append(Int64(x))
        }
        hand.sender.perform(hand.touches.unsent())
        hand.move(1, 1, 3, at: 300, pencil: true)
        expected.append(100)
        hand.lift(1)
        // Nothing was prepared before these returned, and the ink is still drawn.
        XCTAssertTrue(page.saved.isEmpty)
        XCTAssertEqual(hand.sender.unfinished.count, 1)
        await hand.rest(until: 302)
        assertInk(page, hand, [expected])
    }

    /// Whatever the hands do, in any order: every pencil stroke is kept whole, and the page
    /// shows exactly what the core has. `PageOfNotes` fails on changes that don't fit.
    @MainActor
    func testNoOrderOfTouchesLosesPencilInk() async {
        for seed in 1...200 {
            var random = Dice(state: UInt64(seed))
            let page = PageOfNotes()
            let hand = Hand(on: page)
            var pencil: [[Int64]] = []
            var expected: [[[Int64]]] = []
            var time = 0.0
            for _ in 0..<120 {
                time += Double(random.roll(30)) / 100
                let finger = random.roll(3)
                let x = random.roll(500)
                let y = random.roll(700)
                // The first part has only fingers.
                var kinds = 5
                if time >= 4 {
                    kinds = 9
                }
                switch random.roll(kinds) {
                case 0:
                    hand.land(finger, Double(x), 300, at: time, radius: Double(random.roll(50)))
                case 1, 2:
                    hand.move(finger, Double(x), 300, at: time, radius: Double(random.roll(50)))
                case 3:
                    hand.lift(finger)
                case 4:
                    hand.sender.perform(hand.touches.tick(at: time) + hand.touches.unsent())
                    if random.roll(2) == 0 {
                        hand.sender.perform(hand.touches.cancelled(finger))
                    } else {
                        await hand.sender.finished()
                    }
                case 5:
                    if !pencil.isEmpty {
                        expected.append(pencil)
                    }
                    hand.land(9, Double(x), Double(y), at: time, pencil: true)
                    pencil = [[Int64(x * 100), Int64(y * 100)]]
                case 6, 7:
                    if !pencil.isEmpty {
                        hand.move(9, Double(x), Double(y), at: time, pencil: true)
                        pencil.append([Int64(x * 100), Int64(y * 100)])
                    }
                default:
                    if !pencil.isEmpty {
                        expected.append(pencil)
                    }
                    pencil = []
                    hand.lift(9)
                    hand.sender.sendNow()
                }
            }
            if !pencil.isEmpty {
                expected.append(pencil)
            }
            hand.sender.perform(hand.touches.stop())
            await hand.sender.finished()
            XCTAssertFalse(expected.isEmpty)
            let written = page.strokes.filter { $0.points.altitude != nil }
            XCTAssertEqual(places(written), expected, "seed \(seed)")
            let shown = page.strokes.sorted { $0.id.uuidString < $1.id.uuidString }
            let saved = page.saved.sorted { $0.id.uuidString < $1.id.uuidString }
            XCTAssertEqual(shown, saved, "seed \(seed)")
        }
    }

    /// The same for the end of one pencil stroke mixed with the start of the next, as if
    /// iPadOS reported them late. Corrections come late too, and in any order.
    @MainActor
    func testNoOrderOfOverlappingPencilStrokesLosesInk() async {
        for seed in 1...200 {
            var random = Dice(state: UInt64(seed))
            let page = PageOfNotes()
            let hand = Hand(on: page)
            var strokes: [[TouchReading]] = []
            var expected: [[[Int64]]] = []
            var late: [TouchReading] = []
            var time = 0.0
            for number in 0..<8 {
                var readings: [TouchReading] = []
                var points: [[Int64]] = []
                for index in 0...random.roll(6) {
                    time += 0.01
                    let (x, y, force) = (random.roll(500), random.roll(700), 1 + random.roll(1000))
                    readings.append(
                        hand.reading(
                            Double(x), Double(y), time, pencil: true, force: Double(force) / 1000,
                            estimate: number * 10 + index))
                    points.append([Int64(x * 100), Int64(y * 100), Int64(force)])
                }
                strokes.append(readings)
                expected.append(points)
            }
            var next = 0
            var open: [Int] = []
            // Every second run also leaves the app at random moments. After that the strokes
            // that are done take no more corrections, so those runs compare only the places.
            let pauses = seed % 2 == 0
            var given: [[[Int64]]] = []
            while next < strokes.count || !open.isEmpty {
                var id = next
                if !open.isEmpty, next == strokes.count || random.roll(4) > 0 {
                    id = open[random.roll(open.count)]
                }
                if id < next, strokes[id].isEmpty {
                    if random.roll(5) == 0 {
                        hand.sender.perform(hand.touches.cancelled(id))
                    } else {
                        hand.lift(id)
                    }
                    open.removeAll { $0 == id }
                } else {
                    let real = strokes[id].removeFirst()
                    late.append(real)
                    var guess = real
                    guess.sample.pencil?.force = 0
                    if id == given.count {
                        given.append([])
                    }
                    given[id].append([Int64(real.sample.x * 100), Int64(real.sample.y * 100)])
                    if id == next {
                        hand.land(id, guess, pencil: true)
                        open.append(id)
                        next += 1
                    } else {
                        hand.move(id, [guess])
                    }
                }
                if !late.isEmpty, random.roll(2) == 0 {
                    let real = late.remove(at: random.roll(min(late.count, 4)))
                    hand.sender.perform(hand.touches.corrected(real.estimate ?? 0, with: real.sample, isFinal: true))
                }
                switch random.roll(8) {
                case 0:
                    hand.sender.perform(hand.touches.unsent())
                case 1:
                    hand.sender.perform(hand.touches.tick(at: time))
                case 2:
                    await hand.sender.finished()
                case 3:
                    if pauses {
                        hand.sender.perform(hand.touches.pause())
                        hand.sender.sendNow()
                        XCTAssertEqual(places(page.saved), given, "seed \(seed)")
                    }
                default:
                    break
                }
            }
            for real in late {
                hand.sender.perform(hand.touches.corrected(real.estimate ?? 0, with: real.sample, isFinal: true))
            }
            await hand.rest(until: time + 5)
            var written: [[[Int64]]] = []
            for stroke in page.strokes {
                var points: [[Int64]] = []
                for index in stroke.points.x.indices {
                    points.append([stroke.points.x[index], stroke.points.y[index], stroke.points.force?[index] ?? -1])
                }
                written.append(points)
            }
            if pauses {
                XCTAssertEqual(places(page.strokes), given, "seed \(seed)")
            } else {
                XCTAssertEqual(written, expected, "seed \(seed)")
            }
            XCTAssertEqual(page.strokes, page.saved, "seed \(seed)")
            XCTAssertTrue(hand.touches.isIdle, "seed \(seed)")
        }
    }

    /// Up to three palms land, slide by up to 100 points, turn broad and lift, at any moment
    /// while a finger draws a line or a small shape. The drawing must be kept whole if it is 10
    /// points or more wide or high, counted from where the finger landed, and it must be seen
    /// from then on. Smaller ones can be lost, as `PenTouches` says, but never a part of one.
    @MainActor
    func testNoOrderOfPalmsLosesAFingerDrawingOfTenPoints() async {
        var smallOnes = 0
        for seed in 1...300 {
            var random = Dice(state: UInt64(seed))
            let page = PageOfNotes()
            let hand = Hand(on: page)
            var palms: [(id: Int, x: Int, y: Int)] = []
            var nextPalm = 100
            var lines: [(points: [[Int64]], mustStay: Bool)] = []
            var line: [[Int64]] = []
            var time = 0.0
            /// 0 lands a palm, 1 and 2 move one, 3 lifts one.
            func palm(_ kind: Int) {
                var radius = 15.0
                if random.roll(12) == 0 {
                    radius = 60
                }
                if kind == 0 {
                    if palms.count < 3 {
                        palms.append((nextPalm, 1000 + random.roll(500), 500 + random.roll(200)))
                        nextPalm += 1
                        let new = palms[palms.count - 1]
                        hand.land(new.id, Double(new.x), Double(new.y), at: time, radius: radius)
                    }
                } else if !palms.isEmpty {
                    let index = random.roll(palms.count)
                    let one = palms[index]
                    if kind < 3 {
                        hand.move(
                            one.id, Double(one.x + random.roll(81)), Double(one.y + random.roll(61)), at: time, radius: radius)
                    } else {
                        hand.lift(one.id)
                        palms.remove(at: index)
                    }
                }
            }
            func somethingElse() async {
                switch random.roll(10) {
                case 0:
                    hand.sender.perform(hand.touches.tick(at: time))
                case 1:
                    hand.sender.perform(hand.touches.unsent())
                case 2:
                    hand.sender.perform(hand.touches.pause())
                    hand.sender.sendNow()
                case 3:
                    await hand.sender.finished()
                default:
                    break
                }
            }
            for finger in 0..<6 {
                line = []
                time += Double(random.roll(60)) / 100
                for _ in 0..<random.roll(8) {
                    time += 0.05
                    palm(random.roll(4))
                    await somethingElse()
                }
                var x = 100 + random.roll(200)
                var y = 100 + random.roll(200)
                let (left, top) = (x - 7, y - 7)
                let isSmall = random.roll(2) == 0
                line = [[Int64(x * 100), Int64(y * 100)]]
                hand.land(finger, Double(x), Double(y), at: time)
                var mustStay = false
                var moves = 25
                if isSmall {
                    moves = 60
                }
                for _ in 0..<random.roll(moves) {
                    time += Double(random.roll(20)) / 100
                    if random.roll(2) == 0 {
                        palm(random.roll(4))
                    } else {
                        if isSmall {
                            x = min(max(x + random.roll(9) - 4, left), left + 14)
                            y = min(max(y + random.roll(9) - 4, top), top + 14)
                        } else {
                            x += random.roll(9)
                            y += random.roll(5)
                        }
                        var radius = 15.0
                        if random.roll(12) == 0 {
                            radius = 60
                        }
                        hand.move(finger, Double(x), Double(y), at: time, radius: radius)
                        line.append([Int64(x * 100), Int64(y * 100)])
                    }
                    await somethingElse()
                    if size(line) >= 10 {
                        mustStay = true
                        let isSeen = places(hand.touches.liveInk.map(\.stroke)).contains(line)
                        XCTAssertTrue(isSeen, "it can be seen, seed \(seed)")
                    }
                }
                let hasLongEnd = random.roll(2) == 0
                for step in 0..<30 where hasLongEnd {
                    time += 0.01
                    x += 5
                    y += step % 2
                    hand.move(finger, Double(x), Double(y), at: time)
                    line.append([Int64(x * 100), Int64(y * 100)])
                    if random.roll(3) == 0 {
                        palm(1)
                    }
                    await somethingElse()
                }
                hand.lift(finger)
                lines.append((line, mustStay || hasLongEnd))
                if mustStay, isSmall, !hasLongEnd {
                    smallOnes += 1
                }
            }
            hand.sender.perform(hand.touches.stop())
            await hand.sender.finished()
            let written = places(page.strokes)
            var expected: [[[Int64]]] = []
            for line in lines where line.mustStay || written.contains(line.points) {
                expected.append(line.points)
            }
            assertKept(page, hand, expected, palmsFrom: 100_000, "seed \(seed)")
        }
        XCTAssertGreaterThan(smallOnes, 100)
    }

    // MARK: With a real library

    /// Ten minutes of fast pencil writing with a palm on the page: 1,880 strokes of 60 readings,
    /// with first guesses for the force, late corrections and predicted points. A new page
    /// every minute, as in real notes.
    @MainActor
    func testTenMinutesOfFastWritingLosesNothing() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let began = Date.now
        var nextTick = 0.5
        for minute in 0..<10 {
            var page: OpenPage? = OpenPage(folder: folder, start: NewPage())
            await page?.open()
            let hand = Hand(on: try XCTUnwrap(page))
            var expected: [Points] = []
            var late: [(Int, PenSample)] = []
            for number in (minute * 188)..<(minute * 188 + 188) {
                let startsAt = number * 320
                let palm = 100_000 + number / 10
                if number % 10 == 0 {
                    hand.land(palm, 300, 500, at: Double(startsAt - 40) / 1000)
                }
                var points = Points(x: [], y: [], t: [], force: [], altitude: [], azimuth: [], roll: [])
                for index in 0..<60 {
                    let ms = startsAt + index * 4
                    let time = Double(ms) / 1000
                    let x = (number * 131 + index * 37) % 61_200
                    let y = (number * 977 + index * index) % 79_200
                    let force = (number + index * 13) % 1001
                    points.x.append(Int64(x))
                    points.y.append(Int64(y))
                    points.t.append(Int64(index * 4))
                    points.force?.append(Int64(force))
                    points.altitude?.append(57)
                    points.azimuth?.append(57)
                    points.roll?.append(0)
                    let estimate = number * 60 + index
                    let place = (Double(x) / 100, Double(y) / 100)
                    let guess = hand.reading(place.0, place.1, time, pencil: true, force: 0.333, estimate: estimate)
                    let real = hand.reading(place.0, place.1, time, pencil: true, force: Double(force) / 1000).sample
                    late.append((estimate, real))
                    if index == 0 {
                        hand.land(number, guess, pencil: true)
                    } else {
                        hand.move(number, [guess], predicted: [PenSample(x: 999, y: 999, time: time + 0.01)])
                    }
                    if index % 20 == 0 {
                        hand.move(palm, 300 + Double(number % 10) * 5, 500, at: time)
                    }
                    // Eight readings late, so some arrive after the pen has lifted.
                    if late.count > 8 {
                        let (estimate, sample) = late.removeFirst()
                        hand.sender.perform(hand.touches.corrected(estimate, with: sample, isFinal: true))
                    }
                    if time >= nextTick {
                        nextTick += 0.5
                        hand.sender.perform(hand.touches.tick(at: time) + hand.touches.unsent())
                        await Task.yield()
                    }
                }
                hand.lift(number)
                if number % 10 == 9 {
                    hand.lift(palm)
                }
                expected.append(points)
            }
            for (estimate, sample) in late {
                hand.sender.perform(hand.touches.corrected(estimate, with: sample, isFinal: true))
            }
            await hand.rest(until: 1000)
            await page?.save()
            XCTAssertEqual(page?.status, "Saved")
            XCTAssertEqual(page?.strokes.map(\.points), expected)
            page = nil
            let again = OpenPage(folder: folder, start: NewestPage())
            await again.open()
            XCTAssertEqual(again.strokes.map(\.points), expected)
        }
        XCTAssertLessThan(Date.now.timeIntervalSince(began), 60)
    }

    /// The same length with a finger. A palm lands first, rests for ten strokes and creeps along.
    /// Every other palm creeps 9 points in all and leaves nothing. The rest creep 54 points, and
    /// each leaves one mark.
    @MainActor
    func testTenMinutesOfFingerWritingBesideAPalmLosesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        var expected: [[Int64]] = []
        var ys: [[Int64]] = []
        for number in 0..<1500 {
            let time = Double(number) * 0.4
            let palm = 100_000 + number / 10
            if number % 10 == 0 {
                hand.land(palm, 300, 500, at: time)
            }
            // Long, short and very short ones.
            let length = [100.0, 30.0, 12.0][number % 3]
            let y = 50 + number % 600
            expected.append(hand.draw(number, y: Double(y), at: time + 0.05, length: length, rise: 1))
            var stroke: [Int64] = []
            for step in 0...10 {
                stroke.append(Int64((y + step) * 100))
            }
            ys.append(stroke)
            var creep = 1
            if number / 10 % 2 == 1 {
                creep = 6
            }
            hand.move(palm, 300 + Double(number % 10 * creep), 500, at: time + 0.3)
            if number % 10 == 9 {
                hand.lift(palm)
                if creep == 6 {
                    var mark: [Int64] = [30_000]
                    for step in 0..<10 {
                        mark.append(Int64(30_000 + step * 600))
                    }
                    expected.append(mark)
                    ys.append(Array(repeating: 50_000, count: 11))
                }
            }
            hand.sender.perform(hand.touches.tick(at: time + 0.3))
            await Task.yield()
        }
        await hand.rest(until: 1000)
        assertInk(page, hand, expected)
        XCTAssertEqual(page.strokes.map(\.points.y), ys)
    }

    @MainActor
    func testTwoWindowsOnOnePageLoseNothing() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        var left: OpenPage? = OpenPage(folder: folder)
        await left?.open()
        var right: OpenPage? = OpenPage(folder: folder)
        await right?.open()
        var pencil: Hand? = Hand(on: try XCTUnwrap(left))
        var finger: Hand? = Hand(on: try XCTUnwrap(right))
        var expected: Set<[Int64]> = []
        for number in 1...20 {
            let time = Double(number)
            if let pencil, let finger {
                expected.insert(pencil.draw(number, y: 50, at: time, pencil: true, length: Double(number * 20)))
                expected.insert(finger.draw(number, y: 90, at: time, length: Double(number * 20 + 10)))
                await pencil.rest(until: time + 0.5)
                await finger.rest(until: time + 0.5)
            }
        }
        await pencil?.rest(until: 100)
        await finger?.rest(until: 100)
        await left?.save()
        await right?.save()
        XCTAssertEqual(left?.status, "Saved")
        XCTAssertEqual(right?.status, "Saved")
        pencil = nil
        finger = nil
        left = nil
        right = nil
        let again = OpenPage(folder: folder)
        await again.open()
        XCTAssertEqual(again.strokes.count, 40)
        XCTAssertEqual(Set(xs(again.strokes)), expected)
    }

    /// The other window erases a stroke while the pen is still on it.
    @MainActor
    func testInkTheCoreRejectsHalfwayIsKept() async throws {
        let folder = temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        var page: OpenPage? = OpenPage(folder: folder)
        await page?.open()
        var hand: Hand? = Hand(on: try XCTUnwrap(page))
        hand?.land(1, 1, 1, at: 0, pencil: true)
        hand?.sender.perform(hand?.touches.unsent() ?? [])
        await hand?.sender.finished()
        let id = try XCTUnwrap(hand?.touches.liveInk.first?.stroke.id)
        page?.send(.remove(list: .items, id: id))
        hand?.move(1, 2, 1, at: 1, pencil: true)
        hand?.lift(1)
        await hand?.rest(until: 3)
        await page?.save()
        XCTAssertEqual(xs(page?.strokes ?? []), [[100, 200]])
        hand = nil
        page = nil
        let again = OpenPage(folder: folder)
        await again.open()
        XCTAssertEqual(xs(again.strokes), [[100, 200]])
    }
}
