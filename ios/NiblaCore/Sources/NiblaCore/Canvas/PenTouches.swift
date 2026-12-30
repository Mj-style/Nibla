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

/// Decides which touches are writing. For now it does what the app did before: it follows
/// one touch, a pencil takes over from a finger, and corrections are ignored.
public struct PenTouches {
    public var scale = 1.0
    public var fingersDraw = true
    private var pen: (id: Int, isPencil: Bool, recorder: StrokeRecorder)?

    public init() {}

    public var isIdle: Bool { pen == nil }

    public var liveInk: [LiveInk] {
        if let pen {
            return [LiveInk(stroke: pen.recorder.stroke)]
        } else {
            return []
        }
    }

    public mutating func began(
        _ id: Int, isPencil: Bool, readings: [TouchReading], start: Date, style: PenStyle
    ) -> [InkStep] {
        guard let first = readings.first else { return [] }
        var steps: [InkStep] = []
        if let pen {
            guard isPencil, !pen.isPencil else { return [] }
            steps = cancelled(pen.id)
        }
        pen = (id, isPencil, StrokeRecorder(first.sample, start: start, color: style.color, width: style.width))
        return steps
    }

    public mutating func moved(_ moves: [TouchMove]) -> [InkStep] {
        for move in moves where move.id == pen?.id {
            for reading in move.readings {
                pen?.recorder.add(reading.sample)
            }
        }
        return []
    }

    public mutating func ended(_ id: Int) -> [InkStep] {
        guard let pen, pen.id == id else { return [] }
        let steps = unsent() + [.finish(pen.recorder.stroke)]
        self.pen = nil
        return steps
    }

    public mutating func cancelled(_ id: Int) -> [InkStep] {
        guard let pen, pen.id == id else { return [] }
        if pen.isPencil {
            return ended(id)
        }
        self.pen = nil
        if let change = pen.recorder.cancelled() {
            return [.takeBack(change)]
        } else {
            return []
        }
    }

    public mutating func corrected(_ estimate: Int, with sample: PenSample, isFinal: Bool) -> [InkStep] { [] }

    public mutating func tick(at now: TimeInterval) -> [InkStep] { [] }

    public mutating func unsent() -> [InkStep] {
        if let unsent = pen?.recorder.unsent() {
            return [.save(unsent)]
        } else {
            return []
        }
    }

    public mutating func pause() -> [InkStep] { unsent() }

    public mutating func stop() -> [InkStep] {
        if let pen {
            return ended(pen.id)
        } else {
            return []
        }
    }
}
