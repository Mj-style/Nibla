import NiblaCore
import SwiftUI

/// The front tab. There is only one, so there is no tab bar yet.
struct TabsView: View {
    let build: BuildInfo
    private let tabs: any TabList = OneTab()

    var body: some View {
        switch tabs.front {
        case .home:
            HomeView(build: build)
        case .page(let ref):
            PageScreen(build: build, folder: HomeView.libraryFolder, start: ThisPage(ref: ref))
        }
    }
}

/// The page a tab was left on.
private struct ThisPage: StartPage {
    let ref: PageRef
    func page(in library: Library) throws -> PageRef { ref }
}
