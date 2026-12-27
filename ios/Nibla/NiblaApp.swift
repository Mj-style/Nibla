import SwiftUI

@main
struct NiblaApp: App {
    var body: some Scene {
        WindowGroup {
            ContentView(build: BuildInfo(info: Bundle.main.infoDictionary ?? [:]))
        }
    }
}
