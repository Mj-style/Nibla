import Foundation
import XCTest

@testable import NiblaMath

/// Math that doesn't end. These run last, because the loop without an end keeps its thread busy
/// until the tests are over. The other tests use loops that do end, but too late.
final class StuckTests: XCTestCase {
    @MainActor
    func testZLoopWithoutAnEndGivesAnErrorInSixSecondsAndTheNextCallWorks() async throws {
        // The real calculator, with one extra question that never ends.
        let ask = """
            () => (text) => {
              if (text === 'loop') { for (;;) {} }
              return JSON.stringify(NiblaCalculator.calculate(JSON.parse(text)));
            }
            """
        let engine = MathEngine(.reading(calculatorFile, ask: ask))
        let question = #"{"lines":["2+3"],"asked":"simplify"}"#
        let before = try await engine.answer([question])

        // Counts on the main thread meanwhile, which is where the pen is.
        let counter = Task { @MainActor in
            var longest = Duration.zero
            while !Task.isCancelled {
                let start = ContinuousClock.now
                try? await Task.sleep(for: .milliseconds(20))
                longest = max(longest, ContinuousClock.now - start)
            }
            return longest
        }
        let start = ContinuousClock.now
        await assertThrows(.tookTooLong) {
            try await engine.answer(["loop"])
        }
        let took = ContinuousClock.now - start
        XCTAssertLessThan(took, .seconds(6))
        // The math stops itself after 5 seconds, so the watchdog must leave it that long.
        XCTAssertGreaterThan(took, .seconds(5))
        counter.cancel()
        let longest = await counter.value
        XCTAssertLessThan(longest, .seconds(1), "the main thread was held up")

        let restart = ContinuousClock.now
        let after = try await engine.answer([question])
        XCTAssertEqual(after, before)
        print("NIBLA stopped waiting after \(took), next answer \(ContinuousClock.now - restart) later, main thread at most \(longest)")
    }

    func testAnAnswerThatComesTooLateIsNeverGivenToTheNextCall() async throws {
        let engine = badEngine(timeLimit: .seconds(1))
        _ = try await engine.answer(["count"])
        // This one would say "busy 2", half a second after the engine gives up on it.
        await assertThrows(.tookTooLong) {
            try await engine.answer(["busy", "1500"])
        }
        // That is in the middle of this call, which is the first one in a new context.
        let answer = try await engine.answer(["busy", "800"])
        XCTAssertEqual(answer, "busy 1")
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "2")
    }

    func testCallsThatWaitedBehindAStuckOneStillGetAnswers() async throws {
        let engine = badEngine()
        let stuck = Task {
            try await engine.answer(["busy", "1500"])
        }
        try await Task.sleep(for: .milliseconds(100))
        let next = Task {
            try await engine.answer(["count"])
        }
        await assertThrows(.tookTooLong) {
            try await stuck.value
        }
        let count = try await next.value
        XCTAssertEqual(count, "1")
    }

    func testACancelledCallThatThenGetsStuckIsStillGivenUpOn() async throws {
        let engine = badEngine(timeLimit: .seconds(1))
        _ = try await engine.answer(["count"])
        let cancelled = Task {
            try await engine.answer(["busy", "4000"])
        }
        try await Task.sleep(for: .milliseconds(200))
        cancelled.cancel()
        do {
            _ = try await cancelled.value
            XCTFail("It answered")
        } catch {
            XCTAssertTrue(error is CancellationError, "\(error)")
        }
        // This one gets a new context once the engine gives up, and doesn't wait for the script.
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "1")
        // The cancelled call counts as stuck, so one more turns the math off.
        await assertThrows(.tookTooLong) {
            try await engine.answer(["busy", "4000"])
        }
        await assertThrows(.turnedOff) {
            try await engine.answer(["count"])
        }
        // Both scripts end, so that they don't slow the tests that follow.
        try await Task.sleep(for: .seconds(5))
    }

    func testTwoStuckCallsTurnTheMathOffUntilOneEnds() async throws {
        let engine = badEngine()
        for _ in 0..<2 {
            await assertThrows(.tookTooLong) {
                try await engine.answer(["busy", "4000"])
            }
        }
        let start = ContinuousClock.now
        await assertThrows(.turnedOff) {
            try await engine.answer(["count"])
        }
        XCTAssertLessThan(ContinuousClock.now - start, .milliseconds(500))
        try await Task.sleep(for: .seconds(5))
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "1")
    }

    func testAScriptThatNeverFinishesLoadingIsAnError() async throws {
        let slow = "const end = Date.now() + 2000; while (Date.now() < end) {}"
        let engine = MathEngine(MathScript(code: { slow }, ask: "() => () => 'late'"), timeLimit: .milliseconds(500))
        await assertThrows(.tookTooLong) {
            try await engine.answer([])
        }
    }
}
