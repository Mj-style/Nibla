/// How the pen draws: a color of the shared format and a width in points.
public struct PenStyle: Equatable, Sendable {
    public var color: String
    public var width: Double

    public init(color: String, width: Double) {
        self.color = color
        self.width = width
    }

    /// Thin and black.
    public static let standard = PenStyle(color: "#000000ff", width: 1.4)
}
