import SwiftUI
#if canImport(FoundationModels)
import FoundationModels
#endif

/// Settings › This iPhone: the models threads on this phone can use. Apple's on-device model where
/// the phone has it, and providers called with the user's own key (kept in the Keychain only).
struct PhoneModelsView: View {
    @State private var anthropicKey = ""
    @State private var anthropicSaved = PhoneKeys.has("anthropic")
    @State private var saveFailed = false
    @FocusState private var editing: Bool

    var body: some View {
        List {
            if let onDevice = OnDeviceStatus.current {
                Section {
                    HStack(spacing: 14) {
                        AgentGlyph(key: PhoneAgents.onDevice, size: 30)
                        VStack(alignment: .leading, spacing: 3) {
                            Text("Apple Intelligence").font(.ui(.headline))
                            Text(onDevice.words).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        }
                        Spacer()
                        if onDevice == .ready {
                            Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done)
                        }
                    }
                    .padding(.vertical, 2)
                    if onDevice == .turnedOff, let url = URL(string: UIApplication.openSettingsURLString) {
                        Link("Open Settings", destination: url)
                    }
                } header: {
                    Text("On this \(ThisDevice.noun)")
                } footer: {
                    Text("Free, works offline, and nothing leaves this \(ThisDevice.noun). Best for short questions: it holds a few pages of conversation.")
                        .font(.ui(.footnote))
                }
            }

            Section {
                HStack(spacing: 14) {
                    AgentGlyph(key: "anthropic", size: 30)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Anthropic API").font(.ui(.headline))
                        Text(anthropicSaved ? "Key saved · Opus 5.5, Sonnet 5.5, Haiku 5.5, Fable 5.2" : "Claude models, with your own API key")
                            .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                    }
                    Spacer()
                    if anthropicSaved { Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done) }
                }
                .padding(.vertical, 2)
                if anthropicSaved {
                    Button("Remove key", role: .destructive) {
                        PhoneKeys.remove("anthropic")
                        anthropicSaved = false
                    }
                } else {
                    SecureField("API key (sk-ant-…)", text: $anthropicKey)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .textContentType(.password)
                        .focused($editing)
                        .onSubmit(saveAnthropic)
                    Button("Save key", action: saveAnthropic)
                        .disabled(anthropicKey.trimmingCharacters(in: .whitespaces).isEmpty)
                    if saveFailed {
                        Label("The Keychain didn't take the key. Try again.", systemImage: "exclamationmark.triangle.fill")
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.failed)
                    }
                    Link("Get a key at console.anthropic.com", destination: URL(string: "https://console.anthropic.com/settings/keys")!)
                }
            } header: {
                Text("Providers")
            } footer: {
                Text("Your key stays in this \(ThisDevice.noun)'s Keychain: not synced, not backed up, never sent to a paired computer or to Trek. Anthropic bills its use to your account.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(ThisDevice.name)
    }

    private func saveAnthropic() {
        guard !anthropicKey.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        anthropicSaved = PhoneKeys.save(anthropicKey, for: "anthropic")
        saveFailed = !anthropicSaved
        // Kept in the field when it didn't save, so it needn't be fetched again.
        guard anthropicSaved else { return }
        anthropicKey = ""
        editing = false
    }
}

/// Where Apple's on-device model stands on this phone, as Settings shows it; nil where the
/// hardware can't run it (nothing is shown then).
enum OnDeviceStatus: Equatable {
    case ready, turnedOff, downloading

    var words: String {
        switch self {
        case .ready: "Ready"
        case .turnedOff: "Turn on Apple Intelligence in Settings to use it"
        case .downloading: "The model is downloading"
        }
    }

    static var current: OnDeviceStatus? {
        #if canImport(FoundationModels)
        switch SystemLanguageModel.default.availability {
        case .available: return .ready
        case .unavailable(.appleIntelligenceNotEnabled): return .turnedOff
        case .unavailable(.modelNotReady): return .downloading
        default: return nil
        }
        #else
        return nil
        #endif
    }
}
