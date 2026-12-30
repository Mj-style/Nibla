import Foundation

/// One page of one notebook.
public struct PageRef: Equatable, Sendable {
    public var notebook, page: UUID

    public init(notebook: UUID, page: UUID) {
        self.notebook = notebook
        self.page = page
    }
}

/// Which page to show. It reads the disk, so call it off the main thread.
public protocol StartPage: Sendable {
    func page(in library: Library) throws -> PageRef
}

/// The first page of the first notebook. An empty library gets a quick note first.
public struct FirstPage: StartPage {
    public init() {}

    public func page(in library: Library) throws -> PageRef {
        for item in try library.contents(folder: nil) where item.kind == .notebook {
            if let page = try library.pages(notebook: item.id).first {
                return PageRef(notebook: item.id, page: page.id)
            }
        }
        let blank = try Page.blank(
            size: #"{"width":61200,"height":79200}"#,
            paper: ##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##)
        let notebook = try library.newNotebook(name: "Quick note", color: nil, parent: nil, pages: [blank])
        return PageRef(notebook: notebook, page: blank.id())
    }
}
