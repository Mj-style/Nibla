import Foundation

/// Does the steps of `PenTouches` for the page, one after another. It prepares strokes away
/// from the main thread, because five minutes of ink would hold up the pen for a moment.
@MainActor
public final class InkSender {
    private let page: any InkTarget
    /// The first one may be on its way. It stays here until it is done.
    private var steps: [InkStep] = []
    private var working: Task<Void, Never>?
    /// Goes up when `sendNow` overtakes the step that is on its way.
    private var round = 0
    /// Called when a step is done, because what to draw may have changed.
    public var onProgress: () -> Void = {}

    public init(page: any InkTarget) {
        self.page = page
    }

    public var isIdle: Bool { steps.isEmpty }

    /// Finished strokes that aren't on the page yet. Draw them, or they would blink.
    public var unfinished: [LiveInk] {
        var ink: [LiveInk] = []
        for step in steps {
            if case .finish(let stroke) = step {
                ink.append(LiveInk(stroke: stroke))
            }
        }
        return ink
    }

    public func perform(_ new: [InkStep]) {
        steps += new
        if working == nil, !steps.isEmpty {
            working = Task { await work() }
        }
    }

    /// Does everything that is waiting before it returns, on the main thread. For when iPadOS
    /// is about to pause the app, which matters more than a short delay.
    public func sendNow() {
        round += 1
        let all = steps
        steps = []
        for step in all {
            carryOut(step, with: Result { try step.unsent?.change() })
        }
        onProgress()
    }

    /// Waits until every step is done.
    public func finished() async {
        while let working {
            await working.value
        }
    }

    private func work() async {
        while let step = steps.first {
            let round = self.round
            var change: Result<Change?, any Error> = .success(nil)
            if let unsent = step.unsent {
                do {
                    change = .success(try await offMain { try unsent.change() })
                } catch {
                    change = .failure(error)
                }
            }
            // `sendNow` may have done this step in the meantime.
            if round == self.round {
                steps.removeFirst()
                carryOut(step, with: change)
                onProgress()
            }
        }
        // Nothing waits between the last check above and here, so no step is missed.
        working = nil
    }

    private func carryOut(_ step: InkStep, with result: Result<Change?, any Error>) {
        let change: Change?
        switch result {
        case .success(let made):
            change = made
        case .failure(let error):
            page.refused(error)
            return
        }
        switch step {
        case .save:
            page.send(change)
        case .finish(let stroke):
            page.finish(stroke)
        case .takeBack(let removal):
            page.send(removal)
        case .correct(let unsent, let was):
            // The writer may have erased or changed it since. Then the correction is too late.
            if page.strokes.last(where: { $0.id == was.id }) == was {
                page.send(change)
                page.finish(unsent.stroke)
            }
        }
    }
}

extension InkStep {
    /// The stroke to prepare for the core, if this step has one.
    fileprivate var unsent: UnsentStroke? {
        switch self {
        case .save(let unsent), .correct(let unsent, _):
            return unsent
        case .finish, .takeBack:
            return nil
        }
    }
}
