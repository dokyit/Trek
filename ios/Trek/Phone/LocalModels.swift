import Foundation
import os

/// A model from Hugging Face that runs in the app with MLX (`LocalModelProvider`). Weights are
/// downloaded on request, never bundled: they're data the runtime reads, not code.
nonisolated struct LocalModel: Identifiable, Hashable, Sendable {
    enum Use: String, CaseIterable, Sendable {
        case chat, coding, reasoning, vision, tiny

        var title: String {
            switch self {
            case .chat: "Fast chat"
            case .coding: "Coding"
            case .reasoning: "Reasoning"
            case .vision: "Pictures"
            case .tiny: "Tiny and offline"
            }
        }
    }

    /// The Hugging Face repository.
    var id: String
    var name: String
    /// The commit downloaded: pinned, so what was checked is what arrives.
    var revision: String
    /// Its files' size, in bytes.
    var bytes: Int64
    var use: Use
    var blurb: String
    /// SPDX id or the model's own licence name, and where to read it.
    var license: String
    var licenseURL: String
    /// Its chat template takes tools, and the family calls them reliably at this size.
    var tools = false
    var vision = false
    /// It thinks before answering (shown as reasoning).
    var thinking = false
    /// The architecture's name in MLX's registries, for the record.
    var family: String

    var page: URL { URL(string: "https://huggingface.co/\(id)")! }

    /// Memory it takes to run: the weights, then room for the conversation's cache and MLX's
    /// working buffers (measured on device at about a fifth of the weights plus 600 MB).
    var memoryNeeded: Int64 { bytes + bytes / 5 + 600_000_000 }
}

