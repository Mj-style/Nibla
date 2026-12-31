import Foundation

/// One moment of the pen, in the units Apple uses.
public struct PenSample {
    /// What only a pencil can measure. A finger has none of it.
    public struct Pencil {
        /// From 0 to 1, the hardest press the device can measure. Some pencils can't feel it.
        public var force: Double?
        /// In radians.
        public var altitude, azimuth, roll: Double

        public init(force: Double?, altitude: Double, azimuth: Double, roll: Double) {
            (self.force, self.altitude, self.azimuth, self.roll) = (force, altitude, azimuth, roll)
        }
    }

    /// In points of the page, which are 1/72 inch.
    public var x, y: Double
    /// In seconds, on any clock that never goes back.
    public var time: TimeInterval
    public var pencil: Pencil?

    public init(x: Double, y: Double, time: TimeInterval, pencil: Pencil? = nil) {
        (self.x, self.y, self.time, self.pencil) = (x, y, time, pencil)
    }
}

/// A stroke the core doesn't have yet, or has an older version of. Making the change takes
/// a while for a long stroke, so do it off the main thread.
public struct UnsentStroke: Sendable {
    public let stroke: Stroke
    /// False if the core already has an older version.
    public let isNew: Bool

    public func change() throws -> Change {
        let entry = try Entry.fromStroke(stroke: stroke)
        if isNew {
            return .add(list: .items, entry: entry, place: .end)
        } else {
            return .replace(list: .items, entry: entry)
        }
    }
}

/// Collects a stroke while the pen is down, in the units of `formats/README.md`.
///
/// It never crashes on an odd value, because a crash could lose ink. Send `unsent()` to the
/// library when the pen lifts, and twice a second until then, even if the pen holds still.
/// Otherwise a crash could lose a long stroke.
public struct StrokeRecorder {
    public private(set) var stroke: Stroke
    private let began: TimeInterval
    private var wasSent = false
    private var hasChanged = true

    /// `start` is the time of day when the pen touched the page. `width` is in points.
    public init(_ first: PenSample, start: Date, color: String, width: Double) {
        let empty: [Int64]? = first.pencil == nil ? nil : []
        stroke = Stroke(
            id: UUID(), tool: "pen", color: savable(color), width: whole(width * 100, in: 1...1_000_000_000) ?? 100, dash: "solid",
            start: UInt64(whole(start.timeIntervalSince1970 * 1000, in: 0...9_007_199_254_740_991) ?? 0),
            points: Points(x: [], y: [], t: [], force: first.pencil?.force == nil ? nil : [], altitude: empty, azimuth: empty, roll: empty))
        began = first.time
        add(first)
    }

    public mutating func add(_ sample: PenSample) {
        stroke.points.x.append(whole(sample.x * 100, in: farthest))
        stroke.points.y.append(whole(sample.y * 100, in: farthest))
        let last = stroke.points.t.last ?? 0
        stroke.points.t.append(max(whole((sample.time - began) * 1000, in: 0...longest) ?? last, last))
        // Every channel needs a value for every point. If the pencil leaves one out, repeat the last.
        let pencil = sample.pencil
        stroke.points.force?.append(pencil.flatMap(force))
        stroke.points.altitude?.append(pencil.flatMap(altitude))
        stroke.points.azimuth?.append(pencil.flatMap(azimuth))
        stroke.points.roll?.append(pencil.flatMap(roll))
        hasChanged = true
    }

    /// Swaps in what the device worked out later about one point. Its time stays as it was,
    /// and so does anything the correction leaves out.
    public mutating func correct(point index: Int, with sample: PenSample) {
        guard stroke.points.x.indices.contains(index) else { return }
        var isNews = false
        stroke.points.x.swap(in: whole(sample.x * 100, in: farthest), at: index, isNews: &isNews)
        stroke.points.y.swap(in: whole(sample.y * 100, in: farthest), at: index, isNews: &isNews)
        if let pencil = sample.pencil {
            stroke.points.force?.swap(in: force(pencil), at: index, isNews: &isNews)
            stroke.points.altitude?.swap(in: altitude(pencil), at: index, isNews: &isNews)
            stroke.points.azimuth?.swap(in: azimuth(pencil), at: index, isNews: &isNews)
            stroke.points.roll?.swap(in: roll(pencil), at: index, isNews: &isNews)
        }
        // Not by comparing all the points, because this happens for every one of them.
        if isNews {
            hasChanged = true
        }
    }

    /// What the core doesn't have yet, or nothing if it is up to date.
    public mutating func unsent() -> UnsentStroke? {
        guard hasChanged else { return nil }
        defer {
            wasSent = true
            hasChanged = false
        }
        return UnsentStroke(stroke: stroke, isNew: !wasSent)
    }

    /// Takes the stroke back, if any of it was sent. For a palm or finger that shouldn't have
    /// drawn. When iPadOS cancels a pencil, keep the ink: the writer meant it.
    public func cancelled() -> Change? {
        if wasSent {
            return .remove(list: .items, id: stroke.id)
        } else {
            return nil
        }
    }

    /// Makes this a new stroke with the same points, for ink that was taken back but turned
    /// out to be meant. A new id keeps it apart from the one that was removed.
    mutating func startOver() {
        stroke.id = UUID()
        wasSent = false
        hasChanged = true
    }
}

/// How far from the page's corner a point can be, in hundredths of a point.
private let farthest: ClosedRange<Double> = -1_000_000_000...1_000_000_000
/// A day, in milliseconds.
private let longest = 86_400_000.0

private func degrees(_ radians: Double) -> Double { radians * 180 / .pi }

private func force(_ pencil: PenSample.Pencil) -> Int64? {
    pencil.force.flatMap { whole($0 * 1000, in: 0...1000) }
}

private func altitude(_ pencil: PenSample.Pencil) -> Int64? {
    whole(degrees(pencil.altitude), in: 0...90)
}

private func azimuth(_ pencil: PenSample.Pencil) -> Int64? {
    whole(degrees(pencil.azimuth), in: -720...720).map { ($0 + 720) % 360 }
}

private func roll(_ pencil: PenSample.Pencil) -> Int64? {
    whole(degrees(pencil.roll), in: -180...180)
}

/// The core refuses a stroke whose color it can't read, and black ink is better than none.
private func savable(_ color: String) -> String {
    if InkColor(color) == nil {
        return PenStyle.standard.color
    } else {
        return color.lowercased()
    }
}

/// The nearest whole number in the range, or nothing if the value isn't a number at all.
private func whole(_ value: Double, in range: ClosedRange<Double>) -> Int64? {
    value.isNaN ? nil : Int64(min(max(value, range.lowerBound), range.upperBound).rounded())
}

extension [Int64] {
    /// Repeats the last value if there is no new one.
    fileprivate mutating func append(_ value: Int64?) {
        append(value ?? last ?? 0)
    }

    /// Leaves the old value if there is no new one. Sets `isNews` if the value changed.
    fileprivate mutating func swap(in value: Int64?, at index: Int, isNews: inout Bool) {
        if let value, value != self[index] {
            self[index] = value
            isNews = true
        }
    }
}
