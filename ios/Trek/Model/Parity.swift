import Foundation
import SwiftUI
import UIKit

// What the phone gained to keep up with the Mac (crates/trek-remote/src/protocol/parity.rs):
// Codex's granted resets, the follow-ups queued while a turn runs, a message's images, what an
// agent runs in the background, and added agents' and projects' icons. A Mac that answers these
// lists them in `welcome`'s `features` (`MacFeature`); on one that doesn't, the phone leaves them out.

/// A rate-limit reset Codex granted and the user hasn't spent.
nonisolated struct ResetCredit: Codable, Hashable, Identifiable {
    var id: String
    /// "Full reset (Weekly + 5 hr)".
    var title: String
    var description: String? = nil
    var expiresAt: Int64? = nil
}

/// A follow-up waiting to go: after the running turn, or (`reset`) once a usage limit resets.
nonisolated struct QueuedMessage: Codable, Hashable {
    var text: String
    var images: Int? = nil
    var reset: Bool? = nil
    /// Another thread's agent sent it: that thread's name then. It's sent or removed, not edited.
    var from: String? = nil
}

/// A message sent into the running turn that its agent hasn't read yet, or read just now. It's in
/// the transcript already; this says what it waits on, in the computer's words.
nonisolated struct Steer: Codable, Hashable {
    var text: String
    var images: Int? = nil
    var says: String
    var read: Bool? = nil
    /// Send now would stop what it waits on, and have it read.
    var sendNow: Bool? = nil
}

nonisolated enum BackgroundKind: String, LenientEnum {
    case shell, monitor, other
    static var fallback: BackgroundKind { .other }

    var symbol: String {
        switch self {
        case .shell: TrekSymbol.shell
        case .monitor: TrekSymbol.monitor
        case .other: TrekSymbol.background
        }
    }

    /// As the Mac's strip says it.
    var label: String {
        switch self {
        case .shell: "Command"
        case .monitor: "Watching"
        case .other: "Task"
        }
    }
}

/// Something a thread's agent runs in the background: a dev server, a watcher.
nonisolated struct BackgroundTask: Codable, Hashable, Identifiable {
    var id: String
    var kind: BackgroundKind
    var title: String
    /// The last line it printed, as last read.
    var line: String? = nil
    /// When Trek first heard of it (ms).
    var since: Int64? = nil
    var readable: Bool? = nil
    var stoppable: Bool? = nil
    var stopping: Bool? = nil
}

/// The reply to `attachment`: one image of a message, as a JPEG.
nonisolated struct Attachment: Decodable {
    var threadId: String
    var itemId: String
    var index: Int
    var mime: String
    var data: String
    var width: Int
    var height: Int
    /// It's the top of a long picture.
    var cut: Bool? = nil
}

/// The reply to `background_output`: the end of a task's output.
nonisolated struct BackgroundOutput: Decodable {
    var threadId: String
    var taskId: String
    var output: String? = nil
}

// MARK: Links between threads

/// How a link row's thread is related to the thread whose transcript it's in (the Mac's
/// `lineage::Link`).
nonisolated enum ThreadLinkKind: String, LenientEnum {
    case started
    case continuedIn = "continued_in"
    case startedBy = "started_by"
    case continuedFrom = "continued_from"
    static var fallback: ThreadLinkKind { .startedBy }

    /// What the row says before the other thread's title, as on the Mac.
    var label: String {
        switch self {
        case .started: "Started thread"
        case .continuedIn: "Continued in"
        case .startedBy: "Started by"
        case .continuedFrom: "Continued from"
        }
    }

    /// The row stands for this thread's agent's own call (`start_thread`, `handoff`): it says
    /// how that thread is doing. The other two say where this one came from.
    var isOutgoing: Bool { self == .started || self == .continuedIn }

    var symbol: String {
        switch self {
        case .started: TrekSymbol.newThread
        case .startedBy: TrekSymbol.from
        case .continuedIn, .continuedFrom: TrekSymbol.handoff
        }
    }
}

