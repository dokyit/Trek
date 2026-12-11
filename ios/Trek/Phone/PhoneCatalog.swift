import Foundation

/// The providers this phone calls with the user's own key: the cloud rows of the desktop's
/// `trek_core::catalog::DIRECT_PROVIDERS`, same ids, URLs and wires
/// (`PhoneModelsTests` reads catalog.rs to check). Ollama, LM Studio and llama.cpp aren't here: on the phone, models run in
/// the app itself (`LocalModels`).
nonisolated struct PhoneProviderInfo: Identifiable, Hashable, Sendable {
    enum Wire: Sendable { case anthropic, openAIChat }

    var id: String
    var name: String
    var baseURL: String
    var wire: Wire
    /// What a key looks like, for the field's placeholder.
    var keyHint: String
    /// Where the user makes a key.
    var keysPage: String
    /// The models offered before the provider's own list has been read. Only Anthropic's: the
    /// others, as on the Mac (`default_models` is empty for them), offer what their list says.
    var starters: [ModelOption]
    /// Takes `stream_options.include_usage` (token counts at the end of a stream).
    var streamUsage: Bool = true
    /// One line under its name: what it's good for, or what pays for it.
    var blurb: String

    var agentKey: String { "direct:\(id)" }
}

nonisolated enum PhoneCatalog {
    static let reasoningEfforts = ["low", "medium", "high"]

    static let providers: [PhoneProviderInfo] = [
        PhoneProviderInfo(id: "anthropic", name: "Anthropic API", baseURL: "https://api.anthropic.com", wire: .anthropic,
                          keyHint: "sk-ant-…", keysPage: "https://console.anthropic.com/settings/keys",
                          starters: PhoneAgents.anthropicAgent().models, blurb: "Claude: Opus, Sonnet, Haiku and Fable"),
        PhoneProviderInfo(id: "openai", name: "OpenAI API", baseURL: "https://api.openai.com/v1", wire: .openAIChat,
                          keyHint: "sk-…", keysPage: "https://platform.openai.com/api-keys",
                          starters: [],
                          blurb: "GPT models on your OpenAI account"),
        PhoneProviderInfo(id: "google", name: "Google Gemini API", baseURL: "https://generativelanguage.googleapis.com/v1beta/openai", wire: .openAIChat,
                          keyHint: "AIza…", keysPage: "https://aistudio.google.com/apikey",
                          starters: [],
                          blurb: "Gemini, with a key from Google AI Studio"),
        PhoneProviderInfo(id: "openrouter", name: "OpenRouter", baseURL: "https://openrouter.ai/api/v1", wire: .openAIChat,
                          keyHint: "sk-or-…", keysPage: "https://openrouter.ai/settings/keys",
                          starters: [], blurb: "Hundreds of models on one account"),
        PhoneProviderInfo(id: "deepseek", name: "DeepSeek", baseURL: "https://api.deepseek.com/v1", wire: .openAIChat,
                          keyHint: "sk-…", keysPage: "https://platform.deepseek.com/api_keys",
                          starters: [],
                          blurb: "DeepSeek's chat and reasoning models"),
        PhoneProviderInfo(id: "xai", name: "xAI", baseURL: "https://api.x.ai/v1", wire: .openAIChat,
                          keyHint: "xai-…", keysPage: "https://console.x.ai",
                          starters: [], blurb: "Grok, with an xAI API key"),
        PhoneProviderInfo(id: "mistral", name: "Mistral", baseURL: "https://api.mistral.ai/v1", wire: .openAIChat,
                          keyHint: "API key", keysPage: "https://console.mistral.ai/api-keys",
                          starters: [],
                          streamUsage: false, blurb: "A Le Chat Pro plan's API allowance covers its use"),
        PhoneProviderInfo(id: "groq", name: "Groq", baseURL: "https://api.groq.com/openai/v1", wire: .openAIChat,
                          keyHint: "gsk_…", keysPage: "https://console.groq.com/keys",
                          starters: [],
                          blurb: "Open models, answered very fast"),
    ]

    static func provider(_ id: String) -> PhoneProviderInfo? { providers.first { $0.id == id } }

    /// The provider an agent key (`direct:openai`) names.
    static func provider(agent: String) -> PhoneProviderInfo? {
        guard agent.hasPrefix("direct:") else { return nil }
        return provider(String(agent.dropFirst(7)))
    }

    // MARK: Model lists

    /// A provider's `/models` answer as the model picker lists it: chat models only, named as the
    /// provider names them (`parse_direct_models`), a model whose list says it takes no tools left
    /// in (the phone's chats work without them), OpenAI's and Google's non-chat models left out.
    static func models(from data: Data, provider: String) -> [ModelOption] {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        let items = (obj["data"] as? [[String: Any]]) ?? (obj["models"] as? [[String: Any]]) ?? []
        var out: [ModelOption] = []
        var seen = Set<String>()
        for m in items {
            guard let raw = (m["id"] as? String) ?? (m["name"] as? String) else { continue }
            let id = raw.hasPrefix("models/") ? String(raw.dropFirst(7)) : raw
            guard isChat(id, provider: provider), writesText(m, id: id), !id.hasSuffix(":batch"),
                  seen.insert(id).inserted else { continue }
            var name = (m["display_name"] as? String) ?? (provider == "openrouter" ? m["name"] as? String : nil) ?? ModelNaming.display(id)
            if name.hasPrefix("models/") { name = String(name.dropFirst(7)) }
            if name.trimmingCharacters(in: .whitespaces).isEmpty { name = id }
            out.append(ModelOption(id: id, label: name, efforts: efforts(id, provider: provider, entry: m)))
        }
        // Newest first where the list says when (OpenAI, OpenRouter: `created`), as the Mac sorts.
        if items.contains(where: { $0["created"] != nil }) {
            let created = Dictionary(items.compactMap { m -> (String, Double)? in
                guard let id = m["id"] as? String else { return nil }
                return (id, (m["created"] as? Double) ?? Double((m["created"] as? Int) ?? 0))
            }, uniquingKeysWith: { a, _ in a })
            out.sort { (created[$0.id] ?? 0) > (created[$1.id] ?? 0) }
        }
        return out
    }

    /// A model whose list says it answers in text only (OpenRouter's `output_modalities`): its
    /// image, audio and video makers left out, its own routers (`openrouter/auto`) kept.
    static func writesText(_ entry: [String: Any], id: String) -> Bool {
        guard let out = (entry["architecture"] as? [String: Any])?["output_modalities"] as? [String] else { return true }
        return out == ["text"] || (id.hasPrefix("openrouter/") && out.contains("text"))
    }

    /// Not embeddings, speech, images, moderation or realtime: what a chat can't use.
    static func isChat(_ id: String, provider: String) -> Bool {
        let l = id.lowercased()
        let never = ["embed", "tts", "whisper", "transcribe", "dall-e", "image", "moderation", "realtime", "audio",
                     "search-preview", "computer-use", "babbage", "davinci", "rerank", "guard", "veo", "imagen", "aqa", "ocr"]
        if never.contains(where: l.contains) { return false }
        switch provider {
        case "openai": return l.hasPrefix("gpt-") || l.hasPrefix("o1") || l.hasPrefix("o3") || l.hasPrefix("o4") || l.hasPrefix("chatgpt-")
        case "google": return l.hasPrefix("gemini") || l.hasPrefix("gemma")
        case "xai": return l.hasPrefix("grok")
        default: return true
        }
    }

    /// The efforts a model takes, where its provider says (OpenRouter) or its family is known to.
    static func efforts(_ id: String, provider: String, entry: [String: Any]) -> [String]? {
        if provider == "openrouter" {
            let params = entry["supported_parameters"] as? [String] ?? []
            guard params.contains("reasoning") || params.contains("include_reasoning") else { return nil }
            let listed = (entry["reasoning"] as? [String: Any])?["supported_efforts"] as? [String]
            // Faster to smarter, whatever order the list gives them in.
            let order = ["minimal", "low", "medium", "high", "xhigh"]
            let known = order.filter { (listed ?? reasoningEfforts).contains($0) }
            return known.isEmpty ? reasoningEfforts : known
        }
        if provider == "openai" {
            let l = id.lowercased()
            if l.hasPrefix("gpt-5") || l.hasPrefix("o1") || l.hasPrefix("o3") || l.hasPrefix("o4") {
                return l.contains("chat") ? nil : reasoningEfforts
            }
        }
        if provider == "google", id.lowercased().hasPrefix("gemini-2.5") || id.lowercased().hasPrefix("gemini-3") {
            return reasoningEfforts
        }
        return nil
    }
}

