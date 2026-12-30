/// What one tab shows.
public enum TabPlace: Equatable, Sendable {
    case home
    case page(PageRef)
}

/// The open tabs, of which the app shows the front one.
public protocol TabList: Sendable {
    var front: TabPlace { get }
}

/// One tab, on Home. The app has no tab bar yet.
public struct OneTab: TabList {
    public init() {}
    public var front: TabPlace { .home }
}
