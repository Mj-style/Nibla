import Foundation

/// Runs work that waits for the disk away from the main thread, so the pen never stutters.
/// Use it for every `Library` call except `change`, `trouble` and `takeRejected`.
public func offMain<T: Sendable>(_ work: @escaping @Sendable () throws -> T) async throws -> T {
    // Not a plain Task: Swift's own threads are few, and waiting on the disk would block one.
    try await withCheckedThrowingContinuation { done in
        DispatchQueue.global(qos: .userInitiated).async { done.resume(with: Result(catching: work)) }
    }
}
