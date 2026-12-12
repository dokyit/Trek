import Foundation

// The tools a thread on this phone can call (docs/PHONE_STANDALONE.md, "Tools without a shell").
// Nothing here runs code: a tool reads something and answers in text. Each provider sends the
// same specs in its own wire's shape (Anthropic `tools`, OpenAI `tools`, MLX `ToolSpec`).

/// A tool as a model is told of it.
nonisolated struct PhoneToolSpec: Sendable, Hashable {
    var name: String
    var description: String
    /// Its input's JSON Schema, as JSON.
    var schema: String

    var schemaObject: [String: Any] {
        (try? JSONSerialization.jsonObject(with: Data(schema.utf8))) as? [String: Any] ?? ["type": "object", "properties": [String: Any]()]
    }

    /// The OpenAI shape, which MLX's chat templates take too.
    var openAIFunction: [String: Any] {
        ["type": "function", "function": ["name": name, "description": description, "parameters": schemaObject]]
    }
}

/// A call a model made: its id, the tool's name and its input (JSON).
nonisolated struct PhoneToolCall: Sendable, Hashable, Codable {
    var id: String
    var name: String
    var arguments: String
    /// What the provider attached to the call and wants back with it (Gemini's thought signature,
    /// as JSON), else nil.
    var extra: String? = nil

    /// An id for a call its model didn't name (local models, some OpenAI-style providers): letters,
    /// digits and `_`, as every wire accepts.
    static func newId() -> String { "call_" + UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(20).lowercased() }

    var input: [String: Any] {
        (try? JSONSerialization.jsonObject(with: Data(arguments.utf8))) as? [String: Any] ?? [:]
    }
}

