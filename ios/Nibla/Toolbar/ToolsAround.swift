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
        .coordinateSpace(.named(Self.area))
        .onGeometryChange(for: Double.self) { $0.size.width } action: { width = $0 }
        .frame(maxWidth: widest)
    }

    /// "Show tools" is always at the top, so hidden tools leave the page its full width.
    private var place: ToolPlace {
        if choices.isHidden {
            return .top
        } else {
            return choices.place
        }
    }

    /// Tests of the app can't make its window narrow, so they ask for a narrow area instead.
    private var widest: Double {
        #if DEBUG
        let test = UserDefaults.standard.double(forKey: "toolbar.test-width")
        if test > 0 {
            return test
        }
        #endif
        return .infinity
    }
}
