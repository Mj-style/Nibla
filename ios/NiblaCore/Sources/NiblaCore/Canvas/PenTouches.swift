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
/// **With a finger** the palm looks the same as the finger, so this goes by the size of what
/// a touch draws: the width or the height of the drawing, whichever is more, on the screen.
/// - At 10 points (about 2 mm) the touch is writing. All its ink is on the page, and nothing
///   another finger or palm does takes it away, and no reading of how broad it is does either.
/// - Until then it is held back if it is very broad, or if another touch is there. Its ink is
///   off the page, but it is still recorded, so all of it comes back at 10 points.
/// - The size counts from where the touch landed. If a touch that landed later lifts and
///   leaves ink, this one may be a resting palm, and its size counts again from there.
///   Otherwise a palm that creeps a little with every stroke would soon leave a mark.
///   `holdBackPalms` says when.
/// - If it lifts before it is writing, `isInk` decides.
///
/// So a palm that slides 10 points leaves a mark. Extra ink can be erased, but lost ink is
/// gone. What another touch, breadth or time can still cost is a drawing under 10 points, or
/// one that didn't reach 10 points again after its size began to count anew. A finger's ink
/// also goes if iPadOS cancels the touch, or if the first pencil stroke begins, which shows
/// that the finger was a palm: see `makeWayForPencil`.
public struct PenTouches {
    /// Screen points for each point of the page. A hand doesn't grow when the page is zoomed.
    public var scale = 1.0
    /// Whether a finger may draw. False from the first touch of a pencil.
    public var fingersDraw = true

