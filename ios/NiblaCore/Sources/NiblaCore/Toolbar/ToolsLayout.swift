#if canImport(SwiftUI)
import SwiftUI

/// Puts the tools beside the page. The first view is the page and the second is the tools.
///
/// One layout does every place, so moving the tools only gives the page a new frame. Two
/// stacks to choose from would build a new page view, and lose a stroke being written.
public struct ToolsLayout: Layout {
    private let place: ToolPlace

    public init(place: ToolPlace) {
        self.place = place
    }

    public func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions(by: CGSize(width: 600, height: 800))
    }

    public func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        let tools = subviews[1].sizeThatFits(ProposedViewSize(bounds.size))
        let frames = place.frames(in: bounds, tools: tools)
        subviews[0].place(
            at: CGPoint(x: frames.page.midX, y: frames.page.minY), anchor: .top, proposal: ProposedViewSize(frames.page.size))
        subviews[1].place(at: frames.tools.origin, proposal: ProposedViewSize(bounds.size))
    }
}
#endif
