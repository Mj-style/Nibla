import SwiftUI

/// Placeholder screen for version 1. The real design waits for the look and feel answers.
struct ContentView: View {
    let build: BuildInfo

    var body: some View {
        VStack(spacing: 8) {
            Text("Nibla")
                .font(.largeTitle)
                .accessibilityIdentifier("app-name")
            Text("Version \(build.version)")
                .accessibilityIdentifier("version")
            Text("Build \(build.commit)")
                .font(.footnote.monospaced())
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("commit")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
