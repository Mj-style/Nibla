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
        .asTheTestsAsk()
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
    /// Tests of the app can't make its window narrow or reliably turn on the dark, so they ask
    /// for both here. None of this is in the app for a real iPad.
    @ViewBuilder fileprivate func asTheTestsAsk() -> some View {
        #if targetEnvironment(simulator)
        let settings = UserDefaults.standard
        let width = settings.double(forKey: "toolbar.test-width")
        if width > 0 {
            frame(maxWidth: width)
        } else if settings.bool(forKey: "toolbar.test-dark") {
            preferredColorScheme(.dark)
        } else {
            self
        }
        #else
        self
        #endif
    }
}
