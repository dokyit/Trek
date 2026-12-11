import Foundation
#if canImport(FoundationModels)
import FoundationModels
#endif

// The models this phone calls itself (docs/PHONE_STANDALONE.md, "Providers"). Each turns a
// conversation into a stream of events; `PhoneHost` turns those into transcript items.

/// One message of the conversation sent to a provider.
nonisolated struct PhoneMessage: Sendable {
    enum Role: String, Sendable { case user, assistant, tool }
    var role: Role
    var text: String
    /// Pictures with a user message: their bytes and type.
    var pictures: [(data: Data, mime: String)] = []
    /// An answer's content as the provider sent it (JSON), to send back unchanged.
    var raw: String? = nil
    /// The tools an answer called (its content when it has no `raw` of this provider's).
    var calls: [PhoneToolCall] = []
    /// A tool's answer: the call it answers.
    var call: PhoneToolCall? = nil
    /// A tool's answer failed (Anthropic's `is_error`).
    var failed = false
    /// The reasoning an answer showed before its tool calls (DeepSeek wants it back with them).
    var reasoning: String? = nil

    static func toolResult(_ call: PhoneToolCall, output: String, failed: Bool = false) -> PhoneMessage {
        PhoneMessage(role: .tool, text: output, call: call, failed: failed)
    }
}

/// What comes back while a provider answers.
nonisolated enum PhoneEvent: Sendable {
    case text(String)
    case reasoning(String)
    /// The model calls a tool; the host runs it and asks again with the result.
    case toolCall(PhoneToolCall)
    /// The answer is complete: its content to keep (JSON, for the next turn), and its token counts.
    case done(raw: String?, input: Int, output: Int, refused: Bool)
}

/// A provider failure, in words for the transcript.
nonisolated struct PhoneProviderError: LocalizedError, Sendable {
    var message: String
    var errorDescription: String? { message }
}

nonisolated protocol PhoneProvider: Sendable {
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error>
    /// With tools the model may call (`PhoneTools`); a provider whose model takes none ignores them.
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error>
    /// The turn's last answer: the tools stay described (the conversation has their calls) but
    /// none may be called, so the model answers with what they said.
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool) -> AsyncThrowingStream<PhoneEvent, Error>
    /// The most a tool's answer may hold, in characters: small for small windows.
    var toolOutputLimit: Int { get }
}

nonisolated extension PhoneProvider {
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages)
    }
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages, tools: final ? [] : tools)
    }
    var toolOutputLimit: Int { 40_000 }
}

/// The agents this phone offers, as the new-thread sheet and model picker list them.
nonisolated enum PhoneAgents {
    static let anthropic = "direct:anthropic"
    static let onDevice = "phone:apple"
    /// Models from Hugging Face run in the app (`LocalModels`).
    static let local = "phone:local"

    static let claudeEfforts = ["low", "medium", "high", "xhigh", "max"]

    static func anthropicAgent() -> AgentOption {
        AgentOption(key: anthropic, name: "Anthropic API", defaultModel: "claude-opus-5-5", models: [
            ModelOption(id: "claude-opus-5-5", label: "Opus 5.5", efforts: claudeEfforts),
            ModelOption(id: "claude-sonnet-5-5", label: "Sonnet 5.5", efforts: claudeEfforts),
            ModelOption(id: "claude-haiku-5-5", label: "Haiku 5.5", efforts: claudeEfforts),
            ModelOption(id: "claude-fable-5-2", label: "Fable 5.2", efforts: claudeEfforts),
        ], logo: "anthropic")
    }

    static func onDeviceAgent() -> AgentOption {
        AgentOption(key: onDevice, name: "Apple Intelligence", defaultModel: "on-device",
                    models: [ModelOption(id: "on-device", label: "On-device")])
    }

    /// A provider called with the user's key, offering the models its list names.
    static func agent(for p: PhoneProviderInfo) -> AgentOption? {
        if p.id == "anthropic" { return anthropicAgent() }
        let models = PhoneModelLists.models(for: p)
        guard !models.isEmpty else { return nil }
        return AgentOption(key: p.agentKey, name: p.name, defaultModel: models.first?.id, models: models, logo: p.id)
    }

    /// The models downloaded to this phone that fit it, smallest first.
    static func localAgent(_ downloaded: [LocalModel] = LocalModelStore.downloadedModels()) -> AgentOption? {
        let ready = downloaded.filter { LocalModels.fits($0) }
        guard !ready.isEmpty else { return nil }
        return AgentOption(key: local, name: "On this \(ThisDevice.noun)", defaultModel: ready.first?.id,
                           models: ready.map { ModelOption(id: $0.id, label: $0.name) })
    }

    /// Those set up now: Apple's on-device model where this phone has it, then models downloaded
    /// to it, then each provider with a key, in the desktop's order. Apple's stays the default
    /// (first) when it's there.
    static func available() -> [AgentOption] {
        var list: [AgentOption] = []
        if OnDeviceProvider.isAvailable { list.append(onDeviceAgent()) }
        if let local = localAgent() { list.append(local) }
        for p in PhoneCatalog.providers where PhoneKeys.has(p.id) {
            if let a = agent(for: p) { list.append(a) }
        }
        return list
    }

    static func provider(for agent: String) -> PhoneProvider? {
        switch agent {
        case onDevice: return OnDeviceProvider.isAvailable ? OnDeviceProvider() : nil
        case local: return LocalModelProvider()
        default:
            guard let p = PhoneCatalog.provider(agent: agent), let key = PhoneKeys.key(p.id) else { return nil }
            switch p.wire {
            case .anthropic: return AnthropicProvider(key: key)
            case .openAIChat: return OpenAIChatProvider(provider: p, key: key)
            }
        }
    }

    /// Whether `agent`'s `model` can look at pictures. Unknown models are let try (the provider
    /// says no in words if it can't).
    static func seesPictures(agent: String, model: String?) -> Bool {
        switch agent {
        case onDevice: return false
        case local: return model.flatMap(LocalModels.entry)?.vision ?? false
        default: return true
        }
    }
}

