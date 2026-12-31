import NiblaCore
import SwiftUI

/// What the app opens with. There is no Home screen yet, so it is the first page.
struct HomeView: View {
    static let libraryFolder = URL.applicationSupportDirectory.appending(path: "Library", directoryHint: .isDirectory)

    let build: BuildInfo

    var body: some View {
        PageScreen(build: build, folder: Self.libraryFolder, start: FirstPage())
    }
}
