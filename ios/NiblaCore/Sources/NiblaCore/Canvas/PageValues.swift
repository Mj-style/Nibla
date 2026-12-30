public struct PageSize: Equatable, Sendable {
    public var width, height: Double
    public init(width: Double, height: Double) { (self.width, self.height) = (width, height) }
    public static let letter = PageSize(width: 1, height: 1)
    public static func of(_ json: String?) -> PageSize { PageSize(width: 1, height: 1) }
}

public struct InkColor: Equatable, Sendable {
    public var red, green, blue, alpha: Double
    public init(red: Double, green: Double, blue: Double, alpha: Double) {
        (self.red, self.green, self.blue, self.alpha) = (red, green, blue, alpha)
    }
    public init?(_ hex: String) { return nil }
}
