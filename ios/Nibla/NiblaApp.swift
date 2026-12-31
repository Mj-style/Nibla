import SwiftUI

@main
struct NiblaApp: App {
    var body: some Scene {
        WindowGroup {
            TabsView(build: BuildInfo(info: Bundle.main.infoDictionary ?? [:]))
        }
    }
}