/// Where a thread an agent started stands, as the Mac's row says it.
nonisolated enum LinkedThreadState: String, LenientEnum {
    case working
    case needsApproval = "needs_approval"
    case paused, interrupted, finished, failed
    static var fallback: LinkedThreadState { .finished }

    /// As its thread's row says it now.
    init(_ t: ThreadSummary) {
        if let needs = t.needs {
            switch needs.kind {
            case .failed: self = .failed
            case .limit: self = .paused
            default: self = .needsApproval
            }
        } else {
            switch t.runState {
            case .working: self = .working
            case .needsYou: self = .needsApproval
            case .failed: self = .failed
            case .idle: self = t.cutShort == nil && t.cutLeft != true ? .finished : .interrupted
            }
        }
    }

    var label: String {
        switch self {
        case .working: "Working"
        case .needsApproval: "Needs your approval"
        case .paused: "Paused at a usage limit"
        case .interrupted: "Interrupted"
        case .finished: "Finished"
        case .failed: "Failed"
        }
    }
}

extension LinkedThreadState {
    var color: Color {
        switch self {
        case .working: Trek.working
        case .needsApproval: Trek.needsYou
        case .paused, .interrupted: Trek.caution
        case .finished: Trek.done
        case .failed: Trek.failed
        }
    }
}

/// A transcript row that opens another thread.
nonisolated struct ThreadLink: Hashable {
    var link: ThreadLinkKind
    var threadId: String
    /// Its title when the Mac sent the row (its own row's is fresher).
    var title: String
    var agent: AgentRef? = nil
    /// For a thread this one started or handed over to: how it was doing then.
    var state: LinkedThreadState? = nil
    /// Still in Trek (not archived or deleted): the row opens it.
    var open: Bool = true
}

// MARK: Notes' pictures

/// The reply to `note_asset`: one of a note's pictures, as a JPEG.
nonisolated struct NoteAsset: Decodable {
    var noteId: String
    var path: String
    var mime: String
    var data: String
    var width: Int
    var height: Int
    /// It's the top of a long picture.
    var cut: Bool? = nil
}

/// The reply to `add_note_image`: where the Mac keeps the photo, and the line that shows it.
nonisolated struct NoteImage: Decodable {
    var noteId: String
    /// `attachments/<name>`.
    var path: String
    /// `![name](attachments/<name>)`.
    var markdown: String
}

/// The reply to `icon`: a 96 px PNG.
nonisolated struct IconReply: Decodable {
    var agent: String? = nil
    var projectId: String? = nil
    var hash: String
    var png: String
    /// A shape to draw in the phone's colour, rather than a picture.
    var template: Bool? = nil
}

nonisolated extension ClientMessage {
    /// The JSON of the requests above.
    var parityJSON: [String: Any] {
        switch self {
        case .useReset(let creditId):
            return ["type": "use_reset", "credit_id": creditId]
        case .queueAction(let threadId, let index, let reset, let text, let edit):
            var o: [String: Any] = ["type": "queue_action", "thread_id": threadId, "index": index, "text": text,
                                    "action": edit.map { ["kind": "edit", "text": $0] } ?? ["kind": "remove"]]
            if reset { o["reset"] = true }
            return o
        case .queueSend(let threadId, let index, let text, let waiting):
            return ["type": "queue_action", "thread_id": threadId, "index": index, "text": text,
                    "action": ["kind": waiting ? "read_now" : "send"]]
        case .attachment(let threadId, let itemId, let index, let maxPx, let long):
            var o: [String: Any] = ["type": "attachment", "thread_id": threadId, "item_id": itemId, "index": index]
            if let maxPx { o["max_px"] = maxPx }
            if let long { o["long"] = long.rawValue }
            return o
        case .backgroundOutput(let threadId, let taskId):
            return ["type": "background_output", "thread_id": threadId, "task_id": taskId]
        case .stopBackground(let threadId, let taskId):
            return ["type": "stop_background", "thread_id": threadId, "task_id": taskId]
        case .icon(let agent, let projectId):
            var o: [String: Any] = ["type": "icon"]
            if let agent { o["agent"] = agent }
            if let projectId { o["project_id"] = projectId }
            return o
        case .noteAsset(let noteId, let path, let maxPx, let long):
            var o: [String: Any] = ["type": "note_asset", "note_id": noteId, "path": path]
            if let maxPx { o["max_px"] = maxPx }
            if let long { o["long"] = long.rawValue }
            return o
        case .addNoteImage(let noteId, let data, let name):
            var o: [String: Any] = ["type": "add_note_image", "note_id": noteId, "data": data]
            if let name { o["name"] = name }
            return o
        case .noteFile(let path, let offset, let length):
            return ["type": "note_file", "path": path, "offset": offset, "length": length]
        case .cardAction(let threadId, let key, let action):
            return ["type": "card_action", "thread_id": threadId, "key": key, "action": action.rawValue]
        default:
            return [:]
        }
    }
}

