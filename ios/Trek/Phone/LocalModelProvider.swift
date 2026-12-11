import CoreImage
import Foundation
import MLX
import MLXLLM
import MLXLMCommon
import MLXVLM
import Tokenizers
import os

/// Runs a downloaded model with MLX on this device's GPU: the conversation stays on the phone. One model is
/// held in memory at a time; asking for another lets the first go.
actor LocalModelRuntime {
    static let shared = LocalModelRuntime()

    private var loaded: (id: String, container: ModelContainer)?

    func container(for model: LocalModel) async throws -> ModelContainer {
        if let loaded, loaded.id == model.id { return loaded.container }
        unloadAll()
        // iOS ends an app that goes past its memory limit: say so before that happens.
        let left = Self.available
        if left > 0, left < model.memoryNeeded {
            throw PhoneProviderError(message: "\(model.name) needs \(LocalModels.size(model.memoryNeeded)) of memory and \(LocalModels.size(left)) is free for Trek right now. Close other apps and try again, or pick a smaller model.")
        }
        Memory.cacheLimit = 32 * 1024 * 1024
        let dir = LocalModelStore.folder(model.id)
        let factory: any ModelFactory = model.vision ? VLMModelFactory.shared : LLMModelFactory.shared
        let container = try await factory.loadContainer(from: dir, using: TransformersTokenizerLoader())
        loaded = (model.id, container)
        return container
    }

    func unload(_ id: String) {
        if loaded?.id == id { unloadAll() }
    }

    private func unloadAll() {
        loaded = nil
        Memory.clearCache()
    }

    /// What iOS still lets this app take, in bytes (0 where it doesn't say).
    nonisolated static var available: Int64 {
        #if os(iOS) && !targetEnvironment(simulator)
        return Int64(os_proc_available_memory())
        #else
        return 0
        #endif
    }
}

