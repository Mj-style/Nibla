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

/// Collects a stroke while the pen is down, in the units of `formats/README.md`.
///
/// It never crashes on an odd value, because a crash could lose ink. Send `unsent()` to the
/// library when the pen lifts, and twice a second until then, even if the pen holds still.
/// Otherwise a crash could lose a long stroke.
public struct StrokeRecorder {
    public private(set) var stroke: Stroke
    private let began: TimeInterval
    private var sent = 0

    /// `start` is the time of day when the pen touched the page. `width` is in points.
    public init(_ first: PenSample, start: Date, color: String, width: Double) {
        let empty: [Int64]? = first.pencil == nil ? nil : []
        stroke = Stroke(
            id: UUID(), tool: "pen", color: color, width: whole(width * 100, in: 1...1_000_000_000) ?? 100, dash: "solid",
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
        stroke.points.force?.append(pencil?.force.flatMap { whole($0 * 1000, in: 0...1000) })
        stroke.points.altitude?.append(pencil.flatMap { whole(degrees($0.altitude), in: 0...90) })
        stroke.points.azimuth?.append(pencil.flatMap { whole(degrees($0.azimuth), in: -720...720) }.map { ($0 + 720) % 360 })
        stroke.points.roll?.append(pencil.flatMap { whole(degrees($0.roll), in: -180...180) })
    }

    /// The change that brings the page up to date, or nothing if it already is.
    public mutating func unsent() throws -> Change? {
        let count = stroke.points.x.count
        guard count > sent else { return nil }
        let entry = try Entry.fromStroke(stroke: stroke)
        defer { sent = count }
        return sent == 0 ? .add(list: .items, entry: entry, place: .end) : .replace(list: .items, entry: entry)
    }

    /// Takes the stroke back, if any of it was sent. For a palm or finger that shouldn't have
    /// drawn. When iPadOS cancels a pencil, keep the ink: the writer meant it.
    public func cancelled() -> Change? {
        sent == 0 ? nil : .remove(list: .items, id: stroke.id)
    }
}

/// How far from the page's corner a point can be, in hundredths of a point.
private let farthest: ClosedRange<Double> = -1_000_000_000...1_000_000_000
/// A day, in milliseconds.
private let longest = 86_400_000.0

private func degrees(_ radians: Double) -> Double { radians * 180 / .pi }

/// The nearest whole number in the range, or nothing if the value isn't a number at all.
private func whole(_ value: Double, in range: ClosedRange<Double>) -> Int64? {
    value.isNaN ? nil : Int64(min(max(value, range.lowerBound), range.upperBound).rounded())
}

extension [Int64] {
    /// Repeats the last value if there is no new one.
    fileprivate mutating func append(_ value: Int64?) {
        append(value ?? last ?? 0)
    }
}