// MARK: Requests

extension AppModel {
    /// Spend one of Codex's granted resets on `link`'s host, then read its usage again.
    func useReset(_ credit: ResetCredit, on link: HostLink? = nil, done: @escaping (Bool) -> Void) {
        guard let link = link ?? selected else { return done(false) }
        link.request(.useReset(creditId: credit.id)) { [weak self] reply in
            guard let self else { return }
            if case .error(_, _, let text) = reply {
                self.show(text, error: true)
                done(false)
            } else {
                self.show("Usage limits reset")
                done(true)
                self.loadUsage(on: link)
            }
        }
    }

    /// Drop a queued follow-up (`edit` nil; its text comes back for the composer) or change it.
    func queueAction(_ tid: String, index: Int, _ q: QueuedMessage, edit: String? = nil, taken: ((String) -> Void)? = nil) {
        request(.queueAction(threadId: tid, index: index, reset: q.reset ?? false, text: q.text, edit: edit)) { [weak self] reply in
            switch reply {
            case .error(_, _, let text): self?.show(text, error: true)
            case .ack(_, _, _, let text):
                if let text { taken?(text) } else if edit != nil { self?.show("Changed") }
            default: break
            }
        }
    }

    /// Send a queued message now, rather than when its turn comes.
    func queueSend(_ tid: String, index: Int, _ q: QueuedMessage) {
        request(.queueSend(threadId: tid, index: index, text: q.text)) { [weak self] reply in
            if case .error(_, _, let text) = reply { self?.show(text, error: true) }
        }
    }

    /// Have a message that waits in the running turn read now.
    func readNow(_ tid: String, _ s: Steer) {
        request(.queueSend(threadId: tid, index: 0, text: s.text, waiting: true)) { [weak self] reply in
            if case .error(_, _, let text) = reply { self?.show(text, error: true) }
        }
    }

    /// Image `index` of a message, fitting `maxPx` a side (`long`: the part of a long one to
    /// have, `maxPx` wide); kept a while in memory.
    func attachment(_ tid: String, item: String, index: Int, maxPx: Int, long: LongPicture.Part) async -> UIImage? {
        await picture("\(tid)/\(item)/\(index)@\(maxPx)", .attachment(threadId: tid, itemId: item, index: index, maxPx: maxPx, long: long)) { reply in
            if case .attachment(_, let a) = reply { (a.data, a.cut == true) } else { nil }
        }
    }

    /// A note's picture (`attachments/…`), as `attachment`. `noteID` is qualified, so the ask goes
    /// to the note's own host.
    func noteAsset(_ noteID: String, path: String, maxPx: Int, long: LongPicture.Part) async -> UIImage? {
        let name = "note:\(noteID)/\(path)"
        if let image = Attachments.cache.object(forKey: "\(name)@full" as NSString) { return image }
        return await picture("\(name)@\(maxPx)", .noteAsset(noteId: noteID, path: path, maxPx: maxPx, long: long)) { reply in
            if case .noteAsset(_, let a) = reply { (a.data, a.cut == true) } else { nil }
        }
    }

    /// The picture `message` asks a Mac for, kept as `key`; `read` finds its bytes in the reply,
    /// and whether they're only the top of a long one.
    func picture(_ key: String, _ message: ClientMessage, read: @escaping (ServerMessage) -> (data: String, cut: Bool)?) async -> UIImage? {
        if let image = Attachments.cache.object(forKey: key as NSString) { return image }
        let got: (data: String, cut: Bool)? = await withCheckedContinuation { c in
            request(message) { c.resume(returning: read($0)) }
        }
        guard let got, let data = Data(base64Encoded: got.data), let image = await Attachments.decode(data) else { return nil }
        if got.cut { Attachments.cut.insert(key) } else { Attachments.cut.remove(key) }
        Attachments.cache.setObject(image, forKey: key as NSString)
        return image
    }

    /// Keep `photo` with the Mac's notes, for note `noteID` (qualified, so it goes to the note's
    /// own host); `done` gets the line that shows it (nil when it couldn't be kept, said in a toast).
    func addNoteImage(_ noteID: String, photo: PickedPhoto, name: String? = nil, done: @escaping (NoteImage?) -> Void) {
        guard let upload = photo.upload else {
            show("That photo couldn't be read", error: true)
            return done(nil)
        }
        request(.addNoteImage(noteId: noteID, data: upload.data, name: name)) { [weak self] reply in
            switch reply {
            case .noteImage(_, let image):
                // What the phone just sent: drawn at once, without asking for it back. At the
                // viewer's size, as the Mac would send it: a photo off the camera is 48 MB whole.
                Attachments.cache.setObject(Attachments.fitted(photo.image, maxPx: 2048), forKey: "note:\(noteID)/\(image.path)@full" as NSString)
                done(image)
            case .error(_, _, let text):
                self?.show(text, error: true)
                done(nil)
            default: done(nil)
            }
        }
    }