/// Each provider's models as its own list last said, kept between launches (`cache_direct_models`).
nonisolated enum PhoneModelLists {
    private static var defaults: UserDefaults { .standard }
    private static func key(_ provider: String) -> String { "phoneModels.\(provider)" }
    private static func stampKey(_ provider: String) -> String { "phoneModels.\(provider).at" }

    static func cached(_ provider: String) -> [ModelOption] {
        guard let data = defaults.data(forKey: key(provider)) else { return [] }
        return (try? JSONDecoder().decode([ModelOption].self, from: data)) ?? []
    }

    static func store(_ models: [ModelOption], for provider: String) {
        guard let data = try? JSONEncoder().encode(models) else { return }
        defaults.set(data, forKey: key(provider))
        defaults.set(Date().timeIntervalSince1970, forKey: stampKey(provider))
    }

    static func forget(_ provider: String) {
        defaults.removeObject(forKey: key(provider))
        defaults.removeObject(forKey: stampKey(provider))
    }

    /// Read more than six hours ago (or never): worth asking again.
    static func stale(_ provider: String, now: Date = Date()) -> Bool {
        let at = defaults.double(forKey: stampKey(provider))
        return at == 0 || now.timeIntervalSince1970 - at > 6 * 3600
    }

    /// Reads the list of each provider with a key whose list was never read (a key that came
    /// from another device through iCloud Keychain): true when one was.
    static func refreshMissing(session: URLSession = .shared) async -> Bool {
        var read = false
        for p in PhoneCatalog.providers where p.wire == .openAIChat && cached(p.id).isEmpty {
            guard let key = PhoneKeys.key(p.id) else { continue }
            if case .works(let n) = await PhoneKeyCheck.run(p, key: key, session: session), n > 0 { read = true }
        }
        return read
    }

    /// The models to offer: the provider's list where it has been read, else the starters.
    static func models(for p: PhoneProviderInfo) -> [ModelOption] {
        let listed = cached(p.id)
        return listed.isEmpty ? p.starters : listed
    }
}
