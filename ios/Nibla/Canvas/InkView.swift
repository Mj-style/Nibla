import NiblaCore
import UIKit

/// Draws the paper, the finished strokes and the ink that isn't on the page yet. `PenInput`, which
/// it builds on, follows the pen.
final class InkView: PenInput {
    var saved: [Stroke] = [] {
        didSet { setNeedsDisplay() }
    }
    var paper: any PaperPainting

    init(page: any InkTarget, tools: any Tools, paper: any PaperPainting) {
        self.paper = paper
        super.init(page: page, tools: tools)
        contentMode = .redraw
        isAccessibilityElement = true
        accessibilityIdentifier = "page"
        accessibilityLabel = "Page"
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func liveInkChanged() {
        setNeedsDisplay()
    }

    override func draw(_ rect: CGRect) {
        paper.paint(rect)
        for stroke in saved {
            paint(stroke)
        }
        for ink in liveInk {
            paint(ink.stroke, predicted: ink.predicted)
        }
    }

    /// `predicted` is where the pen is probably going, so that the ink keeps up with it.
    private func paint(_ stroke: Stroke, predicted: [PenSample] = []) {
        let path = UIBezierPath()
        for (x, y) in zip(stroke.points.x, stroke.points.y) {
            let point = CGPoint(x: CGFloat(x) / 100 * scale, y: CGFloat(y) / 100 * scale)
            // A line to where it began makes a tap show as a dot.
            if path.isEmpty {
                path.move(to: point)
            }
            path.addLine(to: point)
        }
        for guess in predicted {
            path.addLine(to: CGPoint(x: guess.x * scale, y: guess.y * scale))
        }
        path.lineWidth = CGFloat(stroke.width) / 100 * scale
        path.lineCapStyle = .round
        path.lineJoinStyle = .round
        UIColor(hex: stroke.color, otherwise: .black).setStroke()
        path.stroke()
    }
}

extension UIColor {
    /// A color of the shared format, or `otherwise` if the text isn't one.
    convenience init(hex: String, otherwise: UIColor) {
        if let color = InkColor(hex) {
            self.init(red: color.red, green: color.green, blue: color.blue, alpha: color.alpha)
        } else {
            self.init(cgColor: otherwise.cgColor)
        }
    }
}
