import Foundation

/// Ink that couldn't be put on its page, one file for each stroke, so that it survives
/// closing the app.
struct KeptInk: Sendable {
    enum Edit {
        case keep(UUID, json: String)
        case forget(UUID)
    }

    let folder: URL

    private func file(_ id: UUID) -> URL {
        folder.appendingPathComponent("\(id.uuidString).json")
    }

    func apply(_ edits: [Edit]) throws {
        for edit in edits {
            switch edit {
            case .keep(let id, let json):
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                // Atomic, so that a crash leaves the old file or the new one, never half of one.
                try Data(json.utf8).write(to: file(id), options: .atomic)
            case .forget(let id):
                if FileManager.default.fileExists(atPath: file(id).path) {
                    try FileManager.default.removeItem(at: file(id))
                }
            }
        }
    }

    /// The kept strokes, oldest first. A file that isn't a stroke stays where it is.
    func strokes() throws -> [Stroke] {
        if !FileManager.default.fileExists(atPath: folder.path) {
            return []
        }
        var strokes: [Stroke] = []
        for file in try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) {
            if let json = try? String(contentsOf: file, encoding: .utf8),
                let stroke = try? Entry.parse(json: json).stroke()
            {
                strokes.append(stroke)
            }
        }
        return strokes.sorted { $0.start < $1.start }
    }
}