    // These distances are guesses until someone writes on a real iPad.
    /// A touch whose drawing is this wide or high, in screen points, is writing.
    fileprivate static let visible = 10.0
    /// Ink that just lifted when the first pencil lands was a palm, unless it got at least
    /// this many screen points away from where it landed.
    private static let sure = 40.0
    /// A touch this broad, in screen points, is a palm. A finger is about 10 to 25.
    fileprivate static let broad = 40.0
    /// A smaller drawing that took this many seconds is a finger or palm at rest, not a dot.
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
        if !isPencil, touch.role != .maybePalm {
            for index in down.indices {
                down[index].compareFromHere()
                // What has been lying there without drawing may be a palm.
                if down[index].role == .new {
                    steps += holdBack(index, as: .heldBack)
                }
            }
            if down.contains(where: { $0.role == .writing }) {
                touch.role = .heldBack
            }
        }
        down.append(touch)
        return steps + noticeWriting()
    }

    /// Give it every touch that moved in one go, so that they are compared fairly.
    public mutating func moved(_ moves: [TouchMove]) -> [InkStep] {
        var steps: [InkStep] = []
        for move in moves {
            guard let index = find(move.id) else { continue }
            let wasDrawing = down[index].isDrawing
            for reading in move.readings {
                down[index].add(reading, scale: scale)
            }
            // The pencil is somewhere else by now if its next stroke has begun.
            if down[index].replaced == nil {
                down[index].predicted = move.predicted
            }
            if wasDrawing, !down[index].isDrawing {
                // It turned out to be very broad.
                steps += takeOffThePage(index)
            }
        }
        return steps + noticeWriting()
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
        var steps = finishFingerInk(at: now)
        while let first = settling.first, now - first.lifted >= Self.patience {
            steps += settle(0)
        }
        return steps
    }

    /// Finger ink that no pencil followed in time is part of the page.
    private mutating func finishFingerInk(at now: TimeInterval) -> [InkStep] {
        var steps: [InkStep] = []
        while let first = held.first, now - first.lifted >= Self.hold {
            steps.append(.finish(first.recorder.stroke))
            held.removeFirst()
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

    /// The first pencil touch shows that a hand holds a pencil. So fingers and palms that are
    /// down lose their ink, and so does one that lifted within the last second without getting
    /// `sure` points away from where it landed.
    private mutating func makeWayForPencil(at time: TimeInterval) -> [InkStep] {
        // `tick` may not have come since, and older ink stays.
        var steps = finishFingerInk(at: time)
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

    /// Every touch that has drawn enough is writing. Its ink is on the page from here on,
    /// also if it was held back.
    private mutating func noticeWriting() -> [InkStep] {
        var hasNews = false
        for index in down.indices where down[index].role != .writing && down[index].hasWritten {
            down[index].role = .writing
            hasNews = true
        }
        if !hasNews {
            return []
        }
        var steps: [InkStep] = []
        for index in down.indices where down[index].role == .new {
            steps += holdBack(index, as: .heldBack)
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

    /// Whether a touch that lifts now has left ink.
    private func isInk(_ index: Int) -> Bool {
        let touch = down[index]
        switch touch.role {
        case .writing:
            return true
        case .maybeNext, .maybePalm:
            return false
        case .new, .heldBack:
            // It is smaller than `visible`, or it would be writing.
            if touch.latest - touch.landed >= Self.rest {
                return false
            }
            // A dot, or a tiny mark. It is ink unless another touch was clearly the one writing.
            let other = max(Self.visible, touch.moved.size * 2)
            return touch.role == .new || !down.contains { $0.isDrawing && $0.moved.size >= other }
        }
    }

    /// A finger lifts between strokes and a palm stays, so what is left lying may be a palm.
    /// But the touch that lifted may have been the palm, so the others are still recorded.
    private mutating func holdBackPalms(beside lifted: Touch) -> [InkStep] {
        var steps: [InkStep] = []
        for index in down.indices where down[index].role != .writing {
            // A quick tap beside a finger that has just landed says nothing.
            if lifted.role != .writing, lifted.latest - down[index].landed < Self.rest {
                continue
            }
            if down[index].landed < lifted.landed {
                steps += holdBack(index, as: .maybePalm)
                down[index].measureFromHere()
            } else if down[index].role != .maybePalm {
                steps += holdBack(index, as: .maybeNext)
            }
        }
        return steps
    }

    // MARK: Small parts

    /// Stops drawing a touch, but goes on recording it.
    private mutating func holdBack(_ index: Int, as role: Touch.Role) -> [InkStep] {
        let wasDrawing = down[index].isDrawing
        down[index].role = role
        if wasDrawing {
            return takeOffThePage(index)
        } else {
            return []
        }
    }

    /// Takes back what the core has of a touch that is still recorded.
    private mutating func takeOffThePage(_ index: Int) -> [InkStep] {
        let steps = takeBack(down[index].recorder)
        down[index].recorder.startOver()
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
    /// What a touch is taken for.
    enum Role: Equatable {
        /// It has just landed, or lies there alone. It is drawn.
        case new
        /// Another touch is there, and it isn't clear yet which one writes. Not drawn.
        case heldBack
        /// It landed during a stroke that has ended since, so it is a palm or the next stroke.
        /// Not drawn.
        case maybeNext
        /// It is very broad, or while it lay there another touch landed, left ink and lifted.
        /// Not drawn.
        case maybePalm
        /// Its drawing is big enough. It is drawn, and stays in this role until it lifts. A pencil
        /// always has this role.
        case writing
    }

    let id: Int
    let isPencil: Bool
    var recorder: StrokeRecorder
    var role = Role.new
    let landed: TimeInterval
    var latest: TimeInterval
    /// When the next pencil stroke began, if the end of this one hadn't arrived by then.
    var replaced: TimeInterval?
    /// True for a pencil stroke that only waits for the one before it.
    var hasEnded = false
    /// How far from where it landed it has been, in screen points. Only a pencil asks for it.
    private(set) var farthest = 0.0
    /// What it drew since another touch last landed, to compare the two.
    private(set) var moved: Box
    /// What it drew since it landed, or since it last seemed to be a palm.
    private var written: Box
    /// The points that will be corrected, by the number of the reading.
    var awaited: [Int: Int] = [:]
    var predicted: [PenSample] = []
    private let first: PenSample
    private var last: PenSample

    init(id: Int, isPencil: Bool, first: TouchReading, recorder: StrokeRecorder) {
        self.id = id
        self.isPencil = isPencil
        self.recorder = recorder
        landed = first.sample.time
        latest = first.sample.time
        self.first = first.sample
        last = first.sample
        moved = Box(around: first.sample)
        written = Box(around: first.sample)
        if isPencil {
            role = .writing
        }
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
        farthest = max(farthest, hypot(last.x - first.x, last.y - first.y) * scale)
        moved.add(last, scale: scale)
        written.add(last, scale: scale)
        notice(reading.radius)
    }

    /// A finger can flatten during a stroke, so once it has written, being broad means nothing.
    private mutating func notice(_ radius: Double) {
        if radius >= PenTouches.broad, role != .writing, !hasWritten {
            role = .maybePalm
        }
    }

    /// Another touch landed.
    mutating func compareFromHere() {
        moved = Box(around: last)
    }

    /// What it drew until now doesn't show that it is writing.
    mutating func measureFromHere() {
        written = Box(around: last)
    }

    /// Whether its ink is on the page.
    var isDrawing: Bool { role == .new || role == .writing }

    /// Whether it has drawn enough to be writing.
    var hasWritten: Bool { written.size >= PenTouches.visible }
}

/// The box around what a touch drew. A palm that trembles stays in a small one.
private struct Box {
    /// The width or the height, whichever is more, in screen points.
    private(set) var size = 0.0
    private var left: Double
    private var right: Double
    private var top: Double
    private var bottom: Double

    init(around sample: PenSample) {
        left = sample.x
        right = sample.x
        top = sample.y
        bottom = sample.y
    }

    mutating func add(_ sample: PenSample, scale: Double) {
        left = min(left, sample.x)
        right = max(right, sample.x)
        top = min(top, sample.y)
        bottom = max(bottom, sample.y)
        // Never less than before, also if the page is zoomed out meanwhile.
        size = max(size, (right - left) * scale, (bottom - top) * scale)
    }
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
