import Foundation

/// OpenAI's Responses API, streamed, as ChatGPT plan usage takes it (developers.openai.com/siwc,
/// "Preview limitations"): nothing stored at OpenAI, so every request carries the conversation;
/// instructions apart from it; tools in a namespace; none of the fields that route refuses.
nonisolated struct ResponsesProvider: PhoneProvider {
    /// The account's client id: whose plan this is, and whose reasoning may be sent back.
    var account: String
    var endpoint: URL
    /// A token that's good now; `refused`, the one that just wasn't.
    var token: @Sendable (_ refused: String?) async throws -> String
    var session: URLSession = .accounts
    /// Waits before another try (tests don't).
    var pause: @Sendable (Duration) async throws -> Void = { try await Task.sleep(for: $0) }
    /// Told when the plan's limit is reached (true) and when an answer came whole (false).
    var limited: @Sendable (Bool) -> Void = { _ in }

    func getReady(system: String) { session.connect(to: endpoint) }

    static let namespace = "trek"

    static func body(account: String, model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec], final: Bool = false) -> [String: Any] {
        var body: [String: Any] = [
            "model": model,
            "instructions": system,
            "input": messages.flatMap { input($0, account: account, model: model) },
            "store": false,
            "stream": true,
            // What it reasoned comes back sealed, to send along next time: nothing is stored there.
            "include": ["reasoning.encrypted_content"],
        ]
        var reasoning: [String: Any] = ["summary": "auto"]
        if let effort, !effort.isEmpty { reasoning["effort"] = effort }
        body["reasoning"] = reasoning
        if !tools.isEmpty {
            body["tools"] = [[
                "type": "namespace", "name": namespace, "description": "What Trek can do on this device.",
                "tools": tools.map { ["type": "function", "name": $0.name, "description": $0.description, "parameters": $0.schemaObject, "strict": false] as [String: Any] },
            ] as [String: Any]]
            if final { body["tool_choice"] = "none" }
        }
        return body
    }

    /// One message as input items.
    static func input(_ m: PhoneMessage, account: String, model: String) -> [[String: Any]] {
        switch m.role {
        case .user:
            var parts: [[String: Any]] = [["type": "input_text", "text": m.text.isEmpty ? "What's in this picture?" : m.text]]
            for p in m.pictures { parts.append(["type": "input_image", "image_url": "data:\(p.mime);base64,\(p.data.base64EncodedString())"]) }
            return [["type": "message", "role": "user", "content": parts]]
        case .tool:
            return [["type": "function_call_output", "call_id": m.call?.id ?? "", "output": m.text.isEmpty ? "(empty)" : m.text]]
        case .assistant:
            if let raw = m.raw, let kept = Kept(raw) {
                // Reasoning is sealed for the account and model that wrote it; another can't open it.
                let same = kept.account == account && kept.model == model
                let items = kept.items.filter { $0["type"] as? String != "reasoning" || (same && $0["encrypted_content"] is String) }
                // Only an answer whose calls are the ones the conversation answers.
                let calls = items.filter { $0["type"] as? String == "function_call" }.compactMap { $0["call_id"] as? String }
                if !items.isEmpty, Set(calls) == Set(m.calls.map(\.id)) { return items }
            }
            // Another provider's answer (the thread changed model): its words and calls.
            var out: [[String: Any]] = []
            if !m.text.isEmpty || m.calls.isEmpty {
                out.append(["type": "message", "role": "assistant", "content": [["type": "output_text", "text": m.text.isEmpty ? "…" : m.text]]])
            }
            for c in m.calls {
                out.append(["type": "function_call", "call_id": c.id, "namespace": namespace, "name": c.name, "arguments": c.arguments])
            }
            return out
        }
    }

    /// An answer's items as they came, to send back unchanged, and whose they are. An object, so
    /// Anthropic's reader (an array) never takes it for its own.
    struct Kept {
        var account: String
        var model: String
        var items: [[String: Any]]

        init(account: String, model: String, items: [[String: Any]]) {
            self.account = account
            self.model = model
            self.items = items
        }

        init?(_ raw: String) {
            guard let o = (try? JSONSerialization.jsonObject(with: Data(raw.utf8))) as? [String: Any],
                  let items = o["responses"] as? [[String: Any]] else { return nil }
            self.init(account: o["account"] as? String ?? "", model: o["model"] as? String ?? "", items: items)
        }

        var raw: String? {
            (try? JSONSerialization.data(withJSONObject: ["responses": items, "account": account, "model": model]))
                .map { String(decoding: $0, as: UTF8.self) }
        }
    }

    // MARK: Answering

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
                    let body = try JSONSerialization.data(withJSONObject: Self.body(account: account, model: model, effort: effort, system: system, messages: messages, tools: tools, final: final))
                    let bytes = try await open(body)
                    var parser = ResponsesStream(account: account, model: model)
                    for try await line in bytes.lines {
                        guard line.hasPrefix("data:") else { continue }
                        for out in try parser.take(line.dropFirst(5).trimmingCharacters(in: .whitespaces)) { continuation.yield(out) }
                        if parser.completed { break }
                    }
                    guard parser.completed else { throw PhoneProviderError(message: "The answer from ChatGPT stopped part way.") }
                    limited(false)
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish(throwing: CancellationError())
                } catch let e as URLError where e.code == .cancelled {
                    continuation.finish(throwing: CancellationError())
                } catch let e as URLError {
                    continuation.finish(throwing: PhoneProviderError(message: "ChatGPT couldn't be reached: \(e.localizedDescription)"))
                } catch let e as Limit {
                    limited(true)
                    continuation.finish(throwing: PhoneLimitReached(words: e.words))
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// Sends `body` until the stream opens: once more with a renewed token when the first was
    /// refused, and twice more when OpenAI says it's busy. Nothing is sent again once it streams.
    private func open(_ body: Data) async throws -> URLSession.AsyncBytes {
        var refused: String?
        var busy = 0
        while true {
            let token = try await token(refused)
            var req = URLRequest(url: endpoint, timeoutInterval: 600)
            req.httpMethod = "POST"
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.setValue("text/event-stream", forHTTPHeaderField: "Accept")
            req.httpBody = body
            let (bytes, response) = try await session.bytes(for: req, delegate: StayPut())
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            if status == 200 { return bytes }
            var data = Data()
            for try await byte in bytes {
                data.append(byte)
                if data.count >= OpenAIChatProvider.maxErrorBytes { break }
            }
            if status == 401, refused == nil {
                refused = token
                continue
            }
            if status == 503, busy < 2 {
                busy += 1
                try await pause(.seconds(busy * 2))
                continue
            }
            throw Self.failure(status: status, data: data)
        }
    }

    // MARK: What went wrong

    /// The plan's limit, or this app's share of it.
    struct Limit: LocalizedError {
        var words = "Usage limit reached. Look at your plan's limit and Trek's in ChatGPT's settings."
        var errorDescription: String? { words }
    }

    /// A refusal before the stream opened: OpenAI's error object, or `{"detail":…}`.
    static func failure(status: Int, data: Data) -> Error {
        let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        let e = o?["error"] as? [String: Any]
        let detail = (e?["message"] as? String) ?? (o?["detail"] as? String) ?? ""
        return failure(code: e?["code"] as? String, param: e?["param"] as? String, detail: detail, status: status)
    }

    static func failure(code: String?, param: String? = nil, detail: String, status: Int?) -> Error {
        func words(_ s: String) -> PhoneProviderError { PhoneProviderError(message: detail.isEmpty ? s : "\(s) \(detail)") }
        let settings = "Settings › \(ThisDevice.name) › ChatGPT"
        switch code {
        case "subscription_sharing_usage_limit_exceeded": return Limit()
        case "subscription_sharing_user_not_eligible": return words("This ChatGPT account or workspace can't use its plan in other apps.")
        case "subscription_sharing_usage_unavailable", "subscription_sharing_user_unavailable":
            return PhoneProviderError(message: "ChatGPT can't check your plan right now. Try again in a few minutes.")
        case "subscription_sharing_unsupported_capability":
            return words("Your ChatGPT plan doesn't take this request\(param.map { " (\($0))" } ?? "").")
        case "subscription_sharing_invalid_user": return PhoneProviderError(message: "ChatGPT didn't accept the sign-in. Sign in again in \(settings).")
        case "chatpass_v2_scope_not_authorized", "chatpass_v2_invalid_authorization_context":
            return PhoneProviderError(message: "Trek isn't allowed to use this ChatGPT plan. Turn it on in \(settings).")
        case "context_length_exceeded": return PhoneProviderError(message: "The conversation is longer than this model can hold. Start a new thread, or pick a model with a larger window.")
        case "rate_limit_exceeded": return words("ChatGPT is getting requests too fast. Try again in a minute.")
        case "server_is_overloaded", "slow_down": return PhoneProviderError(message: "ChatGPT is overloaded right now. Try again shortly.")
        default: break
        }
        switch status {
        case 401?: return PhoneProviderError(message: "ChatGPT didn't accept the sign-in. Sign in again in \(settings).")
        case 403?: return words("ChatGPT won't run this here.")
        case 404?: return words("ChatGPT doesn't offer that model on this account. Pick another in the model menu.")
        case 413?: return words("The message is too large for ChatGPT (pictures count).")
        case 429?: return words("ChatGPT is getting requests too fast. Try again in a minute.")
        case 503?: return PhoneProviderError(message: "ChatGPT can't take requests right now. Try again in a few minutes.")
        case .some(500...599): return PhoneProviderError(message: "ChatGPT is having trouble right now (\(status!)). Try again shortly.")
        default: return PhoneProviderError(message: detail.isEmpty ? "ChatGPT refused the request." : detail)
        }
    }
}

