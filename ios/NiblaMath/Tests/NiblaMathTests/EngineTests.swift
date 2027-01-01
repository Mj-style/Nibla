import Foundation
import XCTest

@testable import NiblaMath

/// What happens around the math: many calls, broken ones, a paused app and little memory.
final class EngineTests: XCTestCase {
    func testAHundredQuickCallsAllGetTheirOwnAnswer() async throws {
        let calculator = Calculator(script: calculatorFile)
        try await withThrowingTaskGroup(of: (Int, String).self) { group in
            for number in 0..<100 {
                group.addTask {
                    (number, try await calculator.answer(#"{"lines":["\#(number)+1000"],"asked":"simplify"}"#))
                }
            }
            var answered = 0
            for try await (number, answer) in group {
                XCTAssertTrue(answer.contains(#""latex":"=\#(number + 1000)""#), answer)
                answered += 1
            }
            XCTAssertEqual(answered, 100)
        }
    }

    func testCallsAtTheSameTimeRunOneByOneInOneContext() async throws {
        let engine = badEngine()
        var counts: Set<String> = []
        try await withThrowingTaskGroup(of: String.self) { group in
            for _ in 0..<100 {
                group.addTask {
                    try await engine.answer(["count"])
                }
            }
            for try await count in group {
                counts.insert(count)
            }
        }
        var expected: Set<String> = []
        for number in 1...100 {
            expected.insert(String(number))
        }
        XCTAssertEqual(counts, expected)
    }

    func testErrorsNeverShowJavaScript() async throws {
        let engine = badEngine()
        for job in ["break", "nothing", "no such job", "hugeText"] {
            do {
                let answer = try await engine.answer([job])
                XCTFail("\(job) answered \(answer.prefix(100))")
            } catch {
                XCTAssertEqual(error as? MathError, .failed, job)
                for text in ["\(error)", String(reflecting: error), error.localizedDescription] {
                    XCTAssertEqual(text, "This couldn't be worked out.")
                }
            }
        }
        // They all broke in the same context, and it still works.
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "5")
        for error in MathError.allCases {
            XCTAssertFalse(error.description.isEmpty)
            XCTAssertEqual(error.localizedDescription, error.description)
        }
    }

    func testAQuestionThatIsNotJSONFails() async throws {
        let checker = StepChecker(script: checkerFile)
        await assertThrows(.failed) {
            try await checker.check(step: "{")
        }
        let calculator = Calculator(script: calculatorFile)
        await assertThrows(.failed) {
            try await calculator.answer("null")
        }
        let answer = try await calculator.answer(#"{"lines":["2+3"],"asked":"simplify"}"#)
        XCTAssertTrue(answer.contains("=5"), answer)
    }

    func testCallsInsideEachOtherForEverFailAndTheNextCallWorks() async throws {
        let engine = badEngine(timeLimit: .seconds(5))
        await assertThrows(.failed) {
            try await engine.answer(["deep"])
        }
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "2")
    }

    func testAMissingOrBrokenFileIsAnError() async throws {
        let missing = Calculator(script: URL(fileURLWithPath: "/no/such/file.js"))
        await assertThrows(.notLoaded) {
            try await missing.answer("{}")
        }
        // It says so again, and doesn't hang.
        await assertThrows(.notLoaded) {
            try await missing.answer("{}")
        }
        for (code, ask) in [("not javascript", askBadJobs), ("", "not a function"), ("", "() => 5")] {
            let engine = MathEngine(MathScript(code: { code }, ask: ask))
            await assertThrows(.notLoaded) {
                try await engine.answer(["count"])
            }
        }
    }

    func testAnAppThatWasPausedAsksAgainAndDoesNotGiveUp() async throws {
        let clock = JumpingClock()
        let engine = badEngine(timeLimit: .seconds(2), now: { clock.now() })
        await engine.prepare()
        _ = try await engine.answer(["count"])
        let call = Task {
            try await engine.answer(["busy", "800"])
        }
        try await Task.sleep(for: .milliseconds(300))
        // As if the app spent an hour in the background.
        clock.jump(.seconds(3600))
        // The math has its own time limit, which the pause may have used up. So the engine asks a
        // second time, and that answer is the one it gives: the third call in this context.
        let answer = try await call.value
        XCTAssertEqual(answer, "busy 3")
    }

    func testAPauseDuringTheSecondTryAsksAThirdTime() async throws {
        let clock = JumpingClock()
        let engine = badEngine(timeLimit: .seconds(3), now: { clock.now() })
        await engine.prepare()
        _ = try await engine.answer(["count"])
        let call = Task {
            try await engine.answer(["busy", "1500"])
        }
        // Once in the first try, and once in the second, which starts after 1.5 seconds.
        try await Task.sleep(for: .milliseconds(500))
        clock.jump(.seconds(3600))
        try await Task.sleep(for: .milliseconds(1700))
        clock.jump(.seconds(3600))
        // The second answer may only say that time ran out too, so it isn't given.
        let answer = try await call.value
        XCTAssertEqual(answer, "busy 4")
    }

    func testRepeatedLargeCallsDoNotFillTheMemory() async throws {
        let engine = badEngine(timeLimit: .seconds(30))
        _ = try await engine.answer(["garbage"])
        let before = memoryInUse()
        for _ in 0..<20 {
            _ = try await engine.answer(["garbage"])
        }
        let after = memoryInUse()
        print("NIBLA memory \(before / 1_000_000) MB, after 20 large calls \(after / 1_000_000) MB")
        // Each call makes about 30 MB, so keeping them all would take 600 MB.
        XCTAssertLessThan(after, before + 250_000_000)
    }

    func testReleasingMemoryForgetsTheContextAndTheNextCallWorks() async throws {
        let engine = badEngine()
        for expected in ["1", "2"] {
            let count = try await engine.answer(["count"])
            XCTAssertEqual(count, expected)
        }
        await engine.releaseMemory()
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "1")
    }

    func testReleasingMemoryDuringACallLosesNothing() async throws {
        let engine = badEngine(timeLimit: .seconds(5))
        let call = Task {
            try await engine.answer(["busy", "400"])
        }
        try await Task.sleep(for: .milliseconds(200))
        await engine.releaseMemory()
        let answer = try await call.value
        XCTAssertEqual(answer, "busy 1")
        // The warning wasn't forgotten: the context went after the call, so this one is new.
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "1")
    }

    func testACancelledCallThatWaitsNeverRuns() async throws {
        let engine = badEngine(timeLimit: .seconds(5))
        let first = Task {
            try await engine.answer(["busy", "600"])
        }
        try await Task.sleep(for: .milliseconds(200))
        let second = Task {
            try await engine.answer(["count"])
        }
        try await Task.sleep(for: .milliseconds(100))
        second.cancel()
        do {
            _ = try await second.value
            XCTFail("It answered")
        } catch {
            XCTAssertTrue(error is CancellationError, "\(error)")
        }
        _ = try await first.value
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "2")
    }

    func testACancelledCallThatRunsEndsAtOnce() async throws {
        let engine = badEngine(timeLimit: .seconds(10))
        await engine.prepare()
        let start = ContinuousClock.now
        let call = Task {
            try await engine.answer(["busy", "3000"])
        }
        try await Task.sleep(for: .milliseconds(200))
        call.cancel()
        do {
            _ = try await call.value
            XCTFail("It answered")
        } catch {
            XCTAssertTrue(error is CancellationError, "\(error)")
        }
        XCTAssertLessThan(ContinuousClock.now - start, .milliseconds(2500))
        // The next one waits for the script to end, and gets its own answer.
        let count = try await engine.answer(["count"])
        XCTAssertEqual(count, "2")
    }
}
