import NiblaCore
import SwiftUI

/// The page with the tools beside it: along the top, or down a side.
struct ToolsAround<Page: View>: View {
    static var area: String { "tools area" }

    private let choices: ToolChoices
    private let page: Page
    @State private var size = CGSize.zero
    /// Each number is another page view.
    @State private var round = 0

    init(tools: PlainTools, @ViewBuilder page: () -> Page) {
        choices = tools.choices
        self.page = page()
    }

    var body: some View {
        ToolsLayout(place: choices.shown.side) {
            // The stack makes one view of whatever the page screen shows.
            VStack(spacing: 8) { page }
                .id(round)
                // The old page view must not stay to fade out, or the stroke would go on there.
                .transition(.identity)
            ZStack {
                if choices.shown.isHidden {
                    ShowToolsButton(choices: choices)
                } else {
                    ToolRow(choices: choices, area: Self.area, areaWidth: size.width)
                }
            }
            .accessibilityElement(children: .contain)
            // VoiceOver reads the tools before the page, as they look.
            .accessibilitySortPriority(1)
        }
        .background { PageWatch(choices: choices, isPage: takesInk) }
        .coordinateSpace(.named(Self.area))
        .onGeometryChange(for: CGSize.self) { $0.size } action: { sizeChanged(to: $0) }
        .asTheTestsAsk(choices)
    }

    /// A window that gets another size moves the page, and nothing can hold that back. So a
    /// stroke that is being written ends there, with all its ink: a page view that goes away
    /// saves what it has. Without this, the rest of the stroke would be bent.
    private func sizeChanged(to new: CGSize) {
        if size != .zero, size != new, choices.isPageBusy {
            round += 1
        }
        size = new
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