// MARK: Anthropic

/// Anthropic's Messages API, streamed: the request `direct.rs` (`anthropic_body`) makes, without tools.
nonisolated struct AnthropicProvider: PhoneProvider {
    var key: String
    var endpoint = URL(string: "https://api.anthropic.com/v1/messages")!
    var session: URLSession = .shared

    static let fallbackBeta = "server-side-fallback-2026-07-01"

    func request(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec] = [], final: Bool = false) throws -> URLRequest {
        var req = URLRequest(url: endpoint)
        req.httpMethod = "POST"
        req.timeoutInterval = 600
        req.setValue(key, forHTTPHeaderField: "x-api-key")
        req.setValue("2023-06-01", forHTTPHeaderField: "anthropic-version")
        req.setValue("application/json", forHTTPHeaderField: "content-type")
        req.setValue(Self.fallbackBeta, forHTTPHeaderField: "anthropic-beta")
        req.httpBody = try JSONSerialization.data(withJSONObject: Self.body(model: model, effort: effort, system: system, messages: messages, tools: tools, final: final))
        return req
    }

    static func body(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec] = [], final: Bool = false) -> [String: Any] {
        // Each message as Anthropic's blocks; tool answers go in a user message, and messages of
        // the same role in a row (a tool's answer, then what the user typed after a stop) join.
        var msgs: [[String: Any]] = []
        for m in messages {
            let role = m.role == .assistant ? "assistant" : "user"
            let content = blocks(m)
            if let last = msgs.last, last["role"] as? String == role, var joined = last["content"] as? [[String: Any]] {
                // Tool answers first: Anthropic wants them at the start of the message.
                joined.append(contentsOf: content)
                msgs[msgs.count - 1]["content"] = joined.sorted { ($0["type"] as? String == "tool_result" ? 0 : 1) < ($1["type"] as? String == "tool_result" ? 0 : 1) }
            } else {
                msgs.append(["role": role, "content": content])
            }
        }
        let efforts = PhoneAgents.claudeEfforts
        var body: [String: Any] = [
            "model": model,
            "max_tokens": 64000,
            "stream": true,
            "system": [["type": "text", "text": system, "cache_control": ["type": "ephemeral"]]],
            "messages": msgs,
            "cache_control": ["type": "ephemeral"],
            "thinking": ["type": "adaptive", "display": "summarized"],
            "output_config": ["effort": efforts.contains(effort ?? "") ? effort! : "high"],
            "fallbacks": "default",
        ]
        if !tools.isEmpty {
            body["tools"] = tools.map { ["name": $0.name, "description": $0.description, "input_schema": $0.schemaObject] }
            if final { body["tool_choice"] = ["type": "none"] }
        }
        return body
    }

    /// One message's content blocks.
    static func blocks(_ m: PhoneMessage) -> [[String: Any]] {
        switch m.role {
        case .assistant:
            if let raw = m.raw, let data = raw.data(using: .utf8),
               let blocks = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]], !blocks.isEmpty {
                return blocks
            }
            // Another provider's answer (the thread changed model): its words and calls.
            var out: [[String: Any]] = []
            if !m.text.isEmpty || m.calls.isEmpty { out.append(["type": "text", "text": m.text.isEmpty ? "…" : m.text]) }
            for c in m.calls { out.append(["type": "tool_use", "id": c.id, "name": c.name, "input": c.input]) }
            return out
        case .tool:
            var block: [String: Any] = ["type": "tool_result", "tool_use_id": m.call?.id ?? "", "content": m.text.isEmpty ? "(empty)" : m.text]
            if m.failed { block["is_error"] = true }
            return [block]
        case .user:
            var content: [[String: Any]] = m.pictures.map { p in
                ["type": "image", "source": ["type": "base64", "media_type": p.mime, "data": p.data.base64EncodedString()]]
            }
            content.append(["type": "text", "text": m.text.isEmpty ? "(picture)" : m.text])
            return content
        }
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages, tools: [])
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages, tools: tools, final: false)
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool) -> AsyncThrowingStream<PhoneEvent, Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let req = try request(model: model, effort: effort, system: system, messages: messages, tools: tools, final: final)
                    let (bytes, response) = try await session.bytes(for: req)
                    let status = (response as? HTTPURLResponse)?.statusCode ?? 0
                    if status != 200 {
                        var body = ""
                        for try await line in bytes.lines { body += line; if body.count > 20_000 { break } }
                        throw PhoneProviderError(message: Self.explain(status: status, body: body))
                    }
                    var parser = AnthropicStream()
                    var event = ""
                    for try await line in bytes.lines {
                        if line.hasPrefix("event:") { event = line.dropFirst(6).trimmingCharacters(in: .whitespaces); continue }
                        guard line.hasPrefix("data:") else { continue }
                        let data = Data(line.dropFirst(5).utf8)
                        for out in try parser.take(event: event, data: data) { continuation.yield(out) }
                    }
                    if !parser.finished { throw PhoneProviderError(message: "The answer from Anthropic stopped part way.") }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish(throwing: CancellationError())
                } catch let e as URLError where e.code == .cancelled {
                    continuation.finish(throwing: CancellationError())
                } catch let e as URLError {
                    continuation.finish(throwing: PhoneProviderError(message: "Anthropic couldn't be reached: \(e.localizedDescription)"))
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// An error answer in words, as `direct/failure.rs` tells them apart.
    static func explain(status: Int, body: String) -> String {
        let obj = (try? JSONSerialization.jsonObject(with: Data(body.utf8))) as? [String: Any]
        let detail = ((obj?["error"] as? [String: Any])?["message"] as? String) ?? ""
        switch status {
        case 401: return "Anthropic refused the API key. Check it in Settings › \(ThisDevice.name) › Models."
        case 403: return "This API key isn't allowed to do that. \(detail)"
        case 404: return "Anthropic doesn't know that model on this key. \(detail)"
        case 413: return "The message is too large for Anthropic (pictures count). \(detail)"
        case 429: return "Anthropic's rate limit for this key was reached. Try again in a minute. \(detail)"
        case 529, 503: return "Anthropic is overloaded right now. Try again shortly."
        case 400: return detail.isEmpty ? "Anthropic refused the request." : detail
        default: return "Anthropic answered with an error (\(status)). \(detail)"
        }
    }
}

