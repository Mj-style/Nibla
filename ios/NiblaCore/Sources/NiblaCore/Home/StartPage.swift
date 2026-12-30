import Foundation

public struct PageRef: Equatable, Sendable {
    public var notebook, page: UUID
    public init(notebook: UUID, page: UUID) { (self.notebook, self.page) = (notebook, page) }
}

public protocol StartPage: Sendable {
    func page(in library: Library) throws -> PageRef
}

public struct FirstPage: StartPage {
    public init() {}
    public func page(in library: Library) throws -> PageRef { PageRef(notebook: UUID(), page: UUID()) }
}