    /// The end of a background task's output; nil when it couldn't be read.
    func backgroundOutput(_ tid: String, task: String) async -> BackgroundOutput? {
        await withCheckedContinuation { c in
            request(.backgroundOutput(threadId: tid, taskId: task)) { reply in
                if case .backgroundOutput(_, let out) = reply { c.resume(returning: out) } else { c.resume(returning: nil) }
            }
        }
    }

    /// A card's button, as the Mac's own: the card's next update shows how it goes.
    func cardAction(_ tid: String, key: String, _ action: CardAction) {
        request(.cardAction(threadId: tid, key: key, action: action)) { [weak self] reply in
            if case .error(_, _, let text) = reply { self?.show(text, error: true) }
        }
    }

    func stopBackground(_ tid: String, task: String) {
        request(.stopBackground(threadId: tid, taskId: task)) { [weak self] reply in
            if case .error(_, _, let text) = reply { self?.show(text, error: true) }
        }
    }

    /// Learn which agents have icons of their own, and let the icon store ask the Mac.
    func learnIcons() {
        let store = IconStore.shared
        if store.fetch == nil {
            store.fetch = { [weak self] hash, agent, project, done in
                guard let self else { return done(nil) }
                // A project's icon is its machine's (its id says which). An agent's is asked of
                // a machine that has that agent, not of whichever is picked.
                let host = project == nil ? agent.flatMap { self.iconHost(agent: $0, hash: hash) } : nil
                self.request(.icon(agent: agent, projectId: project), on: host) { reply in
                    if case .icon(_, let icon) = reply { done(icon) } else { done(nil) }
                }
            }
        }
        var byAgent: [String: String] = [:]
        for l in links { for a in l.agents { if let icon = a.icon { byAgent[a.key] = icon } } }
        for t in threads { if let icon = t.agent.icon { byAgent[t.agent.key] = icon } }
        if byAgent != store.agentIcons { store.agentIcons = byAgent }
    }
}

/// Images of messages, scaled and kept in memory.
enum Attachments {
    /// Decoded pictures kept: 64 MiB of pixels. A message's thumbnail (480 px) is under 1 MB, an
    /// answer's or a note's picture (1,024 px) about 3, the viewer's (2,048 px) up to 17: a thread
    /// of screenshots and the few looked at up close. It was 48 MiB of the files' bytes, which
    /// says little: a 400 KB JPEG is 12 MB of pixels, so the cache held many times its limit.
    nonisolated static let budget = 64 << 20
    /// One picture's most to be kept: 24 MiB, above the largest the Mac sends for the viewer.
    /// A larger one (a picture from the web, a photo off the camera) is shown and not kept.
    nonisolated static let entryCap = 24 << 20

    static let cache = DecodedImageCache(budget: budget, entryCap: entryCap)
    /// The pictures, by their key in `cache`, that are only the top of a long one.
    static var cut: Set<String> = []

    /// Decoded off the main actor, ready to draw.
    @concurrent nonisolated static func decode(_ data: Data) async -> UIImage? {
        await UIImage(data: data)?.byPreparingForDisplay()
    }

    /// `image` no longer than `maxPx` on its long side, in pixels: itself when it's within that. A
    /// long one no wider than that, and small enough to be kept.
    static func fitted(_ image: UIImage, maxPx: CGFloat) -> UIImage {
        let pixels = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        let longest = max(pixels.width, pixels.height)
        let k = LongPicture.isLong(pixels)
            ? min(maxPx / pixels.width, (CGFloat(entryCap) / 4 / (pixels.width * pixels.height)).squareRoot() * 0.98)
            : maxPx / max(longest, 1)
        guard k < 1, longest > 0 else { return image }
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let size = CGSize(width: (pixels.width * k).rounded(), height: (pixels.height * k).rounded())
        return UIGraphicsImageRenderer(size: size, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: size)) }
    }
}