/// Reads the Responses API's events into `PhoneEvent`s, keeping the answer's items whole.
nonisolated struct ResponsesStream {
    var account: String
    var model: String
    /// Finished items by their place in the answer.
    private var items: [Int: [String: Any]] = [:]
    private var refused = false
    /// Words came as they were written (a server may send only the whole).
    private var streamed = false
    private(set) var completed = false

    init(account: String, model: String) {
        self.account = account
        self.model = model
    }

    mutating func take(_ payload: String) throws -> [PhoneEvent] {
        guard payload != "[DONE]", let o = (try? JSONSerialization.jsonObject(with: Data(payload.utf8))) as? [String: Any] else { return [] }
        switch o["type"] as? String {
        case "response.output_text.delta":
            let t = o["delta"] as? String ?? ""
            streamed = true
            return t.isEmpty ? [] : [.text(t)]
        case "response.refusal.delta":
            refused = true
            streamed = true
            let t = o["delta"] as? String ?? ""
            return t.isEmpty ? [] : [.text(t)]
        case "response.reasoning_summary_part.added":
            // Its summary comes in parts, each a paragraph.
            return (o["summary_index"] as? Int ?? 0) > 0 ? [.reasoning("\n\n")] : []
        case "response.reasoning_summary_text.delta":
            let t = o["delta"] as? String ?? ""
            return t.isEmpty ? [] : [.reasoning(t)]
        case "response.output_item.done":
            guard let item = o["item"] as? [String: Any] else { return [] }
            items[o["output_index"] as? Int ?? items.count] = item
            guard item["type"] as? String == "function_call" else { return [] }
            guard let name = item["name"] as? String, !name.isEmpty, let call = item["call_id"] as? String, !call.isEmpty else {
                throw PhoneProviderError(message: "ChatGPT asked for a tool without naming it, so nothing was run.")
            }
            let args = (item["arguments"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            return [.toolCall(PhoneToolCall(id: call, name: name, arguments: args.isEmpty ? "{}" : args))]
        case "response.completed":
            completed = true
            let r = o["response"] as? [String: Any]
            let usage = r?["usage"] as? [String: Any]
            var kept = items.keys.sorted().compactMap { items[$0] }
            if kept.isEmpty { kept = r?["output"] as? [[String: Any]] ?? [] }
            var out: [PhoneEvent] = []
            // Words that came only whole.
            for m in kept where m["type"] as? String == "message" && !streamed {
                let text = (m["content"] as? [[String: Any]] ?? []).compactMap { $0["text"] as? String ?? $0["refusal"] as? String }.joined()
                if !text.isEmpty { out.append(.text(text)) }
            }
            out.append(.done(raw: ResponsesProvider.Kept(account: account, model: model, items: kept).raw,
                             input: usage?["input_tokens"] as? Int ?? 0, output: usage?["output_tokens"] as? Int ?? 0, refused: refused))
            return out
        case "response.failed":
            let e = (o["response"] as? [String: Any])?["error"] as? [String: Any]
            throw ResponsesProvider.failure(code: e?["code"] as? String, detail: e?["message"] as? String ?? "", status: nil)
        case "response.incomplete":
            let why = ((o["response"] as? [String: Any])?["incomplete_details"] as? [String: Any])?["reason"] as? String
            throw PhoneProviderError(message: why == "content_filter" ? "OpenAI's filter stopped this answer."
                                     : why == "max_output_tokens" ? "The answer reached its length limit. Ask it to carry on."
                                     : "ChatGPT stopped before the answer was finished. Try again.")
        case "error":
            let e = o["error"] as? [String: Any] ?? o
            throw ResponsesProvider.failure(code: e["code"] as? String, param: e["param"] as? String, detail: e["message"] as? String ?? "", status: o["status"] as? Int)
        default:
            return []
        }
    }
}
