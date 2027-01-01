import Foundation

/// Where the tools are.
public enum ToolPlace: String, CaseIterable, Sendable {
    case top, left, right

    /// Where the tools go when the grip is let go `x` points from the left of an area
    /// `width` points wide: the outer 16% is that side, and anywhere else is the top.
    public static func whereLetGo(x: Double, width: Double) -> ToolPlace {
        if x < width * 0.16 {
            return .left
        } else if x > width * 0.84 {
            return .right
        } else {
            return .top
        }
    }

    /// A shorter drag of the grip to a side is a slip, and not a wish to have the tools there.
    private static let sure = 16.0

    /// Where the tools go from here when the grip was dragged to `x`, and `moved` points to
    /// the right or, below 0, to the left. In a narrow window the grip starts within the outer
    /// 16%, so the tools only go to a side if the grip was clearly dragged towards it.
    public func afterDrag(to x: Double, moved: Double, width: Double) -> ToolPlace {
        let place = Self.whereLetGo(x: x, width: width)
        switch place {
        case .top:
            return .top
        case .left:
            if moved <= -Self.sure {
                return .left
            } else {
                return self
            }
        case .right:
            if moved >= Self.sure {
                return .right
            } else {
                return self
            }
        }
    }

    /// Divides an area between the tools and the page. The page moves over, so the tools
    /// can never cover the first line. The page fills its share from the top.
    public func frames(in area: CGRect, tools: CGSize) -> (tools: CGRect, page: CGRect) {
        var page = area
        var place = CGPoint(x: area.midX - tools.width / 2, y: area.minY)
        switch self {
        case .top:
            page.origin.y += tools.height + 8
            page.size.height = max(0, area.height - tools.height - 8)
        case .left:
            place.x = area.minX
            page.origin.x += tools.width + 14
            page.size.width = max(0, area.width - tools.width - 14)
        case .right:
            place.x = area.maxX - tools.width
            page.size.width = max(0, area.width - tools.width - 14)
        }
        return (CGRect(origin: place, size: tools), page)
    }
}
