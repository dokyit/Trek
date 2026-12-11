import Foundation

/// One thread on this phone: its row, its transcript, and what the provider needs to carry the
/// conversation on.
nonisolated struct PhoneThread: Codable, Sendable {
    var summary: ThreadSummary
    var items: [TItem] = []
    /// The newest item's seq.
    var seq: Int64 = 0
    /// Items made so far (for ids: `i<n>`).
    var counter: Int = 0
    /// Each answer's content as the provider sent it (Anthropic's blocks, thinking and its
    /// signature included), by item id, as JSON: sent back unchanged on the next turn.
    var raw: [String: String] = [:]
    /// The pictures sent with each message, by item id: file names in the thread's folder.
    var pictures: [String: [String]] = [:]
    /// The seq at which the transcript was last cut (undo, retry, rewind): a subscribe from before
    /// it gets the whole transcript again.
    var rewritten: Int64? = nil
    /// The tool each tool row stands for (its id, name and input), by item id.
    var calls: [String: PhoneToolCall] = [:]
    /// Which round of a turn (one answer from the provider) each item came from, by item id: the
    /// answer's words, thinking and calls go back together, its `raw` under the round's id.
    var rounds: [String: String] = [:]

    init(summary: ThreadSummary) { self.summary = summary }

    private enum CodingKeys: String, CodingKey { case summary, items, seq, counter, raw, pictures, rewritten, calls, rounds }

    /// A thread saved before tools (no `calls`, `rounds`) still reads.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        summary = try c.decode(ThreadSummary.self, forKey: .summary)
        items = try c.decodeIfPresent([TItem].self, forKey: .items) ?? []
        seq = try c.decodeIfPresent(Int64.self, forKey: .seq) ?? 0
        counter = try c.decodeIfPresent(Int.self, forKey: .counter) ?? 0
        raw = try c.decodeIfPresent([String: String].self, forKey: .raw) ?? [:]
        pictures = try c.decodeIfPresent([String: [String]].self, forKey: .pictures) ?? [:]
        rewritten = try c.decodeIfPresent(Int64.self, forKey: .rewritten)
        calls = try c.decodeIfPresent([String: PhoneToolCall].self, forKey: .calls) ?? [:]
        rounds = try c.decodeIfPresent([String: String].self, forKey: .rounds) ?? [:]
    }
}

/// The phone's threads on disk: a folder each under Application Support/PhoneThreads, holding
/// `thread.json` and the pictures sent in it. Written whole after each change (they're small).
nonisolated struct PhoneStore: Sendable {
    let root: URL

    init(root: URL? = nil) {
        self.root = root ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("PhoneThreads", isDirectory: true)
    }

    func folder(_ tid: String) -> URL { root.appendingPathComponent(tid, isDirectory: true) }

    func loadAll() -> [PhoneThread] {
        let dirs = (try? FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? []
        return dirs.compactMap { dir in
            guard let data = try? Data(contentsOf: dir.appendingPathComponent("thread.json")) else { return nil }
            return try? JSONDecoder().decode(PhoneThread.self, from: data)
        }
    }

    /// False when it couldn't be written (the reason is logged).
    @discardableResult
    func save(_ thread: PhoneThread) -> Bool {
        let dir = folder(thread.summary.id)
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let data = try JSONEncoder().encode(thread)
            try data.write(to: dir.appendingPathComponent("thread.json"), options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
            return true
        } catch {
            protocolLog.error("phone thread not saved: \(error.localizedDescription, privacy: .public)")
            return false
        }
    }

    /// Keeps a picture sent in `tid`, returning its file name.
    func keepPicture(_ data: Data, mime: String, in tid: String) -> String? {
        let ext = mime == "image/png" ? "png" : mime == "image/gif" ? "gif" : mime == "image/webp" ? "webp" : "jpg"
        let name = "\(UUID().uuidString).\(ext)"
        let dir = folder(tid)
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            try data.write(to: dir.appendingPathComponent(name), options: .atomic)
            return name
        } catch {
            return nil
        }
    }

    func picture(_ name: String, in tid: String) -> Data? {
        try? Data(contentsOf: folder(tid).appendingPathComponent(name))
    }

    /// The phone's notes, all in one file beside the threads' folders.
    var notesFile: URL { root.deletingLastPathComponent().appendingPathComponent("PhoneNotes.json") }

    func loadNotes() -> [Note] {
        guard let data = try? Data(contentsOf: notesFile) else { return [] }
        return (try? JSONDecoder().decode([Note].self, from: data)) ?? []
    }

    /// False when they couldn't be written (the reason is logged).
    @discardableResult
    func saveNotes(_ notes: [Note]) -> Bool {
        do {
            try FileManager.default.createDirectory(at: notesFile.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONEncoder().encode(notes).write(to: notesFile, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
            return true
        } catch {
            protocolLog.error("phone notes not saved: \(error.localizedDescription, privacy: .public)")
            return false
        }
    }

    func delete(_ tid: String) {
        try? FileManager.default.removeItem(at: folder(tid))
    }
}
