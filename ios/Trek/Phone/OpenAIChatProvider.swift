import Foundation

/// The OpenAI Chat Completions wire, streamed: what the desktop's Direct loop speaks to OpenAI,
/// Google's OpenAI-compatible endpoint, OpenRouter, DeepSeek, xAI, Mistral and Groq
/// (`Wire::OpenAiChat`). Text, reasoning (`reasoning_content`, `reasoning`) and tool calls come
/// back as `PhoneEvent`s.
nonisolated struct OpenAIChatProvider: PhoneProvider {
    var provider: PhoneProviderInfo
    var key: String
    var session: URLSession = .shared

    var endpoint: URL { URL(string: provider.baseURL + "/chat/completions")! }

    func request(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool = false) throws -> URLRequest {
        var req = URLRequest(url: endpoint)
        req.httpMethod = "POST"
        req.timeoutInterval = 600
        req.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("text/event-stream", forHTTPHeaderField: "Accept")
        if provider.id == "openrouter" {
            // OpenRouter's app attribution (its docs' optional headers).
            req.setValue("https://trekdesktop.com", forHTTPHeaderField: "HTTP-Referer")
            req.setValue("Trek", forHTTPHeaderField: "X-Title")
        }
        req.httpBody = try JSONSerialization.data(withJSONObject: Self.body(provider: provider, model: model, effort: effort, system: system, messages: messages, tools: tools, final: final))
        return req
    }

    static func body(provider: PhoneProviderInfo, model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool = false) -> [String: Any] {
        var msgs: [[String: Any]] = [["role": "system", "content": system]]
        for m in messages {
            switch m.role {
            case .user:
                if m.pictures.isEmpty {
                    msgs.append(["role": "user", "content": m.text.isEmpty ? "(picture)" : m.text])
                } else {
                    var parts: [[String: Any]] = [["type": "text", "text": m.text.isEmpty ? "What's in this picture?" : m.text]]
                    for p in m.pictures {
                        parts.append(["type": "image_url", "image_url": ["url": "data:\(p.mime);base64,\(p.data.base64EncodedString())"]])
                    }
                    msgs.append(["role": "user", "content": parts])
                }
            case .assistant:
                var a: [String: Any] = ["role": "assistant", "content": m.text]
                if !m.calls.isEmpty {
                    a["tool_calls"] = m.calls.map { c -> [String: Any] in
                        var call: [String: Any] = ["id": c.id, "type": "function", "function": ["name": c.name, "arguments": c.arguments]]
                        if let extra = c.extra, let obj = try? JSONSerialization.jsonObject(with: Data(extra.utf8)) { call["extra_content"] = obj }
                        return call
                    }
                    if m.text.isEmpty { a["content"] = NSNull() }
                    // DeepSeek refuses a tool call sent back without the reasoning that led to it
                    // while thinking is on; any text will do where none was kept (`direct.rs`).
                    if provider.id == "deepseek" {
                        a["reasoning_content"] = m.reasoning.flatMap { $0.isEmpty ? nil : $0 } ?? " "
                    }
                }
                msgs.append(a)
            case .tool:
                msgs.append(["role": "tool", "tool_call_id": m.call?.id ?? "", "content": m.text.isEmpty ? "(empty)" : m.text])
            }
        }
        var body: [String: Any] = ["model": model, "messages": msgs, "stream": true]
        if provider.streamUsage { body["stream_options"] = ["include_usage": true] }
        if !tools.isEmpty { body["tools"] = tools.map(\.openAIFunction) }
        if final, !tools.isEmpty { body["tool_choice"] = "none" }
        if let effort, !effort.isEmpty {
            switch provider.id {
            case "openrouter": body["reasoning"] = ["effort": effort]
            case "openai", "google": body["reasoning_effort"] = effort
            default: break
            }
        }
        return body
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages, tools: [])
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages, tools: tools, final: false)
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool) -> AsyncThrowingStream<PhoneEvent, Error> {
        let name = provider.name
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let req = try request(model: model, effort: effort, system: system, messages: messages, tools: tools, final: final)
                    let (bytes, response) = try await session.bytes(for: req)
                    let status = (response as? HTTPURLResponse)?.statusCode ?? 0
                    if status != 200 {
                        // At most 20 kB of it, however it's split into lines.
                        var body = Data()
                        for try await byte in bytes {
                            body.append(byte)
                            if body.count >= Self.maxErrorBytes { break }
                        }
                        throw PhoneProviderError(message: Self.explain(provider: provider, status: status, body: String(decoding: body, as: UTF8.self)))
                    }
                    var parser = OpenAIChatStream()
                    for try await line in bytes.lines {
                        guard line.hasPrefix("data:") else { continue }
                        let payload = line.dropFirst(5).trimmingCharacters(in: .whitespaces)
                        for out in try parser.take(payload, provider: name) { continuation.yield(out) }
                        if parser.finished { break }
                    }
                    for out in try parser.finish(provider: name) { continuation.yield(out) }
                    if !parser.sawFinish { throw PhoneProviderError(message: "The answer from \(name) stopped part way.") }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish(throwing: CancellationError())
                } catch let e as URLError where e.code == .cancelled {
                    continuation.finish(throwing: CancellationError())
                } catch let e as URLError {
                    continuation.finish(throwing: PhoneProviderError(message: "\(name) couldn't be reached: \(e.localizedDescription)"))
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    static let maxErrorBytes = 20_000

    /// An error answer in words (`direct/failure.rs`'s classes).
    static func explain(provider: PhoneProviderInfo, status: Int, body: String) -> String {
        let json = try? JSONSerialization.jsonObject(with: Data(body.utf8))
        // `{"error":{"message":…}}`, `{"message":…}`, `{"detail":…}`, or Google's
        // `[{"error":{"message":…}}]`.
        let obj = (json as? [String: Any]) ?? (json as? [[String: Any]])?.first
        let detail = ((obj?["error"] as? [String: Any])?["message"] as? String) ?? (obj?["message"] as? String) ?? (obj?["detail"] as? String) ?? ""
        let name = provider.name
        switch status {
        case 401: return "\(name) refused the API key. Check it in Settings › \(ThisDevice.name) › Models."
        case 402: return "\(name) says the account is out of credit. \(detail)"
        case 403: return "This key isn't allowed to do that on \(name). \(detail)"
        case 404: return "\(name) doesn't know that model on this key. \(detail)"
        case 413: return "The message is too large for \(name) (pictures count). \(detail)"
        case 429: return "\(name)'s rate limit for this key was reached. Try again in a minute. \(detail)"
        case 500...599: return "\(name) is having trouble right now (\(status)). Try again shortly."
        case 400, 422: return detail.isEmpty ? "\(name) refused the request." : detail
        default: return "\(name) answered with an error (\(status)). \(detail)"
        }
    }
}