/// Reads Anthropic's server-sent events into `PhoneEvent`s, keeping the content blocks whole.
nonisolated struct AnthropicStream {
    private(set) var blocks: [[String: Any]] = []
    private var input = 0
    private var output = 0
    private var stop: String?
    private(set) var finished = false
    /// A tool call's input as it arrives, by block.
    private var partial: [Int: String] = [:]

    mutating func take(event: String, data: Data) throws -> [PhoneEvent] {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        let type = obj["type"] as? String ?? event
        switch type {
        case "message_start":
            let usage = (obj["message"] as? [String: Any])?["usage"] as? [String: Any]
            input = Self.tokens(usage)
        case "content_block_start":
            guard let i = obj["index"] as? Int, let block = obj["content_block"] as? [String: Any] else { return [] }
            while blocks.count <= i { blocks.append([:]) }
            blocks[i] = block
        case "content_block_delta":
            guard let i = obj["index"] as? Int, i < blocks.count, let d = obj["delta"] as? [String: Any] else { return [] }
            switch d["type"] as? String {
            case "text_delta":
                let t = d["text"] as? String ?? ""
                blocks[i]["text"] = (blocks[i]["text"] as? String ?? "") + t
                return [.text(t)]
            case "thinking_delta":
                let t = d["thinking"] as? String ?? ""
                blocks[i]["thinking"] = (blocks[i]["thinking"] as? String ?? "") + t
                return [.reasoning(t)]
            case "signature_delta":
                blocks[i]["signature"] = (blocks[i]["signature"] as? String ?? "") + (d["signature"] as? String ?? "")
            case "input_json_delta":
                partial[i, default: ""] += d["partial_json"] as? String ?? ""
            default: break
            }
        case "content_block_stop":
            // A tool call is whole when its block ends: its input, read from the pieces.
            guard let i = obj["index"] as? Int, i < blocks.count, blocks[i]["type"] as? String == "tool_use" else { return [] }
            let json = partial[i].flatMap { $0.isEmpty ? nil : $0 } ?? "{}"
            let input = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] ?? [:]
            blocks[i]["input"] = input
            let args = (try? JSONSerialization.data(withJSONObject: input)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
            return [.toolCall(PhoneToolCall(id: blocks[i]["id"] as? String ?? PhoneToolCall.newId(), name: blocks[i]["name"] as? String ?? "", arguments: args))]
        case "message_delta":
            if let s = (obj["delta"] as? [String: Any])?["stop_reason"] as? String { stop = s }
            let usage = obj["usage"] as? [String: Any]
            output = (usage?["output_tokens"] as? Int) ?? output
        case "message_stop":
            finished = true
            let kept = blocks.filter { !$0.isEmpty }
            let raw = (try? JSONSerialization.data(withJSONObject: kept)).map { String(decoding: $0, as: UTF8.self) }
            return [.done(raw: raw, input: input, output: output, refused: stop == "refusal")]
        case "error":
            let e = obj["error"] as? [String: Any]
            let kind = e?["type"] as? String
            let message = e?["message"] as? String ?? "Anthropic stopped with an error."
            throw PhoneProviderError(message: kind == "overloaded_error" ? "Anthropic is overloaded right now. Try again shortly." : message)
        default: break
        }
        return []
    }

    private static func tokens(_ usage: [String: Any]?) -> Int {
        guard let usage else { return 0 }
        return ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].reduce(0) { $0 + ((usage[$1] as? Int) ?? 0) }
    }
}

