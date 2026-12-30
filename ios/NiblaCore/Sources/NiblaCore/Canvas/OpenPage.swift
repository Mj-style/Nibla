import Foundation

@MainActor
public final class OpenPage {
    public private(set) var strokes: [Stroke] = []
    public private(set) var status = ""
    public private(set) var isOpen = false
    public private(set) var canEdit = false
    public private(set) var hasFailed = false
    public private(set) var size = PageSize(width: 1, height: 1)
    public private(set) var paper = PaperSource.unknown

    public init(folder: URL, start: any StartPage = FirstPage()) {}
    public func open() async {}
    public func send(_ change: Change?) {}
    public func finish(_ stroke: Stroke) {}
    public func save() async {}
    public func flush() async {}
}
