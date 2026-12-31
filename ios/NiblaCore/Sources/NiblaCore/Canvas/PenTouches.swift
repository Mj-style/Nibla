import Foundation

/// One moment of a touch, as the device reports it.
public struct TouchReading {
    public var sample: PenSample
    /// Half the width of what touches the glass, in points of the screen.
    public var radius: Double
    /// Names this reading if the device will correct it later.
    public var estimate: Int?

    public init(_ sample: PenSample, radius: Double = 0, estimate: Int? = nil) {
        self.sample = sample
        self.radius = radius
        self.estimate = estimate
    }
}

/// How far one touch has come since the last report.
public struct TouchMove {
    public var id: Int
    public var readings: [TouchReading]
    /// Where the device guesses the touch goes next. Drawn, and never saved.
    public var predicted: [PenSample]

    public init(id: Int, readings: [TouchReading], predicted: [PenSample] = []) {
        self.id = id
        self.readings = readings
        self.predicted = predicted
    }
}

/// Ink that isn't on the page yet.
public struct LiveInk {
    public var stroke: Stroke
    /// Guesses, to draw after the stroke's own points.
    public var predicted: [PenSample] = []
}

/// Something to do for the page. `InkSender` does them, in order.
public enum InkStep {
    case save(UnsentStroke)
    /// The stroke is done, so show it as part of the page.
    case finish(Stroke)
    /// Late values for a finished stroke. `was` is how it was finished.
    case correct(UnsentStroke, was: Stroke)
    case takeBack(Change)
}

/// Decides which touches are writing and which are a resting palm, and records the ink.
///
/// It knows nothing about UIKit and has no clock: times come in with the touches, and all of
/// them use the same clock. So a test can replay ten minutes of writing in seconds.
///
/// **With a pencil** it is easy: the pencil writes, and from then on no finger does.
///
/// **With a finger** the palm looks the same as the finger, so this goes by what they do.
/// A touch that may be a palm is held back: its ink is off the page, but it is still recorded.
/// If it then writes, all of its ink comes back. If not, `isInk` decides when it lifts.
/// - A very broad touch may be a palm.
/// - So may one that stays in place while another one lands or moves.
/// - So may one that is still there when another one lifts, unless it wrote more itself.
/// - The more strokes others finish beside a touch, the farther it must go to come back.
/// - When it isn't clear, both are kept. Extra ink can be erased, but lost ink is gone.
///
/// These are guesses, so they can be wrong. A short finger stroke can still be lost if a
/// palm slides or lifts at the same moment, and a palm that slides far can leave a mark.
public struct PenTouches {
    /// Screen points for each point of the page. A hand doesn't grow when the page is zoomed.
    public var scale = 1.0
    /// Whether a finger may draw. False from the first touch of a pencil.
    public var fingersDraw = true

    // These distances are guesses until someone writes on a real iPad.
    /// A touch that stays within this many screen points hasn't moved.
    fileprivate static let still = 10.0
    /// A palm can slide a little. A touch that goes farther than this is surely ink.
    fileprivate static let sure = 40.0
    /// A touch this broad, in screen points, is a palm. A finger is about 10 to 25.
    fileprivate static let broad = 40.0
    /// A finger that stays in place for this many seconds is resting, and didn't mean a dot.
    private static let rest = 0.8
    /// How long finger ink waits for a pencil, which would show that it was a palm.
    private static let hold = 1.0
    /// How long to wait for late corrections, which normally take less than a tenth of this,
    /// and for the end of a pencil stroke after the next one has begun.
    private static let patience = 1.0

    private var down: [Touch] = []
    private var held: [Held] = []
    private var settling: [Settling] = []

    public init() {}

    /// True if nothing is being written or waited for.
    public var isIdle: Bool { down.isEmpty && held.isEmpty && settling.isEmpty }

    /// The ink to draw on top of the page, back to front.
    public var liveInk: [LiveInk] {
        var ink: [LiveInk] = []
        for one in held {
            ink.append(LiveInk(stroke: one.recorder.stroke))
        }
        for touch in down where touch.isDrawing {
            ink.append(LiveInk(stroke: touch.recorder.stroke, predicted: touch.predicted))
        }
        return ink
    }

    // MARK: What the touches do

