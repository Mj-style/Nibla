import Foundation
import Synchronization
import XCTest

@testable import NiblaMath

private let project = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../..").standardized
let checkerFile = project.appendingPathComponent("math/dist/nibla-checker.js")
let calculatorFile = project.appendingPathComponent("math/dist/nibla-calculator.js")

/// A question, and what Node answered.
struct Known: Decodable {
    let id: String
    let question: String
    let answer: String
}

/// The answers that make-answers.mjs wrote down.
func known(_ name: String) throws -> [Known] {
    let file = project.appendingPathComponent("ios/NiblaMath/Tests/Built/\(name).json")
    return try JSONDecoder().decode([Known].self, from: Data(contentsOf: file))
}

/// Small jobs that go wrong on purpose. `count` shows how many calls this context has had.
let badJobs = """
    let count = 0;
    const busy = (milliseconds) => {
      const end = Date.now() + milliseconds;
      while (Date.now() < end) {}
    };
    const jobs = {
      count: () => String(count),
      busy: (milliseconds) => { busy(Number(milliseconds)); return `busy ${count}`; },
      break: () => { throw new Error('secretName is not a function at nibla-calculator.js:12'); },
      nothing: () => undefined,
      hugeText: () => { let text = 'ab'; for (;;) { text += text; } },
      garbage: () => { let all = []; (globalThis.kept ??= []).push(all); for (let i = 0; i < 1000000; i += 1) { all.push([i]); } return String(all.length); },
      deep: () => { const down = () => down() + 1; return String(down()); },
    };
    """
let askBadJobs = "() => (job, value) => { count += 1; return jobs[job](value); }"

func badEngine(timeLimit: Duration = .milliseconds(500), now: @escaping @Sendable () -> ContinuousClock.Instant = { ContinuousClock.now }) -> MathEngine {
    MathEngine(MathScript(code: { badJobs }, ask: askBadJobs), timeLimit: timeLimit, now: now)
}

/// A clock that can jump ahead, as the real one seems to when iPadOS has paused the app.
final class JumpingClock: Sendable {
    private let ahead = Mutex(Duration.zero)

    func jump(_ duration: Duration) {
        ahead.withLock { $0 += duration }
    }

    func now() -> ContinuousClock.Instant {
        ContinuousClock.now + ahead.withLock { $0 }
    }
}

func assertThrows(
    _ expected: MathError, file: StaticString = #filePath, line: UInt = #line, _ work: @Sendable () async throws -> String
) async {
    do {
        let answer = try await work()
        XCTFail("It answered \(answer.prefix(100))", file: file, line: line)
    } catch {
        XCTAssertEqual(error as? MathError, expected, "\(error)", file: file, line: line)
    }
}

/// How much memory this process uses, in bytes. It is the number that iPadOS limits.
func memoryInUse() -> UInt64 {
    var info = task_vm_info_data_t()
    var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
    let result = withUnsafeMutablePointer(to: &info) { pointer in
        pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { numbers in
            task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), numbers, &count)
        }
    }
    precondition(result == KERN_SUCCESS)
    return info.phys_footprint
}