/// A local model as a `PhoneProvider`: the conversation through the model's own chat template
/// (tools in it where the model takes them), reasoning and tool calls as MLX parses them.
nonisolated struct LocalModelProvider: PhoneProvider {
    /// What the conversation may take of the prompt, in characters: the newest messages are kept.
    static let window = 24_000

    var toolOutputLimit: Int { 6_000 }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        answer(model: model, effort: effort, system: system, messages: messages, tools: [])
    }

    func answer(model id: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    guard let model = LocalModels.entry(id), LocalModelStore.isDownloaded(model) else {
                        throw PhoneProviderError(message: "That model isn't on this \(ThisDevice.noun) any more. Download it again in Settings › \(ThisDevice.name) › Models › Local models.")
                    }
                    #if targetEnvironment(simulator)
                    // MLX needs the device's Metal GPU, which the Simulator doesn't have.
                    throw PhoneProviderError(message: "Local models run on a real iPhone or iPad, not in the Simulator.")
                    #else
                    let container = try await LocalModelRuntime.shared.container(for: model)
                    let specs: [ToolSpec]? = model.tools && !tools.isEmpty ? tools.map { Self.sendable($0.openAIFunction) as! ToolSpec } : nil
                    let chat = Self.chat(system: system, messages: Self.trimmed(messages), vision: model.vision)
                    var input = UserInput(chat: chat, tools: specs)
                    if model.vision { input.processing = .init(resize: CGSize(width: 768, height: 768)) }
                    let prepared = try await container.prepare(input: input)
                    let parameters = GenerateParameters(maxTokens: 4096, temperature: model.thinking ? 0.6 : 0.7, topP: 0.95)
                    let stream = try await container.generate(input: prepared, parameters: parameters, tools: specs)
                    var input0 = 0
                    var output = 0
                    for await event in stream {
                        try Task.checkCancellation()
                        switch event {
                        case .chunk(let text): continuation.yield(.text(text))
                        case .reasoning(let text): continuation.yield(.reasoning(text))
                        case .toolCall(let call):
                            let args = (try? JSONEncoder().encode(call.function.arguments)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
                            continuation.yield(.toolCall(PhoneToolCall(id: call.id ?? PhoneToolCall.newId(), name: call.function.name, arguments: args)))
                        case .info(let info):
                            input0 = info.promptTokenCount
                            output = info.generationTokenCount
                        default: break
                        }
                    }
                    try Task.checkCancellation()
                    continuation.yield(.done(raw: nil, input: input0, output: output, refused: false))
                    continuation.finish()
                    #endif
                } catch is CancellationError {
                    continuation.finish(throwing: CancellationError())
                } catch let e as PhoneProviderError {
                    continuation.finish(throwing: e)
                } catch {
                    continuation.finish(throwing: PhoneProviderError(message: "The local model stopped: \(error.localizedDescription)"))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// The newest messages that fit the window, starting at a user's message.
    static func trimmed(_ messages: [PhoneMessage]) -> [PhoneMessage] {
        var used = 0
        var keep: [PhoneMessage] = []
        for m in messages.reversed() {
            let size = m.text.count + m.calls.reduce(0) { $0 + $1.arguments.count }
            if !keep.isEmpty, used + size > window { break }
            used += size
            keep.insert(m, at: 0)
        }
        while let first = keep.first, first.role != .user, keep.count > 1 { keep.removeFirst() }
        return keep
    }

    /// The conversation as MLX's model-neutral chat (each model's template renders it).
    static func chat(system: String, messages: [PhoneMessage], vision: Bool) -> [Chat.Message] {
        var out: [Chat.Message] = [.system(system)]
        for m in messages {
            switch m.role {
            case .user:
                let images: [UserInput.Image] = vision ? m.pictures.compactMap { CIImage(data: $0.data).map(UserInput.Image.ciImage) } : []
                out.append(.user(m.text.isEmpty ? "What's in this picture?" : m.text, images: images))
            case .assistant:
                let calls = m.calls.map { c in
                    MLXLMCommon.ToolCall(function: .init(name: c.name, arguments: c.input.mapValues { sendable($0) }), id: c.id)
                }
                out.append(.assistant(m.text, toolCalls: calls.isEmpty ? nil : calls))
            case .tool:
                out.append(.tool(m.text, id: m.call?.id, name: m.call?.name))
            }
        }
        return out
    }

    /// A JSON value as the `Sendable` values chat templates read.
    static func sendable(_ value: Any) -> any Sendable {
        switch value {
        case let d as [String: Any]: return d.mapValues { sendable($0) } as [String: any Sendable]
        case let a as [Any]: return a.map { sendable($0) } as [any Sendable]
        case let s as String: return s
        case let n as NSNumber:
            if CFGetTypeID(n) == CFBooleanGetTypeID() { return n.boolValue }
            return n.doubleValue == n.doubleValue.rounded() && abs(n.doubleValue) < 1e15 ? n.intValue : n.doubleValue
        case is NSNull: return ""
        default: return String(describing: value)
        }
    }
}

/// swift-transformers' tokenizers for MLX: read from the model's folder, chat templates and all.
nonisolated struct TransformersTokenizerLoader: MLXLMCommon.TokenizerLoader {
    func load(from directory: URL) async throws -> any MLXLMCommon.Tokenizer {
        TokenizerBridge(upstream: try await AutoTokenizer.from(modelFolder: directory))
    }
}

nonisolated struct TokenizerBridge: MLXLMCommon.Tokenizer {
    let upstream: any Tokenizers.Tokenizer

    func encode(text: String, addSpecialTokens: Bool) -> [Int] { upstream.encode(text: text, addSpecialTokens: addSpecialTokens) }
    func decode(tokenIds: [Int], skipSpecialTokens: Bool) -> String { upstream.decode(tokens: tokenIds, skipSpecialTokens: skipSpecialTokens) }
    func convertTokenToId(_ token: String) -> Int? { upstream.convertTokenToId(token) }
    func convertIdToToken(_ id: Int) -> String? { upstream.convertIdToToken(id) }
    var bosToken: String? { upstream.bosToken }
    var eosToken: String? { upstream.eosToken }
    var unknownToken: String? { upstream.unknownToken }

    func applyChatTemplate(messages: [[String: any Sendable]], tools: [[String: any Sendable]]?, additionalContext: [String: any Sendable]?) throws -> [Int] {
        do {
            return try upstream.applyChatTemplate(messages: messages, tools: tools, additionalContext: additionalContext)
        } catch Tokenizers.TokenizerError.missingChatTemplate {
            throw MLXLMCommon.TokenizerError.missingChatTemplate
        }
    }
}
