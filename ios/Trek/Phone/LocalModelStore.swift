import Foundation
import Observation

/// Local models on this device: downloading them from Hugging Face (pinned revision, Wi-Fi only
/// unless the user allows cellular), where they're kept, how much room they take, deleting them.
/// They live in Application Support/LocalModels, excluded from iCloud Backup (they can always
/// be downloaded again).
@MainActor @Observable
final class LocalModelStore {
    static let shared = LocalModelStore()

    enum State: Equatable {
        case idle
        /// Waiting for Wi-Fi (or any network) to download.
        case waiting
        case downloading(done: Int64, total: Int64)
        case failed(String)
        case ready

        var isActive: Bool {
            switch self {
            case .waiting, .downloading: true
            default: false
            }
        }
    }

    private(set) var states: [String: State] = [:]
    /// Bytes on disk per downloaded model.
    private(set) var sizes: [String: Int64] = [:]
    /// Each model's download under way, and the id that marks it: a download stopped and started
    /// again is a new one, and the old one, still winding down, changes nothing of it.
    private var tasks: [String: (id: UUID, task: Task<Void, Never>)] = [:]

    /// Cellular downloads allowed (off: Wi-Fi only, the default).
    var allowCellular: Bool {
        didSet { UserDefaults.standard.set(allowCellular, forKey: Self.cellularKey) }
    }

    static let cellularKey = "localModels.allowCellular"
    /// Posted on the main queue when a model finishes downloading or is deleted: the phone's
    /// agents change.
    static let changed = Notification.Name("LocalModelsChanged")

    private let root: URL
    private let session: (_ cellular: Bool) -> URLSession

    init(root: URL = LocalModelStore.defaultRoot, session: ((_ cellular: Bool) -> URLSession)? = nil) {
        self.root = root
        self.allowCellular = UserDefaults.standard.bool(forKey: Self.cellularKey)
        self.session = session ?? { cellular in
            let c = URLSessionConfiguration.default
            c.allowsCellularAccess = cellular
            c.allowsExpensiveNetworkAccess = cellular
            c.allowsConstrainedNetworkAccess = cellular
            // Without Wi-Fi it waits for it, rather than failing.
            c.waitsForConnectivity = true
            c.timeoutIntervalForResource = 6 * 3600
            return URLSession(configuration: c)
        }
        refresh()
    }