    /// `start` is the time of day of the first reading.
    public mutating func began(
        _ id: Int, isPencil: Bool, readings: [TouchReading], start: Date, style: PenStyle
    ) -> [InkStep] {
        guard let first = readings.first else { return [] }
        var steps: [InkStep] = []
        // Its end never arrived. Keep what it wrote.
        if let index = find(id) {
            steps += end(index)
        }
        if isPencil {
            steps += makeWayForPencil(at: first.sample.time)
        } else if !fingersDraw {
            return steps
        }
        let recorder = StrokeRecorder(first.sample, start: start, color: style.color, width: style.width)
        var touch = Touch(id: id, isPencil: isPencil, first: first, recorder: recorder)
        for reading in readings.dropFirst() {
            touch.add(reading, scale: scale)
        }
        if !isPencil {
            if touch.palmSigns > 0 {
                touch.isDrawing = false
                down.append(touch)
                return steps
            }
            for index in down.indices {
                down[index].compareFromHere()
            }
            if down.contains(where: { $0.isDrawing && $0.farthest >= Self.still }) {
                touch.isDrawing = false
            } else {
                // What has been lying there without moving may be a palm.
                for index in down.indices where down[index].isDrawing {
                    steps += holdBack(index)
                }
            }
        }
        down.append(touch)
        return steps
    }

    /// Give it every touch that moved in one go, so that they are compared fairly.
    public mutating func moved(_ moves: [TouchMove]) -> [InkStep] {
        for move in moves {
            guard let index = find(move.id) else { continue }
            for reading in move.readings {
                down[index].add(reading, scale: scale)
            }
            // The pencil is somewhere else by now if its next stroke has begun.
            if down[index].replaced == nil {
                down[index].predicted = move.predicted
            }
        }
        return holdBackBroadTouches() + wakeTouchesThatWrite()
    }

    public mutating func ended(_ id: Int) -> [InkStep] {
        guard let index = find(id) else { return [] }
        return end(index)
    }

    /// iPadOS cancels a touch when a call or a system gesture interrupts it. What a pencil
    /// wrote until then was meant, so it stays. A finger may have been a palm or a swipe.
    public mutating func cancelled(_ id: Int) -> [InkStep] {
        guard let index = find(id) else { return [] }
        if down[index].isPencil {
            return end(index)
        } else {
            return drop(index)
        }
    }

    /// The device now knows better what it reported as `estimate`. `isFinal` is false if it
    /// will correct it once more.
    public mutating func corrected(_ estimate: Int, with sample: PenSample, isFinal: Bool) -> [InkStep] {
        for index in down.indices {
            if let point = down[index].awaited[estimate] {
                down[index].recorder.correct(point: point, with: sample)
                if isFinal {
                    down[index].awaited[estimate] = nil
                }
                return []
            }
        }
        for index in settling.indices {
            if let point = settling[index].awaited[estimate] {
                settling[index].recorder.correct(point: point, with: sample)
                if isFinal {
                    settling[index].awaited[estimate] = nil
                }
                if settling[index].awaited.isEmpty {
                    return settle(index)
                }
                return []
            }
        }
        return []
    }

    // MARK: What time does

    /// Finishes what has waited long enough. Call it about twice a second.
    public mutating func tick(at now: TimeInterval) -> [InkStep] {
        finishPencilStrokes(at: now) + finishWaitingInk(at: now)
    }

    private mutating func finishWaitingInk(at now: TimeInterval) -> [InkStep] {
        var steps: [InkStep] = []
        while let first = held.first, now - first.lifted >= Self.hold {
            steps.append(.finish(first.recorder.stroke))
            held.removeFirst()
        }
        while let first = settling.first, now - first.lifted >= Self.patience {
            steps += settle(0)
        }
        return steps
    }

    /// What was written since the last call, so that a crash can't lose much of a long stroke.
    public mutating func unsent() -> [InkStep] {
        var steps: [InkStep] = []
        for index in down.indices where down[index].isDrawing {
            if let unsent = down[index].recorder.unsent() {
                steps.append(.save(unsent))
            }
        }
        return steps
    }

    /// Hands over all the ink on the page, because the app may be paused now. Touches that
    /// are still down can go on, and so can a pencil stroke whose end hasn't arrived.
    public mutating func pause() -> [InkStep] {
        unsent() + finishWaitingInk(at: .infinity)
    }

    /// Ends every touch, because the page goes away.
    public mutating func stop() -> [InkStep] {
        var steps: [InkStep] = []
        while !down.isEmpty {
            steps += lift(0)
        }
        return steps + pause()
    }

    // MARK: Pencil strokes that overlap

    /// The touch with this number that hasn't ended. iPadOS may use a number again.
    private func find(_ id: Int) -> Int? {
        down.firstIndex { $0.id == id && !$0.hasEnded }
    }

    private mutating func end(_ index: Int) -> [InkStep] {
        if !down[index].isPencil {
            return lift(index)
        }
        down[index].hasEnded = true
        down[index].predicted = []
        let steps = finishPencilStrokes()
        // If it has to wait for the stroke before it, at least the core has it.
        return steps + unsent()
    }

