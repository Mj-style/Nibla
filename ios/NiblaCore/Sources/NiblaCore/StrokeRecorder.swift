import Foundation

/// One moment of the pen, in the units Apple uses.
public struct PenSample {
    /// What only a pencil can measure. A finger has none of it.
    public struct Pencil {
        /// From 0 to 1, the hardest press the device can measure.
        public var force: Double
        /// In radians.
        public var altitude, azimuth, roll: Double

        public init(force: Double, altitude: Double, azimuth: Double, roll: Double) {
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
/// Send `unsent()` to the library when the pen lifts, and twice a second until then,
/// even if the pen holds still. Otherwise a crash could lose a long stroke.
public struct StrokeRecorder {
    public private(set) var stroke: Stroke
    private let began: TimeInterval
    private var sent = 0

    /// `start` is the time of day when the pen touched the page. `width` is in points.
    public init(_ first: PenSample, start: Date, color: String, width: Double) {
        let empty: [Int64]? = first.pencil == nil ? nil : []
        stroke = Stroke(
            id: UUID(), tool: "pen", color: color, width: hundredths(width), dash: "solid",
            start: UInt64(max(0, start.timeIntervalSince1970 * 1000)),
            points: Points(x: [], y: [], t: [], force: empty, altitude: empty, azimuth: empty, roll: empty))
        began = first.time
        add(first)
    }

    public mutating func add(_ sample: PenSample) {
        stroke.points.x.append(hundredths(sample.x))
        stroke.points.y.append(hundredths(sample.y))
        let time = Int64(((sample.time - began) * 1000).rounded())
        stroke.points.t.append(max(time, stroke.points.t.last ?? 0))
        // Every channel needs a value for every point. If the pencil leaves one out, repeat the last.
        let pencil = sample.pencil
        stroke.points.force?.append(pencil.map { Int64(($0.force * 1000).rounded()).limited(to: 0...1000) })
        stroke.points.altitude?.append(pencil.map { degrees($0.altitude).limited(to: 0...90) })
        stroke.points.azimuth?.append(pencil.map { (degrees($0.azimuth) % 360 + 360) % 360 })
        stroke.points.roll?.append(pencil.map { degrees($0.roll).limited(to: -180...180) })
    }

    /// The change that brings the page up to date, or nothing if it already is.
    public mutating func unsent() throws -> Change? {
        let count = stroke.points.x.count
        guard count > sent else { return nil }
        let entry = try Entry.fromStroke(stroke: stroke)
        defer { sent = count }
        return sent == 0 ? .add(list: .items, entry: entry, place: .end) : .replace(list: .items, entry: entry)
    }

    /// Takes the stroke back, if any of it was sent. For when iPadOS says a touch was not
    /// meant, such as a palm.
    public func cancelled() -> Change? {
        sent == 0 ? nil : .remove(list: .items, id: stroke.id)
    }
}

private func hundredths(_ points: Double) -> Int64 { Int64((points * 100).rounded()) }

private func degrees(_ radians: Double) -> Int64 { Int64((radians * 180 / .pi).rounded()) }

extension Int64 {
    fileprivate func limited(to range: ClosedRange<Int64>) -> Int64 {
        Swift.min(Swift.max(self, range.lowerBound), range.upperBound)
    }
}

extension [Int64] {
    fileprivate mutating func append(_ value: Int64?) {
        append(value ?? last ?? 0)
    }
}
