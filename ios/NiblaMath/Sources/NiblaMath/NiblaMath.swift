import Foundation

/// The step checker. Give it `nibla-checker.js`. Make one and keep it.
///
/// Steps, pages and answers are JSON texts in the shared format, as math/README.md describes.
/// Each method throws a `MathError`, or a `CancellationError` if the task that asked was cancelled.
///
/// When the math turns off, every question that waits fails with `turnedOff` and is forgotten. The
/// app must ask those again later, or their lines get no mark.
public struct StepChecker: Sendable {
    let engine: MathEngine

    public init(script: URL) {
        engine = MathEngine(.reading(script, ask: MathScript.askChecker))
    }

    init(engine: MathEngine) {
        self.engine = engine
    }

    /// Checks one step.
    public func check(step: String) async throws -> String {
        try await engine.answer(["step", step])
    }

    /// Checks one line of a page against the lines it follows.
    public func check(line: String, ofPage page: String) async throws -> String {
        try await engine.answer(["line", page, line])
    }

    /// Loads the math before the first question, so that question doesn't have to wait.
    public func prepare() async {
        await engine.prepare()
    }

    /// Forgets the loaded math, at once or, if it is busy, after the question it is working on.
    /// Call this when iPadOS warns about memory. The next question loads it again.
    public func releaseMemory() async {
        await engine.releaseMemory()
    }
}

/// The calculator. Give it `nibla-calculator.js`. Make one and keep it.
///
/// It is apart from the checker, so a long calculation never holds up a mark.
/// `answer` throws a `MathError`, or a `CancellationError` if the task that asked was cancelled.
///
/// When the math turns off, every question that waits fails with `turnedOff` and is forgotten, so
/// the app must ask again.
public struct Calculator: Sendable {
    let engine: MathEngine

    public init(script: URL) {
        engine = MathEngine(.reading(script, ask: MathScript.askCalculator))
    }

    /// Answers one request. Both texts are JSON, as math/README.md describes.
    public func answer(_ request: String) async throws -> String {
        try await engine.answer([request])
    }

    /// Loads the math before the first question, so that question doesn't have to wait.
    public func prepare() async {
        await engine.prepare()
    }

    /// Forgets the loaded math, at once or, if it is busy, after the question it is working on.
    /// Call this when iPadOS warns about memory. The next question loads it again.
    public func releaseMemory() async {
        await engine.releaseMemory()
    }
}