    nonisolated static var defaultRoot: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("LocalModels", isDirectory: true)
    }

    nonisolated static func folder(_ id: String, root: URL = defaultRoot) -> URL {
        root.appendingPathComponent(id.replacingOccurrences(of: "/", with: "--"), isDirectory: true)
    }

    nonisolated static let marker = ".trek-complete"

    /// The catalogue's models whose download finished, read from disk (any thread).
    nonisolated static func downloadedModels(root: URL = defaultRoot) -> [LocalModel] {
        LocalModels.catalogue.filter { isDownloaded($0, root: root) }
            .sorted { $0.bytes < $1.bytes }
    }

    nonisolated static func isDownloaded(_ model: LocalModel, root: URL = defaultRoot) -> Bool {
        let mark = folder(model.id, root: root).appendingPathComponent(marker)
        return (try? String(contentsOf: mark, encoding: .utf8)) == model.revision
    }

    func state(_ model: LocalModel) -> State { states[model.id] ?? .idle }

    /// Reads what's on disk again.
    func refresh() {
        for m in LocalModels.catalogue where !(states[m.id]?.isActive ?? false) {
            if Self.isDownloaded(m, root: root) {
                states[m.id] = .ready
                sizes[m.id] = Self.size(of: Self.folder(m.id, root: root))
            } else {
                if states[m.id] == .ready { states[m.id] = .idle }
                sizes[m.id] = nil
            }
        }
    }

    /// What all downloaded models take.
    var totalSize: Int64 { sizes.values.reduce(0, +) }

    /// Free room on the device for downloads the user asked for.
    var freeSpace: Int64 {
        let home = URL(fileURLWithPath: NSHomeDirectory())
        let values = try? home.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage ?? 0
    }

    // MARK: Download

    func download(_ model: LocalModel) {
        guard tasks[model.id] == nil else { return }
        guard LocalModels.fits(model) else {
            states[model.id] = .failed("\(model.name) needs \(LocalModels.size(model.memoryNeeded)) of memory to run; this \(ThisDevice.noun) has \(LocalModels.size(LocalModels.memoryBudget)) for an app.")
            return
        }
        // Room for it and 1 GB to spare, less what's already downloaded.
        let have = Self.size(of: Self.folder(model.id, root: root).appendingPathComponent(".partial"))
        guard freeSpace - (model.bytes - have) > 1_000_000_000 else {
            states[model.id] = .failed("Not enough free storage: \(model.name) needs \(LocalModels.size(model.bytes)), and \(LocalModels.size(max(0, freeSpace - 1_000_000_000))) is free to use.")
            return
        }
        states[model.id] = .downloading(done: have, total: model.bytes)
        let cellular = allowCellular
        let id = UUID()
        let task = Task { [weak self] in
            await self?.fetch(model, cellular: cellular, id: id)
            if self?.tasks[model.id]?.id == id { self?.tasks[model.id] = nil }
        }
        tasks[model.id] = (id, task)
    }

    func cancel(_ model: LocalModel) {
        tasks[model.id]?.task.cancel()
        tasks[model.id] = nil
        states[model.id] = .idle
    }

    /// Whether download `id` is still `model`'s current one.
    private func owns(_ model: LocalModel, _ id: UUID) -> Bool { tasks[model.id]?.id == id }

    /// Sets `model`'s state for download `id`, unless another has taken over.
    private func set(_ model: LocalModel, _ id: UUID, _ state: State) {
        if owns(model, id) { states[model.id] = state }
    }

    /// Stops download `id` when it's no longer `model`'s current one: it writes nothing more.
    private func check(_ model: LocalModel, _ id: UUID) throws {
        try Task.checkCancellation()
        if !owns(model, id) { throw CancellationError() }
    }

    func delete(_ model: LocalModel) {
        cancel(model)
        try? FileManager.default.removeItem(at: Self.folder(model.id, root: root))
        states[model.id] = .idle
        sizes[model.id] = nil
        Task { await LocalModelRuntime.shared.unload(model.id) }
        NotificationCenter.default.post(name: Self.changed, object: model.id)
    }

    /// The files of `model` at its revision that MLX reads: weights, configuration, tokenizer and
    /// chat template. Not READMEs, pictures or other formats' weights.
    nonisolated static func wanted(_ path: String) -> Bool {
        guard !path.contains("/") else { return false }
        return [".safetensors", ".json", ".jinja", ".txt", ".model", ".tiktoken"].contains { path.hasSuffix($0) }
            && !path.hasPrefix("README")
    }

    private struct RemoteFile: Decodable { var type: String; var path: String; var size: Int64 }

    private func fetch(_ model: LocalModel, cellular: Bool, id: UUID) async {
        let session = session(cellular)
        let dir = Self.folder(model.id, root: root)
        let partial = dir.appendingPathComponent(".partial", isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: partial, withIntermediateDirectories: true)
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            var excluded = dir
            try? excluded.setResourceValues(values)

            let listURL = URL(string: "https://huggingface.co/api/models/\(model.id)/tree/\(model.revision)")!
            let (listData, listResponse) = try await session.data(from: listURL)
            guard (listResponse as? HTTPURLResponse)?.statusCode == 200 else {
                throw PhoneProviderError(message: "Hugging Face didn't list \(model.name)'s files (\((listResponse as? HTTPURLResponse)?.statusCode ?? 0)).")
            }
            let files = try JSONDecoder().decode([RemoteFile].self, from: listData).filter { $0.type == "file" && Self.wanted($0.path) }
            guard files.contains(where: { $0.path.hasSuffix(".safetensors") }) else {
                throw PhoneProviderError(message: "\(model.name) has no MLX weights at that revision.")
            }
            let total = files.reduce(0) { $0 + $1.size }
            var done: Int64 = files.reduce(0) { sum, f in
                let size = (try? FileManager.default.attributesOfItem(atPath: partial.appendingPathComponent(f.path).path)[.size] as? Int64) ?? 0
                return sum + (size == f.size ? f.size : 0)
            }
            try check(model, id)
            set(model, id, .downloading(done: done, total: total))
            for f in files {
                try check(model, id)
                let dest = partial.appendingPathComponent(f.path)
                if let size = try? FileManager.default.attributesOfItem(atPath: dest.path)[.size] as? Int64, size == f.size { continue }
                let url = URL(string: "https://huggingface.co/\(model.id)/resolve/\(model.revision)/\(f.path)")!
                let base = done
                let progress = DownloadProgress { [weak self] written in
                    Task { @MainActor in
                        guard let self, self.states[model.id]?.isActive == true else { return }
                        self.set(model, id, .downloading(done: base + written, total: total))
                    }
                } waiting: { [weak self] in
                    Task { @MainActor in self?.set(model, id, .waiting) }
                }
                let (tmp, response) = try await session.download(for: URLRequest(url: url), delegate: progress)
                guard (response as? HTTPURLResponse)?.statusCode == 200 else {
                    try? FileManager.default.removeItem(at: tmp)
                    throw PhoneProviderError(message: "Hugging Face answered \((response as? HTTPURLResponse)?.statusCode ?? 0) for \(f.path).")
                }
                let got = (try? FileManager.default.attributesOfItem(atPath: tmp.path)[.size] as? Int64) ?? 0
                guard got == f.size else {
                    try? FileManager.default.removeItem(at: tmp)
                    throw PhoneProviderError(message: "\(f.path) arrived incomplete. Try again.")
                }
                do { try check(model, id) } catch {
                    try? FileManager.default.removeItem(at: tmp)
                    throw error
                }
                try? FileManager.default.removeItem(at: dest)
                try FileManager.default.moveItem(at: tmp, to: dest)
                done += f.size
                set(model, id, .downloading(done: done, total: total))
            }
            try check(model, id)
            // Whole: the files move up out of .partial and the marker names the revision.
            for f in files {
                let to = dir.appendingPathComponent(f.path)
                try? FileManager.default.removeItem(at: to)
                try FileManager.default.moveItem(at: partial.appendingPathComponent(f.path), to: to)
            }
            try? FileManager.default.removeItem(at: partial)
            try model.revision.write(to: dir.appendingPathComponent(Self.marker), atomically: true, encoding: .utf8)
            set(model, id, .ready)
            sizes[model.id] = Self.size(of: dir)
            NotificationCenter.default.post(name: Self.changed, object: model.id)
        } catch is CancellationError {
            if states[model.id]?.isActive == true { set(model, id, .idle) }
        } catch let e as URLError where e.code == .cancelled {
            if states[model.id]?.isActive == true { set(model, id, .idle) }
        } catch let e as URLError {
            set(model, id, .failed(e.code == .notConnectedToInternet || e.code == .networkConnectionLost
                ? "The connection dropped. Download again to carry on where it stopped."
                : "Hugging Face couldn't be reached: \(e.localizedDescription)"))
        } catch {
            set(model, id, .failed(error.localizedDescription))
        }
    }

    nonisolated static func size(of url: URL) -> Int64 {
        guard let walk = FileManager.default.enumerator(at: url, includingPropertiesForKeys: [.totalFileAllocatedSizeKey, .fileSizeKey]) else { return 0 }
        var total: Int64 = 0
        for case let file as URL in walk {
            let v = try? file.resourceValues(forKeys: [.totalFileAllocatedSizeKey, .fileSizeKey])
            total += Int64(v?.totalFileAllocatedSize ?? v?.fileSize ?? 0)
        }
        return total
    }
}

/// A download's progress and its waits for a network, for `URLSession.download(for:delegate:)`.
nonisolated final class DownloadProgress: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    let written: @Sendable (Int64) -> Void
    let waiting: @Sendable () -> Void
    private var last = Date.distantPast

    init(written: @escaping @Sendable (Int64) -> Void, waiting: @escaping @Sendable () -> Void) {
        self.written = written
        self.waiting = waiting
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        // A few times a second is enough for a progress bar.
        guard Date().timeIntervalSince(last) > 0.25 || totalBytesWritten == totalBytesExpectedToWrite else { return }
        last = Date()
        written(totalBytesWritten)
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {}

    func urlSession(_ session: URLSession, taskIsWaitingForConnectivity task: URLSessionTask) {
        waiting()
    }
}
