import SwiftUI
import UIKit

/// The design's colors, as far as the toolbar needs them.
extension Color {
    static let toolAccent = Color(light: "#2a4b87ff", dark: "#9dbaf2ff")
    static let toolAccentSoft = Color(light: "#2a4b871f", dark: "#8caff533")
    static let toolLabel = Color(light: "#16181dff", dark: "#f3f4f6ff")
    static let toolLabel2 = Color(light: "#62666fff", dark: "#a2a6afff")
    static let toolLine = Color(light: "#1e243221", dark: "#dce4f526")
    static let toolGlass = Color(light: "#ffffffdb", dark: "#262729e6")
    static let toolMenu = Color(light: "#ffffffff", dark: "#242528ff")
    /// Around a spot of ink. Nothing in the light, where every ink shows.
    static let toolEdge = Color(light: "#00000000", dark: "#f3f4f666")

    init(light: String, dark: String) {
        let lightColor = UIColor(hex: light, otherwise: .black)
        let darkColor = UIColor(hex: dark, otherwise: .white)
        self.init(
            uiColor: UIColor { traits in
                if traits.userInterfaceStyle == .dark {
                    return darkColor
                } else {
                    return lightColor
                }
            })
    }

    /// A color of the shared format, as the page draws it.
    init(ink: String) {
        self.init(uiColor: UIColor(hex: ink, otherwise: .black))
    }
}

extension View {
    /// The glass capsule the tools sit on. It lifts while it is dragged.
    func toolSurface(isRaised: Bool) -> some View {
        var radius = 6.0
        if isRaised {
            radius = 16
        }
        return background {
            Capsule()
                .fill(Color.toolGlass)
                .background(.ultraThinMaterial, in: Capsule())
                // Drawn inside the edge. A line on the edge sticks out half a point on each
                // side, which makes the tools wider than a narrow window.
                .overlay { Capsule().strokeBorder(Color.toolLine, lineWidth: 1) }
                .shadow(color: .black.opacity(0.12), radius: radius, y: 2)
        }
    }

    /// The soft patch behind whatever is chosen.
    func selectedTool(_ isOn: Bool) -> some View {
        background {
            if isOn {
                Capsule().fill(Color.toolAccentSoft).padding(.horizontal, 2).padding(.vertical, 3)
            }
        }
    }
}
