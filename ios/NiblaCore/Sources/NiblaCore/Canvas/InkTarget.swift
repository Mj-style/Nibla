/// The page the canvas draws on and writes to. This is all the canvas knows about it.
@MainActor
public protocol InkTarget: AnyObject {
    /// The finished strokes, back to front.
    var strokes: [Stroke] { get }
    var size: PageSize { get }
    /// False until the page is open, and for a page that may only be read.
    var canEdit: Bool { get }
    /// Sends part of a stroke, or all of it, to be saved. Returns at once.
    func send(_ change: Change?)
    /// Shows a finished stroke.
    func finish(_ stroke: Stroke)
    /// The core refused a stroke, which only a bug can cause.
    func refused(_ error: any Error)
}