// MARK: Apple on-device

/// Apple's on-device model (Foundation Models, iOS 26): free, offline, private. Its window is small,
/// so the conversation goes in as plain text, oldest dropped first.
nonisolated struct OnDeviceProvider: PhoneProvider {
    /// What fits beside the reply in its window, in characters (about 4 to a token).
    static let budget = 9_000

    static var isAvailable: Bool {
        #if canImport(FoundationModels)
        if case .available = SystemLanguageModel.default.availability { return true }
        #endif
        return false
    }

    /// The conversation as one prompt: earlier turns as a transcript, the newest message last.
    static func prompt(_ messages: [PhoneMessage]) -> String {
        guard let last = messages.last else { return "" }
        var earlier: [String] = []
        var used = last.text.count
        for m in messages.dropLast().reversed() {
            let line = "\(m.role == .user ? "User" : m.role == .tool ? "Tool result" : "Assistant"): \(m.text)"
            if used + line.count > budget { break }
            used += line.count
            earlier.insert(line, at: 0)
        }
        if earlier.isEmpty { return last.text }
        return "The conversation so far:\n\n" + earlier.joined(separator: "\n\n") + "\n\nThe user now says:\n\n" + last.text
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        AsyncThrowingStream { continuation in
            #if canImport(FoundationModels)
            let task = Task {
                do {
                    let session = LanguageModelSession(instructions: system)
                    var sent = ""
                    for try await snapshot in session.streamResponse(to: Self.prompt(messages)) {
                        let now = snapshot.content
                        if now.hasPrefix(sent) {
                            let delta = String(now.dropFirst(sent.count))
                            if !delta.isEmpty { continuation.yield(.text(delta)) }
                        }
                        sent = now
                    }
                    continuation.yield(.done(raw: nil, input: 0, output: 0, refused: false))
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish(throwing: CancellationError())
                } catch let e as LanguageModelSession.GenerationError {
                    continuation.finish(throwing: PhoneProviderError(message: Self.explain(e)))
                } catch {
                    continuation.finish(throwing: PhoneProviderError(message: error.localizedDescription))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
            #else
            continuation.finish(throwing: PhoneProviderError(message: "Apple Intelligence isn't on this device."))
            #endif
        }
    }

    #if canImport(FoundationModels)
    static func explain(_ e: LanguageModelSession.GenerationError) -> String {
        switch e {
        case .exceededContextWindowSize: "The conversation is longer than the on-device model can hold. Start a new thread, or switch to a provider with a larger window."
        case .guardrailViolation: "Apple's on-device model declined to answer that."
        case .unsupportedLanguageOrLocale: "The on-device model doesn't support this language."
        case .rateLimited: "The on-device model is busy. Try again in a moment."
        default: e.localizedDescription
        }
    }
    #endif
}
