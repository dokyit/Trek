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
    static func run(_ call: PhoneToolCall, limit: Int, session: URLSession = .shared) async -> (output: String, failed: Bool) {
        switch call.name {
        case webFetch.name:
            guard let raw = call.input["url"] as? String, !raw.isEmpty else {
                return ("web_fetch needs a url.", true)
            }
            return await fetch(raw, limit: limit, session: session)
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

    static func fetch(_ raw: String, limit: Int, session: URLSession) async -> (output: String, failed: Bool) {
        guard let url = URL(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              let scheme = url.scheme?.lowercased(), scheme == "https" || scheme == "http",
              let host = url.host(), !host.isEmpty else {
            return ("That isn't a web address web_fetch can read: give a full http:// or https:// URL.", true)
        }
        if isPrivate(host) {
            return ("\(host) is on a private or local network; web_fetch reads public pages only.", true)
        }
        var req = URLRequest(url: url, timeoutInterval: 20)
        req.setValue("Mozilla/5.0 (iPhone) Trek", forHTTPHeaderField: "User-Agent")
        req.setValue("text/html, text/plain, application/json, text/markdown;q=0.9, */*;q=0.5", forHTTPHeaderField: "Accept")
        do {
            let (bytes, response) = try await session.bytes(for: req)
            let http = response as? HTTPURLResponse
            // A redirect to a private address is refused like a link to one.
            if let final = http?.url?.host(), isPrivate(final) {
                return ("The page redirected to \(final), on a private or local network; not read.", true)
            }
            var data = Data()
            for try await byte in bytes {
                data.append(byte)
                if data.count >= maxBytes { break }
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
            return h == "::1" || h == "::" || h.hasPrefix("fe80") || h.hasPrefix("fc") || h.hasPrefix("fd") || h.hasPrefix("::ffff:")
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
