import Foundation
import Observation

/// One page, open on screen and kept by the core.
@MainActor @Observable
public final class OpenPage: InkTarget {
    public private(set) var strokes: [Stroke] = []
    /// The page's lines of math, for the math part.
    public private(set) var mathLines: [Entry] = []
    public private(set) var status = "Opening"
    public private(set) var isOpen = false
    public private(set) var canEdit = false
    /// The last try to open the page failed. `open` tries again.
    public private(set) var hasFailed = false
    public private(set) var size = PageSize.letter
    public private(set) var paper = PaperSource.unknown

    private let folder: URL
    private let start: any StartPage
    private var library: Library?
    private var id = UUID()
    private var isOpening = false
    private var saving: Task<Void, Never>?
    private var saveAgain = false
    /// What went wrong, if something did. It stays on screen.
    private var problem: String?
    /// Ink the core handed back that isn't in a file yet.
    private var unkept: [KeptInk.Edit] = []
    private var kept: KeptInk?

    /// `folder` holds the library. `start` says which of its pages to show.
    public init(folder: URL, start: any StartPage = FirstPage()) {
        self.folder = folder
        self.start = start
    }

    /// Opens the page. After a failure, calling it again tries again.
    public func open() async {
        guard !isOpen, !isOpening else { return }
        isOpening = true
        defer { isOpening = false }
        status = "Opening"
        hasFailed = false
        do {
            let folder = self.folder
            let start = self.start
            let loaded = try await offMain { try load(folder: folder, start: start) }
            library = loaded.library
            id = loaded.page
            kept = loaded.kept
            size = loaded.size
            paper = loaded.paper
            strokes = loaded.strokes
            mathLines = loaded.mathLines
            for stroke in loaded.keptStrokes {
                show(stroke)
            }
            isOpen = true
            canEdit = !loaded.isNewer
            if loaded.isNewer {
                problem = "Made by a newer Nibla, so it can be read but not changed"
            } else if !loaded.keptStrokes.isEmpty {
                problem = "Some ink couldn't be put on the page. It is kept on this iPad."
            }
            status = problem ?? "Saved"
        } catch {
            hasFailed = true
            status = "Couldn't open the page: \(words(for: error))"
        }
    }

    public func send(_ change: Change?) {
        guard canEdit, let library, let change else { return }
        library.change(page: id, changes: [change])
        Task { await save() }
    }

    public func finish(_ stroke: Stroke) {
        guard canEdit else { return }
        show(stroke)
    }

    /// Never let a refused stroke look saved.
    public func refused(_ error: any Error) {
        problem = "Nibla has a bug: \(words(for: error))"
        status = problem ?? status
    }

    /// Waits until everything is on the disk, and says on screen if that fails.
    public func save() async {
        // A page that may only be read has nothing to save, and keeps saying why.
        guard canEdit, let library else { return }
        saveAgain = true
        // One wait at a time is enough. The one that is running goes round again.
        if let saving {
            await saving.value
            return
        }
        let task = Task { await keepSaving(library) }
        saving = task
        await task.value
    }

    private func keepSaving(_ library: Library) async {
        while saveAgain {
            saveAgain = false
            status = "Saving"
            do {
                try await offMain { try library.save() }
                try keepRejected(library)
                status = problem ?? "Saved"
            } catch {
                // The core keeps the ink and tries again by itself. This finds out when it worked.
                status = "Not saved yet: \(words(for: error))"
                saveAgain = true
                try? await Task.sleep(for: .seconds(1))
            }
        }
        // Nothing waits between the last check above and here, so no call is missed.
        saving = nil
    }

    /// Saves once, for when the app is about to be paused. Unlike `save`, it never waits to
    /// try again. If it fails, the ink stays in memory, and the core tries again later.
    public func flush() async {
        guard canEdit, let library else { return }
        do {
            try await offMain { try library.save() }
            try keepRejected(library)
        } catch {
            status = "Not saved yet: \(words(for: error))"
        }
    }

    /// Takes the changes the core couldn't make, shows their ink and writes it to files.
    /// It writes on the main thread, so that two writes can't pass each other. It only
    /// happens after a bug, and a stroke is small.
    private func keepRejected(_ library: Library) throws {
        var why: String?
        for rejected in library.takeRejected() {
            why = words(for: rejected.why)
            for change in rejected.changes {
                take(change)
            }
        }
        if let why {
            problem = "Nibla has a bug: \(why)"
        }
        if unkept.isEmpty {
            return
        }
        try kept?.apply(unkept)
        unkept = []
        if let shown = problem, !shown.hasSuffix(keptNote) {
            problem = "\(shown). \(keptNote)"
        }
    }

    private func take(_ change: Change) {
        switch change {
        case .add(_, let entry, _):
            keep(entry)
        case .replace(_, let entry):
            keep(entry)
        case .remove(_, let id):
            strokes.removeAll { $0.id == id }
            unkept.append(.forget(id))
        case .set:
            break
        }
    }

    private func keep(_ entry: Entry) {
        guard let id = entry.id() else { return }
        unkept.append(.keep(id, json: entry.json()))
        if let stroke = try? entry.stroke() {
            show(stroke)
        }
    }

    /// Adds a stroke, or swaps in a newer version of it.
    private func show(_ stroke: Stroke) {
        if let index = strokes.firstIndex(where: { $0.id == stroke.id }) {
            strokes[index] = stroke
        } else {
            strokes.append(stroke)
        }
    }

    private func words(for error: any Error) -> String {
        if let error = error as? NiblaError {
            return describe(error: error)
        }
        return error.localizedDescription
    }
}

private let keptNote = "The ink is kept on this iPad."

/// What opening a page reads from the disk.
private struct Loaded: Sendable {
    let library: Library
    let page: UUID
    let kept: KeptInk
    let isNewer: Bool
    let size: PageSize
    let paper: PaperSource
    let strokes: [Stroke]
    let mathLines: [Entry]
    let keptStrokes: [Stroke]
}

private func load(folder: URL, start: any StartPage) throws -> Loaded {
    let library = try Library.open(folder: folder.path)
    let ref = try start.page(in: library)
    let page = try library.page(id: ref.page)
    let kept = KeptInk(folder: folder.appendingPathComponent("kept ink").appendingPathComponent(page.id().uuidString))
    var strokes: [Stroke] = []
    if page.isNewer() {
        strokes = readableStrokes(of: page)
    } else {
        for entry in page.list(list: .items) where entry.kind() == "stroke" {
            strokes.append(try entry.stroke())
        }
    }
    return Loaded(
        library: library, page: page.id(), kept: kept, isNewer: page.isNewer(),
        size: PageSize.of(page.field(name: "size")), paper: PaperSource.of(page.field(name: "paper")),
        strokes: strokes, mathLines: page.mathLines, keptStrokes: try kept.strokes())
}

/// The core lists nothing on a newer page, so this reads what it can from the page itself.
private func readableStrokes(of page: Page) -> [Stroke] {
    guard let whole = try? JSONSerialization.jsonObject(with: Data(page.json().utf8)) as? [String: Any],
        let items = whole["items"] as? [[String: Any]]
    else {
        return []
    }
    var strokes: [Stroke] = []
    for item in items {
        if item["kind"] as? String != "stroke" {
            continue
        }
        // A stroke this version can't read is left out. The status says the page is newer.
        if let data = try? JSONSerialization.data(withJSONObject: item),
            let entry = try? Entry.parse(json: String(decoding: data, as: UTF8.self)),
            let stroke = try? entry.stroke()
        {
            strokes.append(stroke)
        }
    }
    return strokes
}
