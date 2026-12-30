import Foundation

public enum TabPlace: Equatable, Sendable {
    case home
    case page(PageRef)
}

public struct OneTab {
    public init() {}
    public var front: TabPlace { .page(PageRef(notebook: .init(), page: .init())) }
}
