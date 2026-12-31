import NiblaCore
import UIKit

/// Paints what lies under the ink.
@MainActor
protocol PaperPainting {
    func paint(_ rect: CGRect)
}

/// One color. Lines, grids and dots aren't drawn yet.
struct PlainPaper: PaperPainting {
    let color: UIColor

    func paint(_ rect: CGRect) {
        color.setFill()
        UIRectFill(rect)
    }
}

/// PDF pages can't be drawn yet, so anything that isn't plain paper shows as white.
@MainActor
func painter(for source: PaperSource) -> any PaperPainting {
    if case .plain(let color) = source {
        return PlainPaper(color: UIColor(hex: color, otherwise: .white))
    }
    return PlainPaper(color: .white)
}
