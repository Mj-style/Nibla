import NiblaCore
import SwiftUI
import UIKit

/// Takes a tool in hand. A second tap opens its menu.
struct ToolButton: View {
    let choices: ToolChoices
    let tool: Tool

    /// Read here and not in the menu, because a popover always counts as narrow inside.
    @Environment(\.horizontalSizeClass) private var windowWidth

    private var isOn: Bool { choices.inHand == tool }

    var body: some View {
        Button {
            choices.tap(tool)
        } label: {
            icon
                .frame(width: 44, height: 44)
                .selectedTool(isOn)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverEffect()
        .accessibilityLabel(name)
        .accessibilityHint(hint)
        .accessibilityAddTraits(selectedTraits(isOn))
        .accessibilityShowsLargeContentViewer { Label(name, systemImage: symbol) }
        .popover(isPresented: showsMenu, arrowEdge: menuEdge) {
            menu
                .presentationBackgroundInteraction(behindMenu)
        }
        .onChange(of: windowWidth, initial: true) {
            choices.menuIsSheet = windowWidth == .compact
        }
    }

    // MARK: What each tool has. A new tool adds a line to each of these.

    private var name: String {
        switch tool {
        case .pen: "Pen"
        }
    }

    private var symbol: String {
        switch tool {
        case .pen: "pencil"
        }
    }

    @ViewBuilder private var menu: some View {
        switch tool {
        case .pen: PenMenu(choices: choices)
        }
    }

    /// The bar under the icon, for a tool that has a color.
    private var tint: String? {
        switch tool {
        case .pen: choices.penColor
        }
    }

    // MARK: Parts

    private var icon: some View {
        VStack(spacing: 3) {
            Image(systemName: symbol)
                .font(.system(size: 20))
                .foregroundStyle(iconColor)
            if let tint {
                RoundedRectangle(cornerRadius: 1.5)
                    .fill(Color(ink: tint))
                    .stroke(Color.toolEdge, lineWidth: 0.5)
                    .frame(width: 14, height: 3)
            }
        }
    }

    private var iconColor: Color {
        if isOn {
            return .toolAccent
        } else {
            return .toolLabel
        }
    }

    private var hint: String {
        if isOn {
            return "Opens its menu"
        } else {
            return ""
        }
    }

    private var showsMenu: Binding<Bool> {
        Binding {
            choices.openMenu == tool
        } set: { isShown in
            if !isShown, choices.openMenu == tool {
                choices.openMenu = nil
            }
        }
    }

    /// A stroke beside a menu must leave ink. iPadOS lets one past a popover, but not past a
    /// sheet, unless it is asked to.
    private var behindMenu: PresentationBackgroundInteraction {
        if windowWidth == .compact {
            return .enabled(upThrough: .medium)
        } else {
            return .automatic
        }
    }

    /// The menu opens over the page, away from the tools.
    private var menuEdge: Edge {
        switch choices.shown.place {
        case .top: .top
        case .left: .leading
        case .right: .trailing
        }
    }
}

/// Knows the page among all views.
@MainActor
func takesInk(_ view: UIView) -> Bool {
    view is PenInput
}

/// Gives the pen a color.
struct ColorButton: View {
    let color: PenColor
    let choices: ToolChoices

    private var isOn: Bool { choices.penColor == color.hex }

    var body: some View {
        Button {
            choices.penColor = color.hex
        } label: {
            InkDot(hex: color.hex, size: 22)
                .overlay {
                    if isOn {
                        Circle().stroke(Color.toolAccent, lineWidth: 2).frame(width: 29, height: 29)
                    }
                }
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverEffect()
        .accessibilityLabel(color.name)
        .accessibilityAddTraits(selectedTraits(isOn))
        .accessibilityShowsLargeContentViewer { Text(color.name) }
    }
}

/// Gives the pen a thickness.
struct ThicknessButton: View {
    let thickness: PenThickness
    let choices: ToolChoices

    private var isOn: Bool { choices.penMillimeters == thickness.millimeters }

    var body: some View {
        Button {
            choices.setPenThickness(thickness.millimeters)
        } label: {
            // Thicker than the ink itself, so that the three are easy to tell apart.
            Capsule()
                .fill(lineColor)
                .frame(width: 20, height: max(1.5, thickness.millimeters * 5))
                .frame(width: 44, height: 44)
                .selectedTool(isOn)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverEffect()
        .accessibilityLabel(thickness.name)
        .accessibilityValue(inWords(thickness.millimeters))
        .accessibilityAddTraits(selectedTraits(isOn))
        .accessibilityShowsLargeContentViewer { Text("\(thickness.name), \(shown(thickness.millimeters))") }
    }

    private var lineColor: Color {
        if isOn {
            return .toolAccent
        } else {
            return .toolLabel
        }
    }
}

struct ToolDivider: View {
    let isColumn: Bool

    var body: some View {
        if isColumn {
            Rectangle().fill(Color.toolLine).frame(width: 24, height: 1).padding(.vertical, 5)
        } else {
            Rectangle().fill(Color.toolLine).frame(width: 1, height: 24).padding(.horizontal, 6)
        }
    }
}

/// A spot of ink. The thin edge keeps black ink visible in the dark.
struct InkDot: View {
    let hex: String
    let size: Double

    var body: some View {
        Circle()
            .fill(Color(ink: hex))
            .stroke(Color.toolEdge, lineWidth: 1)
            .frame(width: size, height: size)
    }
}

func selectedTraits(_ isOn: Bool) -> AccessibilityTraits {
    if isOn {
        return .isSelected
    } else {
        return []
    }
}

/// "0.5 mm", as the pen's menu shows it.
func shown(_ millimeters: Double) -> String {
    "\(millimeters.formatted(.number.precision(.fractionLength(1)))) mm"
}

/// "0.5 millimeters", for VoiceOver.
func inWords(_ millimeters: Double) -> String {
    "\(millimeters.formatted(.number.precision(.fractionLength(1)))) millimeters"
}
