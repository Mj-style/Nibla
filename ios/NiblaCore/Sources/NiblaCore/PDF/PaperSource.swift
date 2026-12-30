public enum PaperSource: Equatable, Sendable {
    case plain(color: String)
    case file(fingerprint: String, page: Int)
    case unknown
    public static func of(_ json: String?) -> PaperSource { .plain(color: "") }
}
