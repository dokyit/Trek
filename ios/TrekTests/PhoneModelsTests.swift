import Foundation
import Testing
@testable import Trek

/// Models on the phone (docs/PHONE_STANDALONE.md): the providers the desktop calls with a key,
/// their wires and model lists, OpenRouter's sign-in, the tools a turn can call, and the local
/// models' catalogue, fit and storage.
@MainActor
struct PhoneModelsTests {
    private static let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// A key-shaped string made at run time (never a literal: secret scanning).
    private static func fakeKey() -> String { ["test", UUID().uuidString.lowercased()].joined(separator: "-") }

    // MARK: Providers

    @Test func theProvidersAreTheDesktopsCloudProvidersWithTheSameIdsAndAddresses() throws {
        let source = try String(contentsOf: Self.root.appending(path: "crates/trek-core/src/catalog.rs"), encoding: .utf8)
        let block = try #require(source.range(of: "pub const DIRECT_PROVIDERS").map { String(source[$0.lowerBound...]) })
        var desktop: [(id: String, url: String, local: Bool)] = []
        for chunk in block.components(separatedBy: "DirectProvider {").dropFirst() {
            func field(_ name: String) -> String? {
                guard let r = chunk.range(of: "\(name): \"") else { return nil }
                return String(chunk[r.upperBound...].prefix { $0 != "\"" })
            }
            guard let id = field("id"), let url = field("base_url") else { continue }
            desktop.append((id, url, chunk.contains("local: true")))
            if chunk.contains("];") { break }
        }
        let cloud = desktop.filter { !$0.local }
        #expect(cloud.count == 8)
        #expect(PhoneCatalog.providers.map(\.id) == cloud.map(\.id), "same providers, same order")
        for p in PhoneCatalog.providers {
            let d = try #require(cloud.first { $0.id == p.id })
            #expect(p.baseURL == d.url, "\(p.id)")
            #expect(AgentLogo.asset(p.agentKey) != nil, "\(p.id) has its logo")
        }
    }

