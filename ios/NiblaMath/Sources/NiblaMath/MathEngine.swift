import Foundation

/// Asks the math one question at a time, away from the main thread, and stops waiting if an answer
/// takes too long.
///
/// **What happens to math that never ends:** nothing public can stop it. Its caller gets
/// `tookTooLong`, and a new thread with a new context answers the next question. The old thread
/// keeps running, and keeps one processor core and its memory, until its script returns or the app
/// closes. Its answer is thrown away. So that this can't add up, the engine turns itself off while
/// `mostStuck` threads are stuck.
actor MathEngine {
    private struct Call {
        let id: UUID
        let words: [String]
        /// Nil once the caller has been told something.
        var caller: CheckedContinuation<String, any Error>?
        var isSecondTry = false
    }

    /// What the thread is doing now.
    private struct Work {
        let id: Int
        /// Nil while the script loads.
        var call: Call?
        var spent = Duration.zero
        var lastLook: ContinuousClock.Instant
        var wasPaused = false
    }

    private let script: MathScript
    private let timeLimit: Duration
    private let mostStuck: Int
    private let now: @Sendable () -> ContinuousClock.Instant

    private var thread: MathThread?
    private var work: Work?
    private var lastWorkID = 0
    private var lastThreadID = 0
    private var waiting: [Call] = []
    /// How many threads were given up on and haven't ended.
    private var stuck = 0

    /// The math stops itself after 5 seconds and then says why, so the time limit is a little longer.
    /// It counts from when a question starts to run, not while it waits for others or for loading.
    /// `now` is only there for the tests.
    init(
        _ script: MathScript, timeLimit: Duration = .milliseconds(5500), mostStuck: Int = 2,
        now: @escaping @Sendable () -> ContinuousClock.Instant = { ContinuousClock.now }
    ) {
        self.script = script
        self.timeLimit = timeLimit
        self.mostStuck = mostStuck
        self.now = now
    }

    func answer(_ words: [String]) async throws -> String {
        let id = UUID()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { caller in
                waiting.append(Call(id: id, words: words, caller: caller))
                startNext()
            }
        } onCancel: {
            Task {
                await self.cancel(id)
            }
        }
    }

    /// Starts to load the script, if that hasn't happened yet.
    func prepare() {
        if thread == nil && stuck < mostStuck {
            startThread()
        }
    }

    /// Forgets the context, unless it is busy. The next question makes a new one.
    func releaseMemory() {
        if work == nil {
            thread = nil
        }
    }

    // MARK: - One thing at a time

    private func startNext() {
        if work != nil || waiting.isEmpty {
            return
        }
        if stuck >= mostStuck {
            failAllWaiting(.turnedOff)
            return
        }
        guard let thread else {
            startThread()
            return
        }
        let call = waiting.removeFirst()
        begin(call)
        thread.ask(call.words)
    }

    private func startThread() {
        lastThreadID += 1
        let id = lastThreadID
        begin(nil)
        thread = MathThread(script) { [weak self] report in
            // Reports come one at a time, because the next question waits for this one.
            Task { [weak self] in
                await self?.hear(report, from: id)
            }
        }
    }

    /// Notes what the thread is about to do, and starts to watch the time.
    private func begin(_ call: Call?) {
        lastWorkID += 1
        let id = lastWorkID
        work = Work(id: id, call: call, lastLook: now())
        Task.detached(priority: .userInitiated) { [weak self] in
            while await self?.isInTime(id) == true {
                try? await Task.sleep(for: .milliseconds(100), tolerance: .zero)
            }
        }
    }

    private func hear(_ report: MathThread.Report, from threadID: Int) {
        if threadID != lastThreadID || work == nil {
            // A thread that was given up on has ended after all.
            stuck -= 1
            startNext()
            return
        }
        lookAtTheTime()
        guard let done = work else {
            return
        }
        work = nil

        switch report {
        case .loaded:
            break
        case .notLoaded:
            // The next question tries again.
            thread = nil
            failAllWaiting(.notLoaded)
        case .failed:
            done.call?.caller?.resume(throwing: MathError.failed)
        case .answered(let text):
            finish(done, with: text)
        }
        startNext()
    }

    private func finish(_ done: Work, with text: String) {
        guard var call = done.call, let caller = call.caller else {
            return
        }
        if done.wasPaused && !call.isSecondTry {
            // The math has a clock of its own, which went on during the pause. So this answer may
            // only say that time ran out. The same question always has the same answer, so asking
            // twice is safe.
            call.isSecondTry = true
            waiting.insert(call, at: 0)
            return
        }
        caller.resume(returning: text)
    }

    private func failAllWaiting(_ error: MathError) {
        let calls = waiting
        waiting = []
        for call in calls {
            call.caller?.resume(throwing: error)
        }
    }

    private func cancel(_ id: UUID) {
        if work?.call?.id == id {
            // The script goes on, but nobody hears its answer.
            work?.call?.caller?.resume(throwing: CancellationError())
            work?.call?.caller = nil
            return
        }
        guard let place = waiting.firstIndex(where: { $0.id == id }) else {
            return
        }
        let call = waiting.remove(at: place)
        call.caller?.resume(throwing: CancellationError())
    }

    // MARK: - The watchdog

    /// Whether this piece of work is still going and has time left. Gives up on it if it doesn't.
    private func isInTime(_ id: Int) -> Bool {
        if work?.id != id {
            return false
        }
        lookAtTheTime()
        guard let work, work.spent >= timeLimit else {
            return true
        }
        giveUp(on: work)
        return false
    }

    /// Adds the time since the last look. A long gap means that iPadOS paused the whole app, the
    /// math included, so it doesn't count.
    private func lookAtTheTime() {
        guard let last = work?.lastLook else {
            return
        }
        let time = now()
        let gap = time - last
        work?.lastLook = time
        if gap > .seconds(1) {
            work?.wasPaused = true
        } else {
            work?.spent += gap
        }
    }

    private func giveUp(on late: Work) {
        stuck += 1
        thread = nil
        work = nil
        guard let call = late.call else {
            // It never loaded, and would do the same again.
            failAllWaiting(.tookTooLong)
            return
        }
        call.caller?.resume(throwing: MathError.tookTooLong)
        // Load the script again now, so that the next question doesn't have to wait for it.
        prepare()
        startNext()
    }
}
