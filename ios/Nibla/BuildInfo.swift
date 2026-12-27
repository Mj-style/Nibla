/// Which build is running. Shown on screen so that a rollback can be checked by eye.
struct BuildInfo {
    let version: String
    let commit: String

    init(info: [String: Any]) {
        version = info["CFBundleShortVersionString"] as? String ?? "unknown"
        commit = info["NiblaCommit"] as? String ?? "unknown"
    }
}