    /// Finishes pencil strokes in the order they began. One that is still waiting for its
    /// last points keeps the later ones waiting too, but not for long.
    private mutating func finishPencilStrokes(at now: TimeInterval = -.infinity) -> [InkStep] {
        var steps: [InkStep] = []
        while let index = down.firstIndex(where: { $0.isPencil }) {
            var isDone = down[index].hasEnded
            if let replaced = down[index].replaced, now - max(replaced, down[index].latest) >= Self.patience {
                isDone = true
            }
            if !isDone {
                break
            }
            steps += lift(index)
        }
        return steps
    }

    // MARK: Palms

    private mutating func makeWayForPencil(at time: TimeInterval) -> [InkStep] {
        var steps: [InkStep] = []
        fingersDraw = false
        // Backwards, because removing one moves those after it.
        for index in down.indices.reversed() {
            if !down[index].isPencil {
                steps += drop(index)
            } else if down[index].replaced == nil {
                // There is one pencil, so this stroke is over. Its last points may still come.
                down[index].replaced = time
                down[index].predicted = []
            }
        }
        for one in held {
            if one.farthest >= Self.sure {
                steps.append(.finish(one.recorder.stroke))
            } else {
                steps += takeBack(one.recorder)
            }
        }
        held = []
        return steps
    }

    private mutating func holdBackBroadTouches() -> [InkStep] {
        var steps: [InkStep] = []
        for index in down.indices where down[index].isDrawing && down[index].palmSigns > 0 {
            steps += holdBack(index)
        }
        return steps
    }

    /// A touch that was held back is writing after all if it clearly moves more than the rest.
    private mutating func wakeTouchesThatWrite() -> [InkStep] {
        var steps: [InkStep] = []
        for index in down.indices where !down[index].isDrawing {
            let moved = down[index].moved
            let isOutdone = down.contains { $0.isDrawing && $0.moved * 2 >= moved }
            if !down[index].hasWritten || isOutdone {
                continue
            }
            for other in down.indices where down[other].isDrawing && down[other].farthest < Self.still {
                steps += holdBack(other)
            }
            down[index].isDrawing = true
            down[index].trust()
        }
        return steps
    }

    private mutating func lift(_ index: Int) -> [InkStep] {
        let meant = isInk(index)
        var touch = down.remove(at: index)
        if !meant {
            return takeBack(touch.recorder)
        }
        var steps: [InkStep] = []
        if let unsent = touch.recorder.unsent() {
            steps.append(.save(unsent))
        }
        if !touch.isPencil {
            held.append(Held(recorder: touch.recorder, farthest: touch.farthest, lifted: touch.latest))
            return steps + holdBackPalms(beside: touch)
        }
        steps.append(.finish(touch.recorder.stroke))
        if !touch.awaited.isEmpty {
            // From here on its last force corrections have as long as those of any stroke.
            var lifted = touch.latest
            if let replaced = touch.replaced {
                lifted = max(lifted, replaced)
            }
            settling.append(
                Settling(recorder: touch.recorder, was: touch.recorder.stroke, awaited: touch.awaited, lifted: lifted))
        }
        return steps
    }

    private func isInk(_ index: Int) -> Bool {
        let touch = down[index]
        if touch.isPencil {
            return true
        }
        if touch.farthest < Self.still, touch.latest - touch.landed >= Self.rest {
            return false
        }
        if touch.isDrawing {
            return true
        }
        if touch.isDoubted, !touch.hasWritten {
            return false
        }
        // It was held back. It is ink unless another touch was clearly the one writing.
        return !down.contains { $0.isDrawing && $0.moved >= max(Self.still, touch.moved * 2) }
    }

    /// A finger lifts between strokes and a palm stays, so what is left lying may be a palm.
    /// But the touch that lifted may have been the palm, so the others are still recorded.
    private mutating func holdBackPalms(beside lifted: Touch) -> [InkStep] {
        var steps: [InkStep] = []
        for index in down.indices {
            let other = down[index]
            // A palm creeps along, so one that is known already is judged by this stroke only.
            var size = other.farthest
            if other.palmSigns > 0 {
                size = other.moved
            }
            let mayBePalm: Bool
            if size < Self.still {
                mayBePalm = lifted.moved >= Self.still || lifted.latest - other.landed >= Self.rest
            } else if other.isDrawing {
                // Its ink is on the page, so it takes a clear stroke to doubt it.
                mayBePalm = size < Self.sure && lifted.moved >= max(Self.sure, size * 2)
            } else {
                mayBePalm = (size < Self.sure || other.palmSigns > 0) && lifted.moved >= size * 2
            }
            if !mayBePalm {
                continue
            }
            if other.isDrawing {
                steps += holdBack(index)
            }
            if other.landed > lifted.landed, other.farthest < Self.still, other.palmSigns == 0 {
                down[index].mayBeNext = true
            } else {
                down[index].addPalmSign()
            }
        }
        return steps
    }

    // MARK: Small parts

