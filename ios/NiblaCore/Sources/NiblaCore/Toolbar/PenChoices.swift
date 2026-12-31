/// A color the pen can have. The names are what VoiceOver says.
public struct PenColor: Equatable, Sendable, Identifiable {
    public let name: String
    /// As the shared format writes it, `#rrggbbaa`.
    public let hex: String
    public var id: String { hex }

    /// The 12 in the pen's menu. The first 4 are also in the tool row.
    public static let all = [
        PenColor(name: "Ink blue", hex: "#22356fff"),
        PenColor(name: "Black", hex: "#1c1e22ff"),
        PenColor(name: "Red", hex: "#b5342fff"),
        PenColor(name: "Green", hex: "#2b6b4fff"),
        PenColor(name: "Gray", hex: "#6b7280ff"),
        PenColor(name: "Teal", hex: "#0f766eff"),
        PenColor(name: "Blue", hex: "#2563b8ff"),
        PenColor(name: "Sky", hex: "#4d9fd6ff"),
        PenColor(name: "Rust", hex: "#b45309ff"),
        PenColor(name: "Plum red", hex: "#9d2f5fff"),
        PenColor(name: "Leaf", hex: "#6a994eff"),
        PenColor(name: "Brown", hex: "#8a6f4eff"),
    ]
    public static let inRow = Array(all.prefix(4))
}

/// A thickness in the tool row.
public struct PenThickness: Equatable, Sendable, Identifiable {
    public let name: String
    public let millimeters: Double
    public var id: Double { millimeters }

    public static let inRow = [
        PenThickness(name: "Thin", millimeters: 0.3),
        PenThickness(name: "Medium", millimeters: 0.5),
        PenThickness(name: "Thick", millimeters: 0.9),
    ]
    /// What the slider in the pen's menu offers, in millimeters.
    public static let range = 0.2...2.0

    /// The nearest tenth of a millimeter in the range, or 0.5 if the value isn't a number.
    static func allowed(_ millimeters: Double) -> Double {
        guard millimeters.isFinite else { return 0.5 }
        return (min(max(millimeters, range.lowerBound), range.upperBound) * 10).rounded() / 10
    }
}

extension PenStyle {
    /// A page counts in points, which are 1/72 inch, and an inch is 25.4 mm.
    public init(color: String, millimeters: Double) {
        self.init(color: color, width: millimeters * 72 / 25.4)
    }
}
