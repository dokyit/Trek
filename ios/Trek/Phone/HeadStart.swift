import Foundation

// What this app gets ready while a message is typed, so Send finds it done
// (docs/PHONE_STANDALONE.md, "Ready before Send").

/// Lets something through once every 20 seconds for each key, however many letters are typed.
nonisolated struct TypingPace {
    static let every: TimeInterval = 20
    private var told: [String: Date] = [:]

    /// Whether `words` are a message being written: two letters of one, and not a command of Trek's.
    static func counts(_ words: String) -> Bool {
        words.trimmingCharacters(in: .whitespacesAndNewlines).count >= 2 && !words.hasPrefix("/")
    }

    mutating func due(_ key: String, now: Date = Date()) -> Bool {
        if let at = told[key], now.timeIntervalSince(at) < Self.every { return false }
        told = told.filter { now.timeIntervalSince($0.value) < Self.every }
        told[key] = now
        return true
    }
}

extension URLSession {
    /// Opens the connection a message to `url` will go on (its name looked up, TCP, TLS), and
    /// nothing else: a `HEAD` with no key and no words. A server on the user's own network is
    /// there at once, and is left alone.
    nonisolated func connect(to url: URL) {
        guard url.scheme == "https" else { return }
        var request = URLRequest(url: url, timeoutInterval: 10)
        request.httpMethod = "HEAD"
        dataTask(with: request).resume()
    }
}