/// Reads Chat Completions' stream chunks into `PhoneEvent`s, putting each tool call back
/// together from its pieces (they arrive by `index`, the arguments a few characters at a time).
nonisolated struct OpenAIChatStream {
    private struct Partial { var id = ""; var name = ""; var arguments = ""; var extra: String? }
    private var calls: [Int: Partial] = [:]
    private var input = 0
    private var output = 0
    /// The last `finish_reason` given (`stop`, `tool_calls`, `length`…).
    private(set) var finishReason: String?
    private(set) var finished = false
    /// A `finish_reason` or `[DONE]` arrived: the answer is whole.
    private(set) var sawFinish = false

    mutating func take(_ payload: String, provider: String) throws -> [PhoneEvent] {
        if payload == "[DONE]" {
            sawFinish = true
            finished = true
            return []
        }
        guard let obj = try? JSONSerialization.jsonObject(with: Data(payload.utf8)) as? [String: Any] else { return [] }
        if let e = obj["error"] as? [String: Any] {
            throw PhoneProviderError(message: (e["message"] as? String).map { "\(provider): \($0)" } ?? "\(provider) stopped with an error.")
        }
        if let usage = obj["usage"] as? [String: Any] {
            input = usage["prompt_tokens"] as? Int ?? input
            output = usage["completion_tokens"] as? Int ?? output
        }
        var out: [PhoneEvent] = []
        for choice in obj["choices"] as? [[String: Any]] ?? [] {
            let delta = choice["delta"] as? [String: Any] ?? [:]
            if let r = (delta["reasoning_content"] as? String) ?? (delta["reasoning"] as? String), !r.isEmpty { out.append(.reasoning(r)) }
            if let t = delta["content"] as? String, !t.isEmpty { out.append(.text(t)) }
            for (n, c) in (delta["tool_calls"] as? [[String: Any]] ?? []).enumerated() {
                let i = c["index"] as? Int ?? n
                var p = calls[i] ?? Partial()
                if let id = c["id"] as? String, !id.isEmpty { p.id = id }
                let f = c["function"] as? [String: Any] ?? [:]
                if let name = f["name"] as? String, !name.isEmpty { p.name = name }
                p.arguments += f["arguments"] as? String ?? ""
                if let extra = c["extra_content"], let data = try? JSONSerialization.data(withJSONObject: extra) {
                    p.extra = String(decoding: data, as: UTF8.self)
                }
                calls[i] = p
            }
            if let reason = choice["finish_reason"] as? String, !reason.isEmpty {
                sawFinish = true
                finishReason = reason
            }
        }
        return out
    }

    /// The calls the answer made, then its end. A call from an answer cut off at its length
    /// limit, or one without a tool's name, is never run: the answer fails instead.
    mutating func finish(provider: String) throws -> [PhoneEvent] {
        let parts = calls.keys.sorted().compactMap { calls[$0] }
        calls = [:]
        if !parts.isEmpty, finishReason == "length" {
            throw PhoneProviderError(message: "The answer from \(provider) reached its length limit in the middle of a tool call, so the tool wasn't run.")
        }
        if parts.contains(where: { $0.name.isEmpty }) {
            throw PhoneProviderError(message: "\(provider) asked for a tool without naming it, so nothing was run.")
        }
        var out: [PhoneEvent] = parts.map { p in
            let args = p.arguments.trimmingCharacters(in: .whitespacesAndNewlines)
            return .toolCall(PhoneToolCall(id: p.id.isEmpty ? PhoneToolCall.newId() : p.id, name: p.name, arguments: args.isEmpty ? "{}" : args, extra: p.extra))
        }
        out.append(.done(raw: nil, input: input, output: output, refused: false))
        return out
    }
}
