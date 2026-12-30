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

    /// A line to the right, 100 points long, in a fifth of a second. Gives its x values.
    @discardableResult
    func draw(_ id: Int, y: Double, at time: Double, pencil: Bool = false, length: Double = 100) -> [Int64] {
        land(id, 100, y, at: time, pencil: pencil)
        var xs: [Int64] = [10_000]
        for step in 1...10 {
            let x = 100 + length * Double(step) / 10
            move(id, x, y, at: time + 0.02 * Double(step), pencil: pencil)
            xs.append(Int64((x * 100).rounded()))
        }
        lift(id)
        return xs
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

private func xs(_ strokes: [Stroke]) -> [[Int64]] {
    var all: [[Int64]] = []
    for stroke in strokes {
        all.append(stroke.points.x)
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

    @MainActor
    func testAPalmThatLandsFirstDoesNotStopTheFinger() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.move(1, 302, 301, at: 0.3)
        hand.sender.perform(hand.touches.unsent())
        let first = hand.draw(2, y: 50, at: 1)
        // It stays for the next stroke and for a decimal point, and slides along.
        hand.move(1, 330, 301, at: 1.5)
        let second = hand.draw(3, y: 90, at: 2)
        hand.land(4, 7, 7, at: 3)
        hand.lift(4)
        hand.move(1, 390, 301, at: 3.5)
        hand.lift(1)
        await hand.rest(until: 6)
        assertInk(page, hand, [first, second, [700]])
    }

    @MainActor
    func testADecimalPointBesideARestingPalmIsKept() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.land(2, 7, 7, at: 1)
        hand.lift(2)
        hand.move(1, 340, 300, at: 2)
        hand.lift(1)
        await hand.rest(until: 6)
        assertInk(page, hand, [[700]])
    }

    @MainActor
    func testAPalmThatSlidBeforeTheFingerLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0)
        hand.move(1, 315, 300, at: 0.3)
        let line = hand.draw(2, y: 50, at: 1)
        hand.lift(1)
        await hand.rest(until: 6)
        assertInk(page, hand, [line])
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

    @MainActor
    func testAPalmThatLandsDuringAStrokeLeavesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 100, 50, at: 0)
        hand.move(1, 150, 50, at: 0.1)
        hand.land(2, 300, 300, at: 0.15)
        hand.move(1, 200, 50, at: 0.2)
        hand.move(2, 320, 300, at: 0.25)
        hand.lift(1)
        hand.move(2, 350, 300, at: 0.3)
        hand.lift(2)
        await hand.rest(until: 3)
        assertInk(page, hand, [[10_000, 15_000, 20_000]])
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
    func testABroadTouchIsAPalmEvenIfItGrows() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        hand.land(1, 300, 300, at: 0, radius: 60)
        hand.move(1, 400, 300, at: 0.1, radius: 60)
        hand.lift(1)
        hand.land(2, 300, 300, at: 1, radius: 12)
        hand.move(2, 305, 300, at: 1.1, radius: 60)
        hand.move(2, 400, 300, at: 1.2, radius: 60)
        hand.lift(2)
        await hand.rest(until: 5)
        assertInk(page, hand, [])
        // A thumb that flattens at the end of a long stroke was still writing.
        hand.land(3, 100, 300, at: 6)
        hand.move(3, 200, 300, at: 6.1)
        hand.move(3, 210, 300, at: 6.2, radius: 60)
        hand.lift(3)
        await hand.rest(until: 9)
        assertInk(page, hand, [[10_000, 20_000, 21_000]])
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
            var pencil: [Int64] = []
            var expected: [[Int64]] = []
            var time = 0.0
            for _ in 0..<120 {
                time += Double(random.roll(30)) / 100
                let finger = random.roll(3)
                let x = random.roll(500)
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
                    hand.land(9, Double(x), 50, at: time, pencil: true)
                    pencil = [Int64(x * 100)]
                case 6, 7:
                    if !pencil.isEmpty {
                        hand.move(9, Double(x), 50, at: time, pencil: true)
                        pencil.append(Int64(x * 100))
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
            XCTAssertEqual(xs(written), expected, "seed \(seed)")
            let shown = page.strokes.sorted { $0.id.uuidString < $1.id.uuidString }
            let saved = page.saved.sorted { $0.id.uuidString < $1.id.uuidString }
            XCTAssertEqual(shown, saved, "seed \(seed)")
        }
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
    @MainActor
    func testTenMinutesOfFingerWritingBesideAPalmLosesNothing() async {
        let page = PageOfNotes()
        let hand = Hand(on: page)
        var expected: [[Int64]] = []
        for number in 0..<1500 {
            let time = Double(number) * 0.4
            let palm = 100_000 + number / 10
            if number % 10 == 0 {
                hand.land(palm, 300, 500, at: time)
            }
            // Long, short and very short ones.
            let length = [100.0, 30.0, 12.0][number % 3]
            expected.append(hand.draw(number, y: 50, at: time + 0.05, length: length))
            hand.move(palm, 300 + Double(number % 10) * 6, 500, at: time + 0.3)
            if number % 10 == 9 {
                hand.lift(palm)
            }
            hand.sender.perform(hand.touches.tick(at: time + 0.3))
            await Task.yield()
        }
        await hand.rest(until: 1000)
        assertInk(page, hand, expected)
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
