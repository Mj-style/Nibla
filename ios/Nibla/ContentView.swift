import SwiftUI

/// A plain trial screen: one page to scribble on, to check that ink survives closing
/// the app. The real design waits for the look and feel answers.
struct ContentView: View {
    let build: BuildInfo
    @State private var page = TrialPage()
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        VStack(spacing: 8) {
            Text("Nibla")
                .font(.title)
                .accessibilityIdentifier("app-name")
            HStack(spacing: 24) {
                Text(page.strokes.count == 1 ? "1 stroke" : "\(page.strokes.count) strokes")
                    .accessibilityIdentifier("strokes")
                Text(page.status)
                    .accessibilityIdentifier("status")
            }
            if page.isOpen {
                TrialCanvas(page: page)
                    .aspectRatio(TrialPage.size, contentMode: .fit)
                    .border(.secondary)
            } else {
                Spacer()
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
            if scenePhase == .background { page.saveInBackground() }
        }
    }
}