nonisolated enum PhoneTools {
    static let webFetch = PhoneToolSpec(
        name: "web_fetch",
        description: "Fetch a public web page (http or https) and return its text. Use it to read a link the user gave or to check something current. Pages on private or local networks can't be fetched.",
        schema: #"{"type":"object","properties":{"url":{"type":"string","description":"The page's full URL, starting with https:// or http://"}},"required":["url"]}"#)

    /// Every tool a phone thread has.
    static let all: [PhoneToolSpec] = [webFetch]

    /// Runs `call`, answering in text for the model (an error is text too: the model reads it and
    /// carries on). `limit` caps the answer in characters (small for small local models).
    static func run(_ call: PhoneToolCall, limit: Int, session: URLSession = .shared, resolve: @escaping @Sendable (String) async -> [String] = PhoneTools.addresses(of:)) async -> (output: String, failed: Bool) {
        switch call.name {
        case webFetch.name:
            guard let raw = call.input["url"] as? String, !raw.isEmpty else {
                return ("web_fetch needs a url.", true)
            }
            return await fetch(raw, limit: limit, session: session, resolve: resolve)
        default:
            return ("There is no tool called \(call.name). The tools are: \(all.map(\.name).joined(separator: ", ")).", true)
        }
    }

    /// The title a tool row shows for a call.
    static func title(_ call: PhoneToolCall) -> (kind: ToolKind, title: String, detail: String) {
        switch call.name {
        case webFetch.name:
            let url = call.input["url"] as? String ?? ""
            return (.web, "Read \(URL(string: url)?.host() ?? "a page")", url)
        default:
            return (.other, call.name, call.arguments)
        }
    }

    // MARK: web_fetch

    static let maxBytes = 3_000_000
    /// The longest a page may take, start to end, however steadily it arrives.
    static let deadline: Duration = .seconds(30)

    static func fetch(_ raw: String, limit: Int, session: URLSession, resolve: @escaping @Sendable (String) async -> [String] = PhoneTools.addresses(of:), deadline: Duration = deadline) async -> (output: String, failed: Bool) {
        await withTaskGroup(of: (output: String, failed: Bool)?.self) { group in
            group.addTask { await read(raw, limit: limit, session: session, resolve: resolve) }
            group.addTask {
                try? await Task.sleep(for: deadline)
                return Task.isCancelled ? nil : ("\(raw) took longer than \(deadline.components.seconds) seconds; not read.", true)
            }
            // The first to finish wins; the other is stopped (the transfer with it).
            var result: (output: String, failed: Bool) = ("Stopped.", true)
            for await r in group {
                if let r { result = r; break }
            }
            group.cancelAll()
            return result
        }
    }

    /// Why `host` may not be fetched (it is, or resolves to, a private or local address), or nil.
    static func refusal(_ host: String, resolve: @Sendable (String) async -> [String]) async -> String? {
        if isPrivate(host) { return "\(host) is on a private or local network; web_fetch reads public pages only." }
        let addresses = await resolve(host)
        if let inside = addresses.first(where: isPrivate) {
            return "\(host) points to \(inside), on a private or local network; web_fetch reads public pages only."
        }
        return nil
    }

    /// Why a page that came from `reached` (the addresses it really connected to) isn't returned,
    /// or nil. Unknown addresses (nil) are taken as checked before it was sent.
    static func peerRefusal(_ host: String, reached: [String]?) -> String? {
        guard let inside = reached?.first(where: isPrivate) else { return nil }
        return "\(host) answered from \(inside), on a private or local network; web_fetch reads public pages only."
    }

    private static func read(_ raw: String, limit: Int, session: URLSession, resolve: @escaping @Sendable (String) async -> [String]) async -> (output: String, failed: Bool) {
        guard let url = URL(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              let scheme = url.scheme?.lowercased(), scheme == "https" || scheme == "http",
              let host = url.host(), !host.isEmpty else {
            return ("That isn't a web address web_fetch can read: give a full http:// or https:// URL.", true)
        }
        // By name and by the addresses it resolves to, before anything is sent.
        if let why = await refusal(host, resolve: resolve) { return (why, true) }
        var req = URLRequest(url: url, timeoutInterval: 20)
        req.setValue("Mozilla/5.0 (iPhone) Trek", forHTTPHeaderField: "User-Agent")
        req.setValue("text/html, text/plain, application/json, text/markdown;q=0.9, */*;q=0.5", forHTTPHeaderField: "Accept")
        // Each redirect is checked the same way before it's followed.
        let guardian = RedirectGuard(resolve: resolve)
        do {
            let (bytes, response) = try await session.bytes(for: req, delegate: guardian)
            let http = response as? HTTPURLResponse
            if let why = guardian.refused {
                return ("The page redirected somewhere web_fetch won't go: \(why) Not read.", true)
            }
            var data = Data()
            for try await byte in bytes {
                data.append(byte)
                if data.count >= maxBytes { break }
            }
            // Where it really connected: the name may have been looked up again in between.
            for _ in 0..<10 where guardian.reached == nil {
                try await Task.sleep(for: .milliseconds(50))
            }
            if let why = Self.peerRefusal(host, reached: guardian.reached) {
                return (why, true)
            }
            let type = http?.value(forHTTPHeaderField: "Content-Type")?.lowercased() ?? ""
            if !type.isEmpty, !(type.contains("text") || type.contains("json") || type.contains("xml") || type.contains("javascript")) {
                return ("\(url.absoluteString) is \(type), not text; web_fetch reads text and web pages.", true)
            }
            let body = String(decoding: data, as: UTF8.self)
            var text = type.contains("html") || body.prefix(512).lowercased().contains("<html") ? Self.text(fromHTML: body) : body
            let status = http?.statusCode ?? 200
            if text.count > limit { text = String(text.prefix(limit)) + "\n\n[cut at \(limit) characters]" }
            if status >= 400 { return ("\(url.absoluteString) answered \(status).\n\n\(text.prefix(2000))", true) }
            return (text.isEmpty ? "(the page has no text)" : text, false)
        } catch is CancellationError {
            return ("Stopped.", true)
        } catch {
            return ("\(url.absoluteString) couldn't be read: \(error.localizedDescription)", true)
        }
    }

    /// The addresses `host` resolves to, as numbers (`93.184.215.14`, `2606:2800::1`); none when
    /// it doesn't resolve (the fetch then fails by itself).
    @Sendable static func addresses(of host: String) async -> [String] {
        await Task.detached {
            var hints = addrinfo()
            hints.ai_socktype = SOCK_STREAM
            var list: UnsafeMutablePointer<addrinfo>?
            guard getaddrinfo(host, nil, &hints, &list) == 0, let first = list else { return [] }
            defer { freeaddrinfo(list) }
            var out: [String] = []
            var p: UnsafeMutablePointer<addrinfo>? = first
            while let a = p {
                var name = [CChar](repeating: 0, count: Int(NI_MAXHOST))
                if getnameinfo(a.pointee.ai_addr, a.pointee.ai_addrlen, &name, socklen_t(name.count), nil, 0, NI_NUMERICHOST) == 0 {
                    let s = String(cString: name)
                    if !out.contains(s) { out.append(s) }
                }
                p = a.pointee.ai_next
            }
            return out
        }.value
    }

    /// A host that names this device, the local network or a private range: never fetched, so a
    /// model can't be steered into reading the user's router or another app's local server.
    static func isPrivate(_ host: String) -> Bool {
        var h = host.lowercased()
        if h.hasPrefix("[") && h.hasSuffix("]") { h = String(h.dropFirst().dropLast()) }
        if h == "localhost" || h.hasSuffix(".localhost") || h.hasSuffix(".local") || h.hasSuffix(".internal") || h.hasSuffix(".lan") || h.hasSuffix(".home.arpa") || !h.contains(".") && !h.contains(":") {
            return true
        }
        let v4 = h.split(separator: ".").compactMap { UInt8($0) }
        if v4.count == 4, h.split(separator: ".").count == 4 {
            switch (v4[0], v4[1]) {
            case (0, _), (10, _), (127, _), (169, 254), (192, 168), (100, 64...127): return true
            case (172, 16...31): return true
            default: return false
            }
        }
        if h.contains(":") {
            // A zone (`fe80::1%en0`) names a local link.
            return h.contains("%") || h == "::1" || h == "::" || h.hasPrefix("fe80") || h.hasPrefix("fc") || h.hasPrefix("fd") || h.hasPrefix("::ffff:")
        }
        return false
    }

    /// A page's readable text: scripts, styles and tags gone, entities decoded, blank runs closed up.
    static func text(fromHTML html: String) -> String {
        var s = html
        for tag in ["script", "style", "noscript", "svg", "head", "template"] {
            s = s.replacingOccurrences(of: "<\(tag)\\b[^>]*>[\\s\\S]*?</\(tag)>", with: " ", options: [.regularExpression, .caseInsensitive])
        }
        s = s.replacingOccurrences(of: "<!--[\\s\\S]*?-->", with: " ", options: .regularExpression)
        s = s.replacingOccurrences(of: "<(br|/p|/div|/li|/h[1-6]|/tr|/section|/article)\\b[^>]*>", with: "\n", options: [.regularExpression, .caseInsensitive])
        s = s.replacingOccurrences(of: "<li\\b[^>]*>", with: "\n- ", options: [.regularExpression, .caseInsensitive])
        s = s.replacingOccurrences(of: "<[^>]+>", with: " ", options: .regularExpression)
        let entities = ["&nbsp;": " ", "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": "\"", "&#39;": "'", "&apos;": "'", "&mdash;": "—", "&ndash;": "–", "&hellip;": "…", "&rsquo;": "’", "&lsquo;": "‘", "&ldquo;": "“", "&rdquo;": "”"]
        for (k, v) in entities { s = s.replacingOccurrences(of: k, with: v) }
        s = s.replacingOccurrences(of: "[ \\t\\u00a0]+", with: " ", options: .regularExpression)
        s = s.replacingOccurrences(of: " *\\n[ \\n]*", with: "\n", options: .regularExpression)
        return s.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

/// Refuses a redirect to a private or local address before it's followed (`PhoneTools.refusal`).
nonisolated final class RedirectGuard: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    let resolve: @Sendable (String) async -> [String]
    private let lock = NSLock()
    private var why: String?

    init(resolve: @escaping @Sendable (String) async -> [String]) {
        self.resolve = resolve
    }

    /// Why a redirect wasn't followed, if one wasn't.
    var refused: String? { lock.withLock { why } }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        guard let url = request.url, let scheme = url.scheme?.lowercased(), scheme == "https" || scheme == "http",
              let host = url.host(), !host.isEmpty else {
            lock.withLock { why = "\(request.url?.absoluteString ?? "an address") isn't a web page." }
            return completionHandler(nil)
        }
        let resolve = resolve
        Task {
            if let refusal = await PhoneTools.refusal(host, resolve: resolve) {
                self.lock.withLock { self.why = refusal }
                completionHandler(nil)
            } else {
                completionHandler(request)
            }
        }
    }

    private var peers: [String]?

    /// The addresses the request really reached, once the system has said (nil until then). A
    /// name checked as public can answer a private address the second time it's looked up.
    var reached: [String]? { lock.withLock { peers } }

    func urlSession(_ session: URLSession, task: URLSessionTask, didFinishCollecting metrics: URLSessionTaskMetrics) {
        let addresses = metrics.transactionMetrics.compactMap(\.remoteAddress)
        lock.withLock { peers = addresses }
    }
}
