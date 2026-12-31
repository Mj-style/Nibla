import Foundation

/// Not built yet. The tests come first.
actor MathEngine {
    init(
        _ script: MathScript, timeLimit: Duration = .milliseconds(5500), mostStuck: Int = 2,
        now: @escaping @Sendable () -> ContinuousClock.Instant = { ContinuousClock.now }
    ) {}

    func answer(_ words: [String]) async throws -> String {
        throw MathError.notLoaded
    }

    func prepare() {}

    func releaseMemory() {}
}