nonisolated enum LocalModels {
    /// Every model on offer: quantised MLX builds from mlx-community, Hugging Face's own SmolVLM
    /// and LM Studio's community builds, of models whose licences allow use in an app (none gated).
    /// Sizes and revisions are the repositories' own at the commit named.
    static let catalogue: [LocalModel] = [
        // Tiny and offline
        LocalModel(id: "mlx-community/Qwen3-0.6B-4bit", name: "Qwen3 0.6B", revision: "73e3e38d981303bc594367cd910ea6eb48349da8",
                   bytes: 351_383_618, use: .tiny, blurb: "The smallest that still holds a conversation; thinks first, calls tools",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen3-0.6B/blob/main/LICENSE",
                   tools: true, thinking: true, family: "qwen3"),
        LocalModel(id: "mlx-community/Llama-3.2-1B-Instruct-4bit", name: "Llama 3.2 1B", revision: "08231374eeacb049a0eade7922910865b8fce912",
                   bytes: 712_575_975, use: .tiny, blurb: "Meta's small model: quick answers, summaries, rewrites",
                   license: "Llama 3.2 Community", licenseURL: "https://huggingface.co/meta-llama/Llama-3.2-1B-Instruct/blob/main/LICENSE.txt",
                   tools: true, family: "llama"),
        LocalModel(id: "mlx-community/gemma-3-1b-it-qat-4bit", name: "Gemma 3 1B", revision: "15fed4eafb456c6fcb2a1165f19ac609670ed14b",
                   bytes: 771_860_249, use: .tiny, blurb: "Google's small model, trained for 4-bit",
                   license: "Gemma Terms of Use", licenseURL: "https://ai.google.dev/gemma/terms", family: "gemma3_text"),
        // Fast chat
        LocalModel(id: "mlx-community/Qwen3-1.7B-4bit", name: "Qwen3 1.7B", revision: "3b1b1768f8f8cf8351c712464f906e86c2b8269e",
                   bytes: 984_013_244, use: .chat, blurb: "Quick everyday chat that can think and call tools",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen3-1.7B/blob/main/LICENSE",
                   tools: true, thinking: true, family: "qwen3"),
        LocalModel(id: "mlx-community/Llama-3.2-3B-Instruct-4bit", name: "Llama 3.2 3B", revision: "7f0dc925e0d0afb0322d96f9255cfddf2ba5636e",
                   bytes: 1_824_807_894, use: .chat, blurb: "A steady all-rounder for writing and questions",
                   license: "Llama 3.2 Community", licenseURL: "https://huggingface.co/meta-llama/Llama-3.2-3B-Instruct/blob/main/LICENSE.txt",
                   tools: true, family: "llama"),
        LocalModel(id: "mlx-community/SmolLM3-3B-4bit", name: "SmolLM3 3B", revision: "d3a7e0594d6642dbcfb7d149bed8b0bdf49f95ce",
                   bytes: 1_747_378_363, use: .chat, blurb: "Hugging Face's own: six languages, long context",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/HuggingFaceTB/SmolLM3-3B",
                   tools: true, family: "smollm3"),
        // Coding
        LocalModel(id: "mlx-community/Qwen2.5-Coder-1.5B-Instruct-4bit", name: "Qwen2.5 Coder 1.5B", revision: "b3252a2f97102b1fb1571fec2c9b27219a8536be",
                   bytes: 880_169_718, use: .coding, blurb: "Explains and writes code on any recent iPhone",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen2.5-Coder-1.5B-Instruct/blob/main/LICENSE",
                   tools: true, family: "qwen2"),
        LocalModel(id: "mlx-community/Qwen2.5-Coder-7B-Instruct-4bit", name: "Qwen2.5 Coder 7B", revision: "019cc73c45c770444708a6dd8690c66243cc5c80",
                   bytes: 4_295_887_638, use: .coding, blurb: "The strongest coder here, for devices with the most memory",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct/blob/main/LICENSE",
                   tools: true, family: "qwen2"),
        // Reasoning
        LocalModel(id: "mlx-community/Qwen3-4B-4bit", name: "Qwen3 4B", revision: "4dcb3d101c2a062e5c1d4bb173588c54ea6c4d25",
                   bytes: 2_278_969_756, use: .reasoning, blurb: "Thinks a problem through before it answers",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen3-4B/blob/main/LICENSE",
                   tools: true, thinking: true, family: "qwen3"),
        LocalModel(id: "mlx-community/DeepSeek-R1-Distill-Qwen-1.5B-4bit", name: "DeepSeek R1 Distill 1.5B", revision: "933185be1b8f81d9a21dcfa15ff73470d3545240",
                   bytes: 1_011_384_346, use: .reasoning, blurb: "R1's step-by-step style, small: maths and puzzles",
                   license: "MIT", licenseURL: "https://huggingface.co/deepseek-ai/DeepSeek-R1-Distill-Qwen-1.5B/blob/main/LICENSE",
                   thinking: true, family: "qwen2"),
        LocalModel(id: "mlx-community/Qwen3-8B-4bit", name: "Qwen3 8B", revision: "545dc4251c05440727734bcd94334791f6ab0192",
                   bytes: 4_623_782_544, use: .reasoning, blurb: "The deepest thinker here, for devices with the most memory",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen3-8B/blob/main/LICENSE",
                   tools: true, thinking: true, family: "qwen3"),
        // Pictures
        LocalModel(id: "HuggingFaceTB/SmolVLM2-500M-Video-Instruct-mlx", name: "SmolVLM2 500M", revision: "fa57db46815177fbdfd65cc85a2b3416a8332268",
                   bytes: 1_019_924_387, use: .vision, blurb: "Describes photos and screenshots; small and quick",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/HuggingFaceTB/SmolVLM2-500M-Video-Instruct",
                   vision: true, family: "smolvlm"),
        LocalModel(id: "lmstudio-community/Qwen3-VL-4B-Instruct-MLX-4bit", name: "Qwen3 VL 4B", revision: "552af30c9952c44f1e1a27c7c5810ded58e892bc",
                   bytes: 3_109_735_659, use: .vision, blurb: "Reads text in pictures, charts and documents; calls tools",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct",
                   tools: true, vision: true, family: "qwen3_vl"),
        LocalModel(id: "mlx-community/gemma-4-e2b-it-4bit", name: "Gemma 4 E2B", revision: "238767527555cb75a05732a84dff5d6ba0dd6809",
                   bytes: 3_583_086_498, use: .vision, blurb: "Google's on-device model for pictures and text",
                   license: "Apache-2.0", licenseURL: "https://huggingface.co/google/gemma-4-E2B-it",
                   vision: true, family: "gemma4"),
    ]

    static func entry(_ id: String) -> LocalModel? { catalogue.first { $0.id == id } }

    // MARK: Fit

    /// Memory this app may use on this device, in bytes. On a phone, iOS's own answer
    /// (`os_proc_available_memory`, what's left before the system ends the app) plus what the app
    /// uses now; elsewhere (the Simulator, tests), half the device's memory, about iOS's limit
    /// for an app.
    static var memoryBudget: Int64 {
        let physical = physicalMemory
        #if os(iOS) && !targetEnvironment(simulator)
        let left = Int64(os_proc_available_memory())
        if left > 0 { return min(left + footprint, physical) }
        #endif
        return physical / 2
    }

    /// The device's memory. Debug builds take another device's from `-TrekDeviceMemory 8` (GB),
    /// since the Simulator reports the Mac's: screenshots of what fits an 8 GB iPhone.
    static var physicalMemory: Int64 {
        #if DEBUG
        let gb = UserDefaults.standard.double(forKey: "TrekDeviceMemory")
        if gb > 0 { return Int64(gb * 1_073_741_824) }
        #endif
        return Int64(ProcessInfo.processInfo.physicalMemory)
    }

    /// What this app uses now (its physical footprint).
    static var footprint: Int64 {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let kr = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return kr == KERN_SUCCESS ? Int64(info.phys_footprint) : 0
    }

    static func fits(_ model: LocalModel, budget: Int64 = memoryBudget) -> Bool { model.memoryNeeded <= budget }

    /// The device's memory, as Settings says it ("8 GB").
    static var deviceMemory: String {
        let gb = Double(physicalMemory) / 1_073_741_824
        return "\(Int(gb.rounded())) GB"
    }

    static func size(_ bytes: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
    }

    /// Memory to one decimal ("3.9 GB"), as a model's need is said.
    static func memory(_ bytes: Int64) -> String {
        String(format: "%.1f GB", Double(bytes) / 1_000_000_000)
    }
}
