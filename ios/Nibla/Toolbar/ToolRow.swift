import NiblaCore
import SwiftUI

/// The grip, the tools, 4 colors, 3 widths and "Hide tools", in a row or a column.
struct ToolRow: View {
    let choices: ToolChoices
    /// The coordinate space the row can be dragged in, and how wide it is.
    let area: String
    let areaWidth: Double
    @GestureState private var dragged = CGSize.zero

    private var isColumn: Bool { choices.place != .top }

    var body: some View {
        line {
            ToolGrip(choices: choices)
                .gesture(drag)
            ViewThatFits(in: scrolls) {
                line { buttons }
                // Too many for a narrow window. The grip and "Hide tools" stay in reach.
                ScrollView(scrolls) {
                    line { buttons }
                }
                .scrollIndicators(.hidden)
            }
            divider
            hide
        }
        .padding(2)
        .toolSurface(isRaised: dragged != .zero)
        .offset(dragged)
        // Icons can't grow with the text and still fit. Holding one shows it large instead.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("tools")
        .accessibilityLabel("Tools")
    }

    // MARK: Parts

    @ViewBuilder private var buttons: some View {
        ForEach(Tool.allCases, id: \.self) { tool in
            ToolButton(choices: choices, tool: tool)
        }
        divider
        ForEach(PenColor.inRow) { color in
            ColorButton(color: color, choices: choices)
        }
        divider
        ForEach(PenThickness.inRow) { thickness in
            ThicknessButton(thickness: thickness, choices: choices)
        }
    }

    private var hide: some View {
        Button {
            choices.hide()
        } label: {
            Text(hideText)
                .font(.subheadline.weight(.medium))
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .foregroundStyle(Color.toolAccent)
                .padding(.horizontal, hideMargin)
                .frame(minWidth: 44, maxWidth: widestHide, minHeight: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .fixedSize(horizontal: !isColumn, vertical: false)
        .accessibilityLabel("Hide tools")
        .accessibilityShowsLargeContentViewer { Text("Hide tools") }
    }

    private var hideText: String {
        if isColumn {
            return "Hide"
        } else {
            return "Hide tools"
        }
    }

    private var hideMargin: Double {
        if isColumn {
            return 2
        } else {
            return 10
        }
    }

    private var widestHide: CGFloat? {
        if isColumn {
            return 44
        } else {
            return nil
        }
    }

    private var divider: some View {
        ToolDivider(isColumn: isColumn)
    }

    // MARK: Direction

    private var scrolls: Axis.Set {
        if isColumn {
            return .vertical
        } else {
            return .horizontal
        }
    }

    /// A row at the top and a column at a side.
    private func line<Parts: View>(@ViewBuilder _ parts: () -> Parts) -> some View {
        let layout: AnyLayout
        if isColumn {
            layout = AnyLayout(VStackLayout(spacing: 0))
        } else {
            layout = AnyLayout(HStackLayout(spacing: 0))
        }
        return layout { parts() }
    }

    // MARK: Moving

    private var drag: some Gesture {
        DragGesture(minimumDistance: 6, coordinateSpace: .named(area))
            // iPadOS can end a drag without a word. This then goes back to zero by itself.
            .updating($dragged) { value, dragged, _ in dragged = value.translation }
            .onEnded { value in
                choices.place = .whereLetGo(x: value.location.x, width: areaWidth)
            }
    }
}

/// Drag it to move the tools. A tap offers the same places, for anyone who can't drag.
private struct ToolGrip: View {
    let choices: ToolChoices
    @State private var showsPlaces = false

    var body: some View {
        dots
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .onTapGesture { showsPlaces = true }
            .hoverEffect()
            .accessibilityElement()
            .accessibilityLabel("Move tools")
            .accessibilityValue(name(of: choices.place))
            .accessibilityHint("Offers the other places")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { showsPlaces = true }
            .confirmationDialog("Move tools", isPresented: $showsPlaces) {
                ForEach(ToolPlace.allCases, id: \.self) { place in
                    if place != choices.place {
                        Button("Move to the \(name(of: place).lowercased())") {
                            choices.place = place
                        }
                    }
                }
            }
    }

    private var dots: some View {
        let layout: AnyLayout
        if choices.place == .top {
            layout = AnyLayout(HStackLayout(spacing: 4))
        } else {
            layout = AnyLayout(VStackLayout(spacing: 4))
        }
        return layout {
            threeDots
            threeDots
        }
    }

    private var threeDots: some View {
        let layout: AnyLayout
        if choices.place == .top {
            layout = AnyLayout(VStackLayout(spacing: 4))
        } else {
            layout = AnyLayout(HStackLayout(spacing: 4))
        }
        return layout {
            ForEach(0..<3, id: \.self) { _ in
                Circle().fill(Color.toolLabel2).frame(width: 3, height: 3)
            }
        }
    }

    private func name(of place: ToolPlace) -> String {
        switch place {
        case .top: "Top"
        case .left: "Left side"
        case .right: "Right side"
        }
    }
}

/// Brings hidden tools back. It always has words, because an icon would have to be learned.
struct ShowToolsButton: View {
    let choices: ToolChoices

    var body: some View {
        Button {
            choices.isHidden = false
        } label: {
            HStack(spacing: 8) {
                InkDot(hex: choices.penColor, size: 14)
                Text("Show tools")
                    .font(.subheadline.weight(.medium))
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                    .foregroundStyle(Color.toolAccent)
            }
            .padding(.horizontal, 16)
            .frame(minHeight: 44)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .toolSurface(isRaised: false)
        .accessibilityLabel("Show tools")
    }
}