    @Test func aModelListKeepsChatModelsNamedAsTheProviderNamesThem() throws {
        let openai = #"{"data":[{"id":"gpt-5.5","created":20},{"id":"text-embedding-3-large","created":30},{"id":"gpt-5.5-mini","created":25},{"id":"whisper-1"},{"id":"o4-mini","created":10},{"id":"gpt-image-1"},{"id":"dall-e-3"}]}"#
        let models = PhoneCatalog.models(from: Data(openai.utf8), provider: "openai")
        #expect(models.map(\.id) == ["gpt-5.5-mini", "gpt-5.5", "o4-mini"], "newest first, no embeddings, speech or images")
        #expect(models.first?.label == "GPT-5.5 Mini")
        #expect(models.allSatisfy { $0.efforts == PhoneCatalog.reasoningEfforts })

        let google = #"{"data":[{"id":"models/gemini-3-pro","display_name":"Gemini 3 Pro"},{"id":"models/text-embedding-004"},{"id":"models/imagen-4"}]}"#
        let g = PhoneCatalog.models(from: Data(google.utf8), provider: "google")
        #expect(g.map(\.id) == ["gemini-3-pro"] && g.first?.label == "Gemini 3 Pro", "Google's `models/` prefix goes")

        let router = #"{"data":[{"id":"anthropic/claude-opus-5-5","name":"Anthropic: Claude Opus 5.5","created":2,"supported_parameters":["tools","reasoning"],"reasoning":{"supported_efforts":["high","max","low"]}},{"id":"meta/llama","name":"Llama","created":1,"supported_parameters":["tools"]}]}"#
        let r = PhoneCatalog.models(from: Data(router.utf8), provider: "openrouter")
        #expect(r.map(\.label) == ["Anthropic: Claude Opus 5.5", "Llama"])
        #expect(r[0].efforts == ["low", "high"] && r[1].efforts == nil, "efforts as its list says, ones the wire takes")
        let makers = #"{"data":[{"id":"google/nano-picture","architecture":{"output_modalities":["image","text"]}},{"id":"google/song","architecture":{"output_modalities":["text","audio"]}},{"id":"x/chat:batch","architecture":{"output_modalities":["text"]}},{"id":"openrouter/auto","architecture":{"output_modalities":["text","image"]}},{"id":"x/chat","architecture":{"output_modalities":["text"]}}]}"#
        #expect(PhoneCatalog.models(from: Data(makers.utf8), provider: "openrouter").map(\.id) == ["openrouter/auto", "x/chat"],
                "picture, song and batch models aren't chats; OpenRouter's own router is")
        #expect(PhoneCatalog.models(from: Data("nonsense".utf8), provider: "groq").isEmpty)
    }

    @Test func aProviderIsOfferedOnceItHasAKeyAndItsModels() {
        let p = PhoneCatalog.provider("groq")!
        PhoneModelLists.forget(p.id)
        #expect(PhoneAgents.agent(for: p) == nil, "no list read yet: nothing to pick")
        PhoneModelLists.store([ModelOption(id: "llama-3.3-70b-versatile", label: "Llama 3.3 70B")], for: p.id)
        let a = PhoneAgents.agent(for: p)
        #expect(a?.key == "direct:groq" && a?.defaultModel == "llama-3.3-70b-versatile" && a?.logo == "groq")
        #expect(PhoneAgents.provider(for: "direct:groq") == nil || PhoneKeys.has("groq"), "no key, no provider")
        PhoneModelLists.forget(p.id)
        #expect(PhoneAgents.agent(for: PhoneCatalog.provider("anthropic")!)?.models.count == 4, "Anthropic's named models")
    }

    @Test func theChatWireSendsPicturesToolCallsAndTheirResults() throws {
        let call = PhoneToolCall(id: "call_1", name: "web_fetch", arguments: #"{"url":"https://example.com"}"#, extra: #"{"google":{"thought_signature":"sig"}}"#)
        let messages = [PhoneMessage(role: .user, text: "look", pictures: [(Data([1, 2]), "image/png")]),
                        PhoneMessage(role: .assistant, text: "", calls: [call]),
                        .toolResult(call, output: "page text"),
                        PhoneMessage(role: .user, text: "thanks")]
        let p = try #require(PhoneCatalog.provider("openai"))
        let body = OpenAIChatProvider.body(provider: p, model: "gpt-5.5", effort: "high", system: "Be brief.", messages: messages, tools: PhoneTools.all)
        let msgs = try #require(body["messages"] as? [[String: Any]])
        #expect(msgs.map { $0["role"] as? String } == ["system", "user", "assistant", "tool", "user"])
        let parts = try #require(msgs[1]["content"] as? [[String: Any]])
        #expect((parts[1]["image_url"] as? [String: Any])?["url"] as? String == "data:image/png;base64,AQI=")
        let calls = try #require(msgs[2]["tool_calls"] as? [[String: Any]])
        #expect((calls[0]["function"] as? [String: Any])?["arguments"] as? String == call.arguments)
        #expect(((calls[0]["extra_content"] as? [String: Any])?["google"] as? [String: Any])?["thought_signature"] as? String == "sig", "Gemini's signature goes back")
        #expect(msgs[2]["content"] is NSNull)
        #expect(msgs[3]["tool_call_id"] as? String == "call_1" && msgs[3]["content"] as? String == "page text")
        #expect(body["reasoning_effort"] as? String == "high")
        #expect((body["tools"] as? [[String: Any]])?.count == 1)
        #expect((body["stream_options"] as? [String: Any])?["include_usage"] as? Bool == true)

        let router = OpenAIChatProvider.body(provider: PhoneCatalog.provider("openrouter")!, model: "x", effort: "low", system: "", messages: [], tools: [])
        #expect((router["reasoning"] as? [String: Any])?["effort"] as? String == "low" && router["tools"] == nil)
        let mistral = OpenAIChatProvider.body(provider: PhoneCatalog.provider("mistral")!, model: "x", effort: nil, system: "", messages: [], tools: [])
        #expect(mistral["stream_options"] == nil, "Mistral is sent no stream_options")
    }

    @Test func theChatStreamPutsToolCallsBackTogether() throws {
        var s = OpenAIChatStream()
        var events: [PhoneEvent] = []
        for chunk in [#"{"choices":[{"delta":{"reasoning_content":"hmm"}}]}"#,
                      #"{"choices":[{"delta":{"content":"Let me look."}}]}"#,
                      #"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c9","function":{"name":"web_fetch","arguments":"{\"url\":"}}]}}]}"#,
                      #"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"https://a.b\"}"}}]}}]}"#,
                      #"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
                      #"{"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":7}}"#, "[DONE]"] {
            events += try s.take(chunk, provider: "OpenAI API")
        }
        events += s.finish()
        #expect(s.sawFinish)
        guard events.count == 4, case .reasoning("hmm") = events[0], case .text("Let me look.") = events[1],
              case .toolCall(let call) = events[2], case .done(_, 12, 7, false) = events[3] else {
            Issue.record("unexpected: \(events)"); return
        }
        #expect(call.id == "c9" && call.name == "web_fetch" && call.input["url"] as? String == "https://a.b")

        var failing = OpenAIChatStream()
        #expect(throws: PhoneProviderError.self) { try failing.take(#"{"error":{"message":"bad"}}"#, provider: "Groq") }
        let p = PhoneCatalog.provider("deepseek")!
        #expect(OpenAIChatProvider.explain(provider: p, status: 401, body: "").contains("DeepSeek refused the API key"))
        #expect(OpenAIChatProvider.explain(provider: p, status: 400, body: #"{"error":{"message":"no such model"}}"#) == "no such model")
        #expect(OpenAIChatProvider.explain(provider: p, status: 402, body: "").contains("out of credit"))
    }

    @Test func anthropicsStreamGivesToolCallsAndKeepsThemInTheAnswer() throws {
        var s = AnthropicStream()
        func feed(_ json: String) throws -> [PhoneEvent] { try s.take(event: "", data: Data(json.utf8)) }
        _ = try feed(#"{"type":"message_start","message":{"usage":{"input_tokens":5}}}"#)
        _ = try feed(#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"web_fetch","input":{}}}"#)
        _ = try feed(#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"url\": \"https://"}}"#)
        _ = try feed(#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"x.org\"}"}}"#)
        let stop = try feed(#"{"type":"content_block_stop","index":0}"#)
        guard case .toolCall(let call) = stop.first else { Issue.record("no call: \(stop)"); return }
        #expect(call.id == "toolu_1" && call.input["url"] as? String == "https://x.org")
        _ = try feed(#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}"#)
        let done = try feed(#"{"type":"message_stop"}"#)
        guard case .done(let raw?, _, _, _) = done.first else { Issue.record("no end"); return }
        let blocks = try #require(try JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [[String: Any]])
        #expect((blocks[0]["input"] as? [String: Any])?["url"] as? String == "https://x.org", "the call goes back whole")
    }

    @Test func anthropicsBodyPutsToolResultsFirstInOneUserMessage() throws {
        let call = PhoneToolCall(id: "toolu_1", name: "web_fetch", arguments: #"{"url":"https://x.org"}"#)
        // An answer from another provider (no Anthropic blocks), its tool's result, then the user.
        let body = AnthropicProvider.body(model: "claude-opus-5-5", effort: nil, system: "s",
                                          messages: [PhoneMessage(role: .user, text: "read it"),
                                                     PhoneMessage(role: .assistant, text: "Reading.", calls: [call]),
                                                     .toolResult(call, output: "nope", failed: true),
                                                     PhoneMessage(role: .user, text: "and?")],
                                          tools: PhoneTools.all)
        let msgs = try #require(body["messages"] as? [[String: Any]])
        #expect(msgs.map { $0["role"] as? String } == ["user", "assistant", "user"])
        let answer = try #require(msgs[1]["content"] as? [[String: Any]])
        #expect(answer.map { $0["type"] as? String } == ["text", "tool_use"])
        let last = try #require(msgs[2]["content"] as? [[String: Any]])
        #expect(last.map { $0["type"] as? String } == ["tool_result", "text"])
        #expect(last[0]["tool_use_id"] as? String == "toolu_1" && last[0]["is_error"] as? Bool == true)
        let tools = try #require(body["tools"] as? [[String: Any]])
        #expect(tools.first?["name"] as? String == "web_fetch" && tools.first?["input_schema"] is [String: Any])
    }

    // MARK: Keys

    @Test func aKeyStaysOnThisDeviceUnlessItsToldToSync() {
        let id = "test-\(UUID().uuidString.prefix(6))"
        let key = Self.fakeKey()
        #expect(PhoneKeys.save(key, for: id))
        #expect(PhoneKeys.key(id) == key && !PhoneKeys.isSynced(id))
        if PhoneKeys.setSynced(true, for: id) {
            #expect(PhoneKeys.key(id) == key && PhoneKeys.isSynced(id), "synced and still read")
            #expect(PhoneKeys.setSynced(false, for: id))
            #expect(!PhoneKeys.isSynced(id) && PhoneKeys.key(id) == key)
        }
        PhoneKeys.remove(id)
        #expect(PhoneKeys.key(id) == nil)
    }

    // MARK: OpenRouter sign-in

    @Test func openRoutersSignInUsesPKCEAndChecksItsState() throws {
        // Worked out by Python's hashlib, not by the code under test.
        #expect(OpenRouterSignIn.challenge("trek-pkce-check-0123456789-abcdefghijklmnopqrstuvwxyz") == "f0tVSCl_69o9vkeUz_0267ae45M5O6coMzP_7es4YCs")
        let r = OpenRouterSignIn.begin()
        #expect(r.verifier.count >= 43 && r.verifier.allSatisfy { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" })
        let q = try #require(URLComponents(url: r.url, resolvingAgainstBaseURL: false)?.queryItems)
        #expect(r.url.host() == "openrouter.ai" && r.url.path() == "/auth")
        #expect(q.first { $0.name == "callback_url" }?.value == "https://trekdesktop.com/auth/openrouter")
        #expect(q.first { $0.name == "code_challenge" }?.value == OpenRouterSignIn.challenge(r.verifier))
        #expect(q.first { $0.name == "code_challenge_method" }?.value == "S256")
        #expect(q.first { $0.name == "state" }?.value == r.state)
        #expect(!r.url.absoluteString.contains(r.verifier), "the verifier never goes in a URL")

        let ok = URL(string: "trek-openrouter://callback?code=abc&state=\(r.state)")!
        #expect(try OpenRouterSignIn.code(from: ok, state: r.state).get() == "abc")
        let other = URL(string: "trek-openrouter://callback?code=abc&state=else")!
        #expect((try? OpenRouterSignIn.code(from: other, state: r.state).get()) == nil, "another sign-in's answer is refused")
        let refused = URL(string: "trek-openrouter://callback")!
        #expect((try? OpenRouterSignIn.code(from: refused, state: r.state).get()) == nil)
    }

    // MARK: Tools

    @Test func webFetchReadsPublicPagesOnly() async {
        for host in ["localhost", "router.local", "10.0.0.1", "192.168.1.1", "172.20.3.4", "127.0.0.1", "169.254.1.1", "[::1]", "fd00::1", "fe80::1", "printer", "100.100.1.1"] {
            #expect(PhoneTools.isPrivate(host), "\(host)")
        }
        for host in ["example.com", "8.8.8.8", "172.32.0.1", "trekdesktop.com", "2606:4700::1111"] {
            #expect(!PhoneTools.isPrivate(host), "\(host)")
        }
        let local = await PhoneTools.run(PhoneToolCall(id: "c", name: "web_fetch", arguments: #"{"url":"http://192.168.0.1/admin"}"#), limit: 1000)
        #expect(local.failed && local.output.contains("private or local"))
        let file = await PhoneTools.run(PhoneToolCall(id: "c", name: "web_fetch", arguments: #"{"url":"file:///etc/hosts"}"#), limit: 1000)
        #expect(file.failed)
        let unknown = await PhoneTools.run(PhoneToolCall(id: "c", name: "bash", arguments: "{}"), limit: 1000)
        #expect(unknown.failed && unknown.output.contains("web_fetch"))
    }

    @Test func aPageIsReadAsText() {
        let html = "<html><head><title>T</title><style>p{}</style></head><body><script>alert(1)</script><h1>Title</h1><p>One &amp; two</p><ul><li>a</li><li>b</li></ul></body></html>"
        #expect(PhoneTools.text(fromHTML: html) == "Title\nOne & two\n- a\n- b")
        let shown = PhoneTools.title(PhoneToolCall(id: "c", name: "web_fetch", arguments: #"{"url":"https://www.swift.org/blog"}"#))
        #expect(shown.kind == .web && shown.title == "Read www.swift.org")
    }

    // MARK: Local models

    @Test func theLocalCatalogueIsPinnedLicensedAndCoversEachNeed() {
        let all = LocalModels.catalogue
        #expect(Set(all.map(\.id)).count == all.count)
        for m in all {
            #expect(m.revision.count == 40 && m.revision.allSatisfy(\.isHexDigit), "\(m.id) is pinned to a commit")
            #expect(m.bytes > 100_000_000 && !m.license.isEmpty && URL(string: m.licenseURL) != nil, "\(m.id)")
            #expect(["mlx-community", "HuggingFaceTB", "lmstudio-community"].contains(m.id.split(separator: "/").first.map(String.init) ?? ""), "\(m.id) is from a known publisher")
        }
        for use in LocalModel.Use.allCases {
            #expect(all.contains { $0.use == use }, "\(use) has a model")
        }
        #expect(all.contains { $0.tools } && all.contains { $0.vision } && all.contains { $0.thinking })
    }

    @Test func aModelFitsWhenItsWeightsAndWorkingRoomDo() {
        let tiny = LocalModels.entry("mlx-community/Qwen3-0.6B-4bit")!
        let big = LocalModels.entry("mlx-community/Qwen3-8B-4bit")!
        let phone6GB: Int64 = 3_000_000_000
        #expect(LocalModels.fits(tiny, budget: phone6GB))
        #expect(!LocalModels.fits(big, budget: phone6GB), "an 8B doesn't fit a 6 GB iPhone")
        #expect(LocalModels.fits(big, budget: 8_000_000_000), "it fits an iPad's")
        #expect(big.memoryNeeded > big.bytes)
        #expect(LocalModels.catalogue.filter { LocalModels.fits($0, budget: 2_000_000_000) }.count >= 3, "a small iPhone still has some")
    }

    @Test func onlyTheFilesMLXReadsAreDownloaded() {
        for f in ["model.safetensors", "model-00001-of-00002.safetensors", "config.json", "tokenizer.json", "chat_template.jinja", "merges.txt", "tokenizer.model"] {
            #expect(LocalModelStore.wanted(f), "\(f)")
        }
        for f in ["README.md", ".gitattributes", "figures/logo.png", "onnx/model.onnx", "model.gguf", "sub/config.json"] {
            #expect(!LocalModelStore.wanted(f), "\(f)")
        }
    }

    @Test func aModelIsDownloadedWhenItsMarkerNamesItsRevision() throws {
        let root = FileManager.default.temporaryDirectory.appending(path: "models-\(UUID().uuidString)")
        let m = LocalModels.catalogue[0]
        #expect(!LocalModelStore.isDownloaded(m, root: root))
        let dir = LocalModelStore.folder(m.id, root: root)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try "old".write(to: dir.appending(path: LocalModelStore.marker), atomically: true, encoding: .utf8)
        #expect(!LocalModelStore.isDownloaded(m, root: root), "another revision isn't this one")
        try m.revision.write(to: dir.appending(path: LocalModelStore.marker), atomically: true, encoding: .utf8)
        #expect(LocalModelStore.isDownloaded(m, root: root))
        #expect(LocalModelStore.downloadedModels(root: root).map(\.id) == [m.id])
        #expect(!dir.lastPathComponent.contains("/"))
        try? FileManager.default.removeItem(at: root)
    }

    @Test func picturesGoOnlyToModelsThatSeeThem() {
        #expect(!PhoneAgents.seesPictures(agent: PhoneAgents.onDevice, model: "on-device"))
        #expect(PhoneAgents.seesPictures(agent: PhoneAgents.local, model: "lmstudio-community/Qwen3-VL-4B-Instruct-MLX-4bit"))
        #expect(!PhoneAgents.seesPictures(agent: PhoneAgents.local, model: "mlx-community/Qwen3-4B-4bit"))
        #expect(PhoneAgents.seesPictures(agent: "direct:openai", model: "gpt-5.5"))
    }

    @Test func aLocalModelsConversationKeepsTheNewestThatFits() {
        let long = String(repeating: "x", count: LocalModelProvider.window)
        let kept = LocalModelProvider.trimmed([PhoneMessage(role: .user, text: long), PhoneMessage(role: .assistant, text: "a"),
                                               PhoneMessage(role: .user, text: "next")])
        #expect(kept.map(\.text) == ["next"], "it starts at a message of the user's")
        #expect(LocalModelProvider.trimmed([PhoneMessage(role: .user, text: long)]).count == 1, "the newest is always sent")
    }

    // MARK: Picker

    @Test func aLongModelListNarrowsByEveryWord() {
        let models = [ModelOption(id: "anthropic/claude-opus-5-5", label: "Anthropic: Claude Opus 5.5"),
                      ModelOption(id: "openai/gpt-5.5", label: "OpenAI: GPT-5.5"),
                      ModelOption(id: "meta/llama-4", label: "Meta: Llama 4")]
        #expect(ModelPickerSheet.filter(models, "").count == 3)
        #expect(ModelPickerSheet.filter(models, "claude opus").map(\.id) == ["anthropic/claude-opus-5-5"])
        #expect(ModelPickerSheet.filter(models, "OPENAI").map(\.id) == ["openai/gpt-5.5"])
        #expect(ModelPickerSheet.filter(models, "nothing").isEmpty)
    }
}
