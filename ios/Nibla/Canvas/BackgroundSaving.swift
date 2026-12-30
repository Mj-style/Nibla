import NiblaCore
import UIKit

/// iPadOS pauses an app soon after it leaves the screen. This asks for time to finish saving.
@MainActor
final class BackgroundSaving {
    private var leaving = 0
    private var background = UIBackgroundTaskIdentifier.invalid

    func save(_ page: OpenPage) {
        leaving += 1
        if background == .invalid {
            background = UIApplication.shared.beginBackgroundTask { [weak self] in self?.end() }
        }
        Task {
            await page.flush()
            // The writer may have come back, written more and left again in the meantime.
            leaving -= 1
            if leaving == 0 {
                end()
            }
        }
    }

    private func end() {
        UIApplication.shared.endBackgroundTask(background)
        background = .invalid
    }
}
