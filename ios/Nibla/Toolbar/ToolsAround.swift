import NiblaCore
import SwiftUI

/// The page with the tools beside it: along the top, or down a side.
struct ToolsAround<Page: View>: View {
    static var area: String { "tools area" }

    private let choices: ToolChoices
    private let page: Page
    @State private var width = 0.0

    init(tools: PlainTools, @ViewBuilder page: () -> Page) {
        choices = tools.choices
        self.page = page()
    }

    var body: some View {
        ToolsLayout(place: place) {
            // The stack makes one view of whatever the page screen shows.
            VStack(spacing: 8) { page }
            ZStack {
                if choices.isHidden {
                    ShowToolsButton(choices: choices)
                } else {
                    ToolRow(choices: choices, area: Self.area, areaWidth: width)
                }
            }
            .accessibilityElement(children: .contain)
            // VoiceOver reads the tools before the page, as they look.
            .accessibilitySortPriority(1)
        }
        .background { PageWatch(choices: choices) { view in view is PenInput } }
        .coordinateSpace(.named(Self.area))
        .onGeometryChange(for: Double.self) { $0.size.width } action: { width = $0 }
        .asTheTestsAsk(choices)
    }

    /// "Show tools" is always at the top, so hidden tools leave the page its full width.
    private var place: ToolPlace {
        if choices.isHidden {
            return .top
        } else {
            return choices.place
        }
    }
}

extension View {
    @ViewBuilder fileprivate func asTheTestsAsk(_ choices: ToolChoices) -> some View {
        #if targetEnvironment(simulator)
        modifier(AsTheTestsAsk(choices: choices))
        #else
        self
        #endif
    }
}
