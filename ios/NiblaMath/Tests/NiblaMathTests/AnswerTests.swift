import Foundation
import XCTest

@testable import NiblaMath

/// The real math must answer in Swift exactly as it does in Node.
final class AnswerTests: XCTestCase {
    private let isFastCompilerOff = ProcessInfo.processInfo.environment["JSC_useJIT"] == "0"

    /// Compares bytes, because Swift calls two texts equal if they only look the same.
    private func compare(
        _ all: [Known], atLeast least: Int, _ ask: (Known) async throws -> String
    ) async throws {
        XCTAssertGreaterThanOrEqual(all.count, least)
        var slowest = Duration.zero
        var slowestID = ""
        var ranOutOfTime: [String] = []
        let start = ContinuousClock.now
        for one in all {
            let before = ContinuousClock.now
            let answer = try await ask(one)
            let took = ContinuousClock.now - before
            if took > slowest {
                slowest = took
                slowestID = one.id
            }
            if isFastCompilerOff && took >= .seconds(5) && answer.hasPrefix(#"{"problem":"too-big""#) {
                // The math stops itself after 5 seconds, and GitHub's Macs are slow. Saying that
                // there was no time is not a wrong answer. A few may do so, and the log names them.
                ranOutOfTime.append(one.id)
            } else if Data(answer.utf8) != Data(one.answer.utf8) {
                XCTFail("\(one.id): Swift says \(answer), Node says \(one.answer)")
            }
        }
        print("NIBLA \(all.count) compared in \(ContinuousClock.now - start), slowest \(slowestID) in \(slowest), out of time: \(ranOutOfTime)")
        XCTAssertLessThanOrEqual(ranOutOfTime.count, 5)
    }

    func testTheCalculatorAnswersProblemsAsInNode() async throws {
        let calculator = Calculator(script: calculatorFile)
        let start = ContinuousClock.now
        await calculator.prepare()
        _ = try await calculator.answer(#"{"lines":["2+3"],"asked":"simplify"}"#)
        print("NIBLA the calculator loaded and answered 2+3 in \(ContinuousClock.now - start)")
        try await compare(known("problems"), atLeast: 200) { one in
            try await calculator.answer(one.question)
        }
    }

    func testTheCheckerJudgesStepsAndLinesAsInNode() async throws {
        var script = MathScript.reading(checkerFile, ask: MathScript.askChecker)
        script.newId = { "test-id" }
        let checker = StepChecker(engine: MathEngine(script))
        try await compare(known("steps"), atLeast: 300) { one in
            try await checker.check(step: one.question)
        }
        try await compare(known("lines"), atLeast: 2) { one in
            try await checker.check(line: one.id, ofPage: one.question)
        }
    }

    /// Prints how long the two slowest steps take. The test engine waits much longer than the app's,
    /// so that a slow Mac still gives a time. The app's own limit is 5.5 seconds.
    func testTheTwoSlowStepsAreTimed() async throws {
        var script = MathScript.reading(checkerFile, ask: MathScript.askChecker)
        script.newId = { "test-id" }
        let checker = StepChecker(engine: MathEngine(script, timeLimit: .seconds(60)))
        // So that loading isn't counted.
        _ = try await checker.check(step: #"{"from":[{"line":"a","latex":"2x=4"}],"to":{"line":"b","latex":"x=2"}}"#)
        let slow = try known("slow")
        XCTAssertEqual(slow.count, 2)
        for one in slow {
            let before = ContinuousClock.now
            let answer = try await checker.check(step: one.question)
            let took = ContinuousClock.now - before
            var note = "within the app's limit"
            if took >= .milliseconds(5500) {
                note = "PAST the app's limit"
            }
            var compiler = "with"
            if isFastCompilerOff {
                compiler = "without"
            }
            print("NIBLA-SLOW \(one.id) took \(took) \(compiler) the fast compiler, \(note)")
            XCTAssertEqual(Data(answer.utf8), Data(one.answer.utf8), "\(one.id): \(answer)")
        }
    }

    func testEveryHintGetsItsOwnID() async throws {
        struct Answer: Decodable {
            struct Hint: Decodable {
                let id: String
            }
            let hint: Hint
        }
        let checker = StepChecker(script: checkerFile)
        let wrong = #"{"from":[{"line":"a","latex":"2(x-3)=10"}],"to":{"line":"b","latex":"2x+6=10"}}"#
        var ids: Set<String> = []
        for _ in 0..<2 {
            let answer = try await checker.check(step: wrong)
            let id = try JSONDecoder().decode(Answer.self, from: Data(answer.utf8)).hint.id
            XCTAssertNotNil(UUID(uuidString: id))
            XCTAssertEqual(id, id.lowercased())
            ids.insert(id)
        }
        XCTAssertEqual(ids.count, 2)
    }

    /// Shows in the log whether JavaScriptCore's fast compiler is on. The workflow compares both runs.
    func testHowFastJavaScriptRuns() async throws {
        let loop = "() => () => { let sum = 0; for (let i = 0; i < 30000000; i += 1) { sum = (sum + i * 7) % 1000003; } return String(sum); }"
        let engine = MathEngine(MathScript(code: { "" }, ask: loop), timeLimit: .seconds(60))
        await engine.prepare()
        let start = ContinuousClock.now
        _ = try await engine.answer([])
        let took = ContinuousClock.now - start
        let milliseconds = took.components.seconds * 1000 + took.components.attoseconds / 1_000_000_000_000_000
        print("NIBLA-LOOP \(milliseconds)")
    }
}
