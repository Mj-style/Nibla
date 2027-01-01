import NiblaCore
import SwiftUI

/// One page, with what is known about it: how many strokes it has and whether they are saved.
struct PageScreen: View {
    let build: BuildInfo
    @State private var page: OpenPage
    @State private var tools = PlainTools()
    @State private var backgroundSaving = BackgroundSaving()
    @Environment(\.scenePhase) private var scenePhase

    init(build: BuildInfo, folder: URL, start: any StartPage) {
        self.build = build
        _page = State(initialValue: OpenPage(folder: folder, start: start))
    }

    var body: some View {
        VStack(spacing: 8) {
            Text("Nibla")
                .font(.title)
                .accessibilityIdentifier("app-name")
                .frame(maxWidth: .infinity, minHeight: 44)
                .overlay(alignment: .trailing) { SettingsButton() }
            HStack(spacing: 24) {
                Text(page.strokes.count == 1 ? "1 stroke" : "\(page.strokes.count) strokes")
                    .accessibilityIdentifier("strokes")
                    .layoutPriority(1)
                Text(page.status)
                    .minimumScaleFactor(0.5)
                    .accessibilityIdentifier("status")
            }
            .lineLimit(statusLines)
            ToolsAround(tools: tools) {
                if page.isOpen {
                    InkCanvas(page: page, tools: tools, paper: painter(for: page.paper))
                        .aspectRatio(CGSize(width: page.size.width, height: page.size.height), contentMode: .fit)
                        .overlay { MathMarks(lines: page.mathLines) }
                        .border(.secondary)
                } else {
                    Spacer()
                    if page.hasFailed {
                        Button("Try again") {
                            Task { await page.open() }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.large)
                    }
                    Spacer()
                }
            }
            HStack(spacing: 24) {
                Text("Version \(build.version)")
                    .accessibilityIdentifier("version")
                Text("Build \(build.commit)")
                    .font(.footnote.monospaced())
                    .accessibilityIdentifier("commit")
            }
            .foregroundStyle(.secondary)
        }
        .padding()
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task { await page.open() }
        .onChange(of: scenePhase) {
            if scenePhase == .background {
                backgroundSaving.save(page)
            } else if scenePhase == .active, page.hasFailed {
                // What stopped it, such as a full iPad, may be fixed now.
                Task { await page.open() }
            }
        }
    }

    /// Saving changes the words during a stroke. A second line would push the page down under
    /// the pen, so they stay on one. Why a page didn't open may take as many as it needs.
    private var statusLines: Int? {
        if page.isOpen {
            return 1
        } else {
            return nil
        }
    }
}
