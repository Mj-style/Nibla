import Foundation

/// Why there is no answer. The words never hold anything from the JavaScript inside.
public enum MathError: Error, Equatable, Sendable, CaseIterable {
    /// The math went on for too long, and nobody waits for it any more. The next question works,
    /// unless this was the second one that is still running: then the math is `turnedOff`.
    case tookTooLong
    /// Too many questions never ended, and they are still using the iPad's processor.
    /// The math stays off until one of them ends, or until the app starts again. Every question that
    /// was waiting fails with this too, and isn't asked again, so the app must ask it again.
    case turnedOff
    /// The math file is missing or broken.
    case notLoaded
    /// The math broke on this question. The next question works.
    case failed
}

extension MathError: LocalizedError, CustomStringConvertible, CustomDebugStringConvertible {
    public var description: String {
        switch self {
        case .tookTooLong:
            "This took too long to work out."
        case .turnedOff:
            "The math is off until an earlier calculation ends, or the app starts again."
        case .notLoaded:
            "The math couldn't start."
        case .failed:
            "This couldn't be worked out."
        }
    }

    public var debugDescription: String { description }
    public var errorDescription: String? { description }
}
