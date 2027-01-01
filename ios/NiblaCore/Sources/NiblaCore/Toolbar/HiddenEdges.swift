/// At which ends of a scrolling row there is more to see.
public struct HiddenEdges: Equatable, Sendable {
    public var before = false
    public var after = false

    public init() {}

    /// How far the row is scrolled, how much of it shows, and how long it is, all in points.
    /// Less than a point doesn't count: sizes are rounded, and nobody would see it.
    public init(offset: Double, visible: Double, length: Double) {
        before = offset >= 1
        after = length - offset - visible >= 1
    }
}
