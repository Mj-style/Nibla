import NiblaCore
import SwiftUI

/// What the math part adds on top of a page, given the page's lines.
@MainActor
protocol MathOverlay: View {
    init(lines: [Entry])
}

/// Nothing yet: Nibla doesn't draw typed math or answers.
struct MathMarks: MathOverlay {
    let lines: [Entry]

    init(lines: [Entry]) {
        self.lines = lines
    }

    var body: some View {
        EmptyView()
    }
}
