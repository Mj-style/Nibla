#if targetEnvironment(simulator)
import NiblaCore
import SwiftUI
import UIKit

/// Tests of the app can't make its window narrow, reliably turn on the dark, or do anything
/// while they write a stroke. So they ask for it here. None of this is in the app for a real iPad.
struct AsTheTestsAsk: ViewModifier {
    let choices: ToolChoices
    @State private var width = UserDefaults.standard.double(forKey: "toolbar.test-width")
    @State private var isChanged = false

    func body(content: Content) -> some View {
        content
            .frame(maxWidth: widest)
            .preferredColorScheme(scheme)
            .onAppear(perform: makeCompact)
            .onChange(of: choices.isPageBusy) {
                if choices.isPageBusy, !isChanged {
                    isChanged = true
                    Task {
                        // By now the test is well on its way with the stroke.
                        try? await Task.sleep(for: .seconds(1))
                        changeDuringTheStroke()
                    }
                }
            }
    }

    private var widest: CGFloat? {
        if width > 0 {
            return width
        } else {
            return nil
        }
    }

    private var scheme: ColorScheme? {
        if UserDefaults.standard.bool(forKey: "toolbar.test-dark") {
            return .dark
        } else {
            return nil
        }
    }

    /// As if the window were narrow, where iPadOS shows a menu as a sheet.
    private func makeCompact() {
        guard UserDefaults.standard.bool(forKey: "toolbar.test-compact") else { return }
        for scene in UIApplication.shared.connectedScenes {
            for window in (scene as? UIWindowScene)?.windows ?? [] {
                window.traitOverrides.horizontalSizeClass = .compact
            }
        }
    }

    /// What the other hand does, or a window that gets another size.
    private func changeDuringTheStroke() {
        let change = UserDefaults.standard.string(forKey: "toolbar.test-during-stroke") ?? ""
        if change == "hide" {
            choices.hide()
        } else if change == "narrow" {
            width = 320
        } else if change == "turn" {
            for scene in UIApplication.shared.connectedScenes {
                (scene as? UIWindowScene)?.requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight)) { error in
                    print("the iPad can't turn: \(error)")
                }
            }
        } else if let place = ToolPlace(rawValue: change) {
            choices.place = place
        }
    }
}
#endif