/// An image cache that counts what its pictures weigh decoded, whatever cost a caller gives
/// (callers know the file's size, a tenth to a thirtieth of that), and keeps none over its
/// per-picture cap. iOS still empties it when memory runs short, as any `NSCache`.
nonisolated final class DecodedImageCache: NSCache<NSString, UIImage>, @unchecked Sendable {
    let entryCap: Int

    init(budget: Int, entryCap: Int) {
        self.entryCap = entryCap
        super.init()
        totalCostLimit = budget
    }

    /// What `image` takes in memory once drawn: its pixels, four bytes each.
    static func decodedCost(_ image: UIImage) -> Int {
        if let cg = image.cgImage { return cg.bytesPerRow * cg.height }
        return Int(image.size.width * image.scale * image.size.height * image.scale) * 4
    }

    override func setObject(_ image: UIImage, forKey key: NSString) {
        setObject(image, forKey: key, cost: 0)
    }

    override func setObject(_ image: UIImage, forKey key: NSString, cost _: Int) {
        let cost = Self.decodedCost(image)
        // Too big to keep: its caller has it to show, and asks again next time.
        guard cost <= entryCap else { return removeObject(forKey: key) }
        super.setObject(image, forKey: key, cost: cost)
    }
}

// MARK: Icons

/// Added agents' and projects' icons, as the Mac draws them: fetched once, kept on disk by hash.
@Observable
final class IconStore {
    static let shared = IconStore()

    struct Icon {
        var image: UIImage
        /// A shape to tint.
        var template: Bool
    }

    /// Agents with an icon of their own, by key: their icon's hash.
    var agentIcons: [String: String] = [:]
    @ObservationIgnored private var images: [String: Icon] = [:]
    @ObservationIgnored private var loading: [String: Task<Icon?, Never>] = [:]
    @ObservationIgnored var fetch: ((_ hash: String, _ agent: String?, _ project: String?, _ done: @escaping (IconReply?) -> Void) -> Void)?

    private static let folder: URL = {
        let dir = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("icons", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }()

    /// What's in memory already, to draw at once.
    func cached(_ hash: String) -> Icon? { images[hash] }

    /// The icon `hash`: from memory, from disk, else from the Mac (for `agent` or `project`, or
    /// through `ask`, which asks for it some other way: a listed server's logo, a bot's picture).
    func icon(_ hash: String, agent: String? = nil, project: String? = nil,
              ask: ((@escaping (IconReply?) -> Void) -> Void)? = nil) async -> Icon? {
        if let icon = images[hash] { return icon }
        if let task = loading[hash] { return await task.value }
        let task = Task<Icon?, Never> { [weak self] in
            let files = (Self.folder.appendingPathComponent("\(hash).png"), Self.folder.appendingPathComponent("\(hash)-t.png"))
            for (file, template) in [(files.0, false), (files.1, true)] {
                if let data = try? Data(contentsOf: file), let image = UIImage(data: data) { return Icon(image: image, template: template) }
            }
            let reply: IconReply?
            if let ask {
                reply = await withCheckedContinuation { c in ask { c.resume(returning: $0) } }
            } else {
                guard let fetch = self?.fetch else { return nil }
                reply = await withCheckedContinuation { c in fetch(hash, agent, project) { c.resume(returning: $0) } }
            }
            guard let reply, let data = Data(base64Encoded: reply.png), let image = UIImage(data: data, scale: 3) else { return nil }
            let template = reply.template ?? false
            try? data.write(to: template ? files.1 : files.0)
            return Icon(image: image, template: template)
        }
        loading[hash] = task
        let icon = await task.value
        loading[hash] = nil
        if let icon { images[hash] = icon }
        return icon
    }
}

/// An icon from `IconStore`: a shape in `tint`, or a picture.
struct StoredIcon: View {
    var hash: String
    var agent: String? = nil
    var project: String? = nil
    var tint: Color = Trek.foreground
    /// Room around a shape (a picture fills its frame).
    var inset: CGFloat = 0
    @State private var loaded: IconStore.Icon?

    var body: some View {
        let icon = loaded ?? IconStore.shared.cached(hash)
        Group {
            if let icon {
                if icon.template {
                    Image(uiImage: icon.image).renderingMode(.template).resizable().interpolation(.high).scaledToFit().foregroundStyle(tint)
                        .padding(inset)
                } else {
                    Image(uiImage: icon.image).resizable().interpolation(.high).scaledToFill()
                }
            } else {
                Color.clear
            }
        }
        .task(id: hash) { loaded = await IconStore.shared.icon(hash, agent: agent, project: project) }
    }
}
