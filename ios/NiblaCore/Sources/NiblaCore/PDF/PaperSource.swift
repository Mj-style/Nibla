/// What lies under the ink, read from a page's `paper` field.
public enum PaperSource: Equatable, Sendable {
    case plain(color: String)
    /// A page of a stored PDF or image. Pages are counted from 1.
    case file(fingerprint: String, page: Int)
    /// From a newer Nibla, or unreadable.
    case unknown

    public static func of(_ json: String?) -> PaperSource {
        guard let fields = object(json), let kind = fields["kind"] as? String else { return .unknown }
        if kind == "plain", let color = fields["color"] as? String {
            return .plain(color: color)
        }
        if kind == "file", let file = fields["file"] as? String, let page = fields["page"] as? Int {
            return .file(fingerprint: file, page: page)
        }
        return .unknown
    }
}
