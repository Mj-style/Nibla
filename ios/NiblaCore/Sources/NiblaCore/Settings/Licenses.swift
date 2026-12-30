import Foundation

public struct License {
    public let item, use, license: String
    public var source: URL?
}

public struct AppLicenses {
    public init() {}
    public var licenses: [License] { [] }
}