    /// Stops drawing a touch and takes its ink back, but goes on recording it.
    private mutating func holdBack(_ index: Int) -> [InkStep] {
        let steps = takeBack(down[index].recorder)
        down[index].recorder.startOver()
        down[index].isDrawing = false
        return steps
    }

    /// Forgets a touch and its ink, and its later moves are ignored. Only for a finger that
    /// iPadOS cancelled, or that a pencil showed to be a palm.
    private mutating func drop(_ index: Int) -> [InkStep] {
        takeBack(down.remove(at: index).recorder)
    }

    private func takeBack(_ recorder: StrokeRecorder) -> [InkStep] {
        if let change = recorder.cancelled() {
            return [.takeBack(change)]
        } else {
            return []
        }
    }

    private mutating func settle(_ index: Int) -> [InkStep] {
        var done = settling.remove(at: index)
        if let unsent = done.recorder.unsent() {
            return [.correct(unsent, was: done.was)]
        } else {
            return []
        }
    }
}

/// A touch that is on the glass.
private struct Touch {
    let id: Int
    let isPencil: Bool
    var recorder: StrokeRecorder
    /// False while it is held back because it may be a palm. It is still recorded.
    var isDrawing = true
    let landed: TimeInterval
    var latest: TimeInterval
    /// When the next pencil stroke began, if the end of this one hadn't arrived by then.
    var replaced: TimeInterval?
    /// True for a pencil stroke that only waits for the one before it.
    var hasEnded = false
    /// It landed during a stroke that has ended since, so it is a palm or the next stroke.
    var mayBeNext = false
    /// How many strokes others finished while it lay there. A very broad touch has one too.
    private(set) var palmSigns = 0
    /// How far it has gone since the last of these signs, in screen points.
    private var sinceSign = 0.0
    private var signedAt: PenSample
    /// The farthest it has been from where it landed, in screen points.
    var farthest = 0.0
    /// The same since the last time another touch landed, to compare the two.
    var moved = 0.0
    /// The points that will be corrected, by the number of the reading.
    var awaited: [Int: Int] = [:]
    var predicted: [PenSample] = []
    private let origin: PenSample
    private var comparedFrom: PenSample
    private var last: PenSample

    init(id: Int, isPencil: Bool, first: TouchReading, recorder: StrokeRecorder) {
        self.id = id
        self.isPencil = isPencil
        self.recorder = recorder
        landed = first.sample.time
        latest = first.sample.time
        origin = first.sample
        signedAt = first.sample
        comparedFrom = first.sample
        last = first.sample
        if let estimate = first.estimate {
            awaited[estimate] = 0
        }
        notice(first.radius)
    }

    mutating func add(_ reading: TouchReading, scale: Double) {
        recorder.add(reading.sample)
        if let estimate = reading.estimate {
            awaited[estimate] = recorder.stroke.points.x.count - 1
        }
        last = reading.sample
        latest = max(latest, last.time)
        farthest = max(farthest, distance(from: origin, to: last) * scale)
        moved = max(moved, distance(from: comparedFrom, to: last) * scale)
        sinceSign = max(sinceSign, distance(from: signedAt, to: last) * scale)
        notice(reading.radius)
    }

    /// A finger can flatten at the end of a long stroke, so then being broad means nothing.
    private mutating func notice(_ radius: Double) {
        if !isPencil, radius >= PenTouches.broad, farthest < PenTouches.sure || palmSigns > 0 {
            palmSigns = max(palmSigns, 1)
            startSign()
        }
    }

    mutating func compareFromHere() {
        comparedFrom = last
        moved = 0
    }

    mutating func addPalmSign() {
        palmSigns += 1
        startSign()
    }

    private mutating func startSign() {
        signedAt = last
        sinceSign = 0
    }

    var isDoubted: Bool { mayBeNext || palmSigns > 0 }

    /// Whether a touch that was held back has gone far enough to be writing.
    var hasWritten: Bool {
        if palmSigns > 0 {
            // Two strokes beside it are as clear as it gets, and a long line still comes back.
            return sinceSign > PenTouches.sure * Double(min(palmSigns, 2))
        } else if mayBeNext {
            return farthest >= PenTouches.still
        } else {
            return moved >= PenTouches.still
        }
    }

    /// It wrote, so the doubts were wrong.
    mutating func trust() {
        mayBeNext = false
        palmSigns = 0
    }
}

private func distance(from one: PenSample, to other: PenSample) -> Double {
    hypot(other.x - one.x, other.y - one.y)
}

/// Finger ink that waits a moment in case it was the palm of a hand with a pencil.
private struct Held {
    let recorder: StrokeRecorder
    let farthest: Double
    let lifted: TimeInterval
}

/// Pencil ink that is on the page already, but may still be corrected.
private struct Settling {
    var recorder: StrokeRecorder
    let was: Stroke
    var awaited: [Int: Int]
    let lifted: TimeInterval
}
