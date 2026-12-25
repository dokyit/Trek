import Foundation

/// The repository's own files, for the tests that read them.
nonisolated enum RepoFiles {
    /// Its top: where this was compiled, or for a bundle built on another computer the checkout it's
    /// told (`TEST_RUNNER_TREK_SRC_ROOT=<checkout> xcodebuild test-without-building …`).
    static let root: URL = {
        let here = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        if FileManager.default.fileExists(atPath: here.path) { return here }
        return ProcessInfo.processInfo.environment["TREK_SRC_ROOT"].map { URL(filePath: $0) } ?? here
    }()
    static var ios: URL { root.appending(path: "ios") }
}
