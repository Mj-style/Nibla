import Foundation
import JavaScriptCore
import Synchronization
import os

private let log = Logger(subsystem: "Nibla", category: "math")

/// One thread with one JavaScript context, which nothing else ever touches.
///
/// Letting go of this object ends the thread as soon as its script returns. A script that never
/// returns keeps its thread, because Apple has no public call that stops one. The time limit that
/// WebKit has, JSContextGroupSetExecutionTimeLimit, is in a private header, so the App Store
/// doesn't allow it.
final class MathThread: Sendable {
    enum Report: Sendable {
        case loaded
        case notLoaded
        case answered(String)
        case failed
    }

    private let orders = Orders()

    /// Starts the thread and loads the script. `report` is called once for that, and once for each
    /// question, always on the new thread.
    init(_ script: MathScript, report: @escaping @Sendable (Report) -> Void) {
        let orders = orders
        let thread = Thread {
            Self.work(script, orders, report)
        }
        thread.name = "Nibla math"
        thread.qualityOfService = .userInitiated
        // Math inside math needs room. A thread normally gets only half a megabyte, and Node gives
        // its scripts about one. JavaScriptCore uses at most 5.
        thread.stackSize = 8 * 1024 * 1024
        thread.start()
    }

    deinit {
        orders.add(.stop)
    }

    /// Asks one question. Wait for its report before you ask the next.
    func ask(_ words: [String]) {
        orders.add(.ask(words))
    }

    private static func work(_ script: MathScript, _ orders: Orders, _ report: @Sendable (Report) -> Void) {
        guard let context = JSContext(virtualMachine: JSVirtualMachine()) else {
            report(.notLoaded)
            return
        }
        let loaded = autoreleasepool {
            load(script, in: context)
        }
        guard let ask = loaded else {
            report(.notLoaded)
            return
        }
        report(.loaded)

        while true {
            let order = orders.next {
                // Nothing to do for a while, so this is a good time to give memory back.
                // JavaScriptCore would do it with a timer, but this thread runs no timers.
                JSGarbageCollect(context.jsGlobalContextRef)
            }
            switch order {
            case .ask(let words):
                let answer = autoreleasepool {
                    answer(words, with: ask, in: context)
                }
                report(answer)
            case .stop:
                return
            }
        }
    }

    /// Runs the script, and gives the function that answers questions.
    private static func load(_ script: MathScript, in context: JSContext) -> JSValue? {
        let code: String
        do {
            code = try script.code()
        } catch {
            log.error("The math file can't be read: \(error)")
            return nil
        }
        context.evaluateScript(code)
        if hasFailed(context) {
            return nil
        }
        let make = context.evaluateScript("(\(script.ask))")
        if hasFailed(context) {
            return nil
        }
        let makeID = script.newId
        let newId: @convention(block) () -> String = {
            makeID()
        }
        let onError: @convention(block) (String) -> Void = { text in
            log.error("The step checker has a bug: \(text)")
        }
        let ask = make?.call(withArguments: [newId, onError])
        if hasFailed(context) {
            return nil
        }
        guard let ask, ask.isObject else {
            return nil
        }
        return ask
    }

    private static func answer(_ words: [String], with ask: JSValue, in context: JSContext) -> Report {
        let answer = ask.call(withArguments: words)
        if hasFailed(context) {
            return .failed
        }
        guard let answer, answer.isString, let text = answer.toString() else {
            return .failed
        }
        return .answered(text)
    }

    /// Whether the last script threw an error. It also forgets that error, so the next call starts clean.
    private static func hasFailed(_ context: JSContext) -> Bool {
        guard let error = context.exception else {
            return false
        }
        context.exception = nil
        // iPadOS hides the text in its log unless a developer is watching, because it can hold
        // what the writer wrote. It never leaves this file any other way.
        log.error("JavaScript error: \(error.toString() ?? "unknown")")
        return true
    }
}

/// Hands orders to the thread, which sleeps while there are none.
private final class Orders: Sendable {
    enum Order: Sendable {
        case ask([String])
        case stop
    }

    private let waiting = Mutex<[Order]>([])
    private let bell = DispatchSemaphore(value: 0)

    func add(_ order: Order) {
        waiting.withLock { $0.append(order) }
        bell.signal()
    }

    /// Waits for the next order. Calls `whenIdle` once if it takes more than two seconds to come.
    func next(whenIdle: () -> Void) -> Order {
        if bell.wait(timeout: .now() + 2) == .timedOut {
            whenIdle()
            bell.wait()
        }
        return waiting.withLock { $0.removeFirst() }
    }
}
