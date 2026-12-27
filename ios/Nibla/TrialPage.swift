import NiblaCore
import SwiftUI

/// The one page on the trial screen, kept by the core. The pen (version 2) and the
/// home page (version 5) will replace this.
@MainActor @Observable
final class TrialPage {
    /// The finished strokes, back to front.
    private(set) var strokes: [Stroke] = []
    private(set) var status = "Opening"
    private(set) var isOpen = false

    private var library: Library?
    private var page = UUID()
    private var saving = false
    private var saveAgain = false
    private var bug: String?
    private var leaving = 0
    private var background = UIBackgroundTaskIdentifier.invalid

    /// US Letter, in points.
    static let size = CGSize(width: 612, height: 792)

    func open() async {
        guard !isOpen else { return }
        do {
            let (library, page, strokes) = try await offMain {
                // Kept apart from "Library", so that trial scribbles never end up among real notes.
                let folder = URL.applicationSupportDirectory.appending(path: "Trial library").path(percentEncoded: false)
                let library = try Library.open(folder: folder)
                if let notebook = try library.contents(folder: nil).first,
                    let page = try library.pages(notebook: notebook.id).first
                {
                    let page = try library.page(id: page.id)
                    return (library, page.id(), try page.list(list: .items).map { try $0.stroke() })
                }
                let blank = try Page.blank(
                    size: #"{"width":61200,"height":79200}"#,
                    paper: ##"{"kind":"plain","color":"#ffffffff","pattern":"blank"}"##)
                _ = try library.newNotebook(name: "Trial", color: nil, parent: nil, pages: [blank])
                return (library, blank.id(), [])
            }
            (self.library, self.page, self.strokes) = (library, page, strokes)
            isOpen = true
            status = "Saved"
        } catch {
            status = "Couldn't open the page: \(words(for: error))"
        }
    }

    /// Sends part of a stroke, or all of it, to be saved. Returns at once.
    func send(_ change: Change?) {
        guard let library, let change else { return }
        library.change(page: page, changes: [change])
        Task { await save() }
    }

    func finish(_ stroke: Stroke) {
        strokes.append(stroke)
    }

    /// The core refused a stroke, which only a bug can cause. Never let it look saved.
    func refused(_ error: any Error) {
        bug = words(for: error)
        status = "Nibla has a bug: \(words(for: error))"
    }

    /// Waits until everything is on the disk, and says on screen if that fails.
    func save() async {
        guard let library else { return }
        // One wait at a time is enough. The one that is running goes round again.
        saveAgain = true
        guard !saving else { return }
        saving = true
        defer { saving = false }
        while saveAgain {
            saveAgain = false
            status = "Saving"
            do {
                try await offMain { try library.save() }
                status = "Saved"
            } catch {
                // The core keeps the ink and tries again by itself. This finds out when it worked.
                status = "Not saved yet: \(words(for: error))"
                saveAgain = true
                try? await Task.sleep(for: .seconds(1))
            }
        }
        for rejected in library.takeRejected() {
            refused(rejected.why)
        }
        if let bug { status = "Nibla has a bug: \(bug)" }
    }

    /// iPadOS pauses an app soon after it leaves the screen. This asks for time to finish saving.
    func saveInBackground() {
        guard let library else { return }
        leaving += 1
        if background == .invalid {
            background = UIApplication.shared.beginBackgroundTask { [weak self] in self?.endBackgroundTask() }
        }
        Task {
            // Not `save` above, which returns at once if it is already waiting. If this fails,
            // the ink stays in memory, and the core tries again when the app is back.
            try? await offMain { try library.save() }
            // The writer may have come back, written more and left again in the meantime.
            leaving -= 1
            if leaving == 0 { endBackgroundTask() }
        }
    }

    private func endBackgroundTask() {
        UIApplication.shared.endBackgroundTask(background)
        background = .invalid
    }

    private func words(for error: any Error) -> String {
        (error as? NiblaError).map { describe(error: $0) } ?? error.localizedDescription
    }
}
