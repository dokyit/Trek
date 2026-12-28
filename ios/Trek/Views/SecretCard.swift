import SwiftUI

/// An agent asked for a secret: what it's called, why it wants it, and a field that hides what's
/// typed, pinned over the composer as every request is. The value goes once, to the computer that
/// asked, over its pinned connection; this device keeps none of it (`SecretEntry`).
struct SecretCard: View {
    var ask: SecretAsk
    var agentName: String
    /// The machine that asked, and whether it takes the answer from here.
    var link: HostLink?
    var served: Bool
    var entry: SecretEntry
    var send: () -> Void
    var decline: () -> Void
    var pairAgain: () -> Void
    var stop: () -> Void

    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.requestScroller) private var scroller
    @Environment(\.dynamicTypeSize) private var typeSize
    @FocusState private var typing: Bool

    private var machine: String { link?.name ?? "your computer" }
    private var encrypted: Bool { link?.takesSecrets ?? false }
    private var connected: Bool { link?.connection == .connected }
    private var sending: Bool { entry.phase == .sending }
    private var cardID: String { "secret-\(ask.requestId)" }
    private var fieldID: String { cardID + "-field" }

    var body: some View {
        switch entry.phase {
        case .given, .declined:
            outcome
        case .typing, .sending:
            CardChrome(tint: Trek.ember, symbol: TrekSymbol.key, title: "\(agentName) needs a secret") {
                asked
                if !served {
                    line("\(machine) needs Trek \(SecretAsk.since) or later to take it from here.")
                    Button(action: stop) { Text("Stop the turn").frame(maxWidth: .infinity) }
                        .buttonStyle(.content)
                        .controlSize(.large)
                        .disabled(!connected)
                } else if !encrypted {
                    line("The link to \(machine) isn’t encrypted, so a secret can’t go over it. Pair again to encrypt it.")
                    buttons { Button(action: pairAgain) { PrimaryLabel(title: "Pair again") } }
                } else {
                    field
                    status
                    buttons {
                        Button(action: send) { PrimaryLabel(title: sending ? "Sending…" : "Send") }
                            .disabled(entry.isEmpty || sending || !connected)
                            .accessibilityLabel(sending ? "Sending \(ask.name)" : "Send \(ask.name)")
                    }
                }
            }
            .id(cardID)
            // Left, or under the app switcher: nothing typed is in the picture iOS takes, and it
            // doesn't wait here for ever.
            .onChange(of: scenePhase) { _, phase in
                switch phase {
                case .active: entry.back()
                case .inactive: entry.shown = false
                default: entry.left()
                }
            }
            // The whole card over the keyboard, its buttons too; at the largest text sizes, where
            // it can't fit, the field.
            .onChange(of: typing) { if typing { scroller?.reveal(typeSize.isAccessibilitySize ? fieldID : cardID) } }
            .sensoryFeedback(.selection, trigger: entry.shown)
        }
    }

    /// Its name as the agent gave it, and why.
    private var asked: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(ask.name)
                .font(.code(.subheadline).weight(.semibold))
                .textSelection(.enabled)
            if !ask.why.isEmpty {
                Text(ask.why)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    private func line(_ text: String) -> some View {
        Text(text)
            .font(.ui(.footnote))
            .foregroundStyle(Trek.muted)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: The field

    /// The system's own button: what was copied comes in without a question, and only when it's
    /// tapped.
    private var pasteButton: some View {
        PasteButton(payloadType: String.self) { strings in
            guard let text = strings.first else { return }
            entry.paste(text)
        }
    }

    private var field: some View {
        HStack(alignment: .center, spacing: 4) {
            entered
            if entry.value.isEmpty {
                // The icon alone at the largest text sizes, where the word would leave the field no
                // room. Two branches: this button heeds only the system's own label styles.
                Group {
                    if typeSize.isAccessibilitySize {
                        pasteButton.labelStyle(.iconOnly)
                    } else {
                        pasteButton.labelStyle(.titleAndIcon)
                    }
                }
                .buttonBorderShape(.capsule)
                .tint(Trek.accent)
                .disabled(sending)
                .accessibilityLabel("Paste \(ask.name)")
            } else if !sending {
                glyph(entry.shown ? "eye.slash" : "eye", entry.shown ? "Hide what you typed" : "Show what you typed") { entry.shown.toggle() }
                glyph("xmark.circle.fill", "Clear") { entry.forget() }
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, 5)
        .frame(minHeight: 46)
        .fieldGround(radius: 10)
        .overlay(RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous)
            .strokeBorder(typing ? Trek.accent.opacity(0.7) : Trek.foreground.opacity(0.12), lineWidth: 1))
        .id(fieldID)
    }

    /// The field always hides what it holds; the eye draws it over the field, so it's never in a
    /// plain text field, whose words a keyboard learns from. Covered whole while the app isn't in
    /// front: not even how long it is shows.
    private var entered: some View {
        let covered = scenePhase != .active && !entry.value.isEmpty
        let whole = entry.lines > 1
        return ZStack(alignment: .leading) {
            if !whole {
                SecureField("Type or paste it", text: Binding(get: { entry.value }, set: { entry.type($0) }))
                    .textContentType(.password)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.send)
                    .onSubmit { if connected, !entry.isEmpty { send() } }
                    .focused($typing)
                    .privacySensitive()
                    .foregroundStyle(entry.shown || covered ? Color.clear : Trek.foreground)
                    // Its caret is measured for the dots, not for what's drawn over them.
                    .tint(entry.shown || covered ? Color.clear : Trek.accent)
                    .disabled(sending)
                    .accessibilityLabel(ask.name)
                    .accessibilityHint("Hidden as you type")
                    .accessibilityIdentifier("secret-field")
            }
            if covered {
                Text("••••••••").accessibilityHidden(true)
            } else if entry.shown {
                Text(entry.trimmed)
                    .font(.code(.footnote))
                    .lineLimit(6)
                    .truncationMode(.middle)
                    .privacySensitive()
                    // Seen, never spoken or read by another app.
                    .accessibilityHidden(true)
            } else if whole {
                Text("\(entry.lines) lines")
                    .foregroundStyle(Trek.muted)
                    .accessibilityLabel("\(ask.name), \(entry.lines) lines, hidden")
            }
        }
        .font(.ui(.body))
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, minHeight: 46, alignment: .leading)
        // Only this much of the row: a tap meant for Paste mustn't bring the keyboard up instead.
        .contentShape(Rectangle())
        .onTapGesture { typing = true }
        .allowsHitTesting(!whole)
    }

    private func glyph(_ symbol: String, _ label: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(Trek.muted)
                .frame(width: 40, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }

    /// One line under the field: what went wrong, what it's waiting for, or where it goes.
    @ViewBuilder
    private var status: some View {
        if !connected {
            line(link?.connection == .connecting ? "Connecting to \(machine)…" : "\(machine) isn’t connected. Send it once it’s back.")
        } else if let note = entry.note {
            Label {
                Text(note)
            } icon: {
                Image(symbol: TrekSymbol.warning)
            }
            .font(.ui(.footnote))
            .foregroundStyle(Trek.caution)
            .fixedSize(horizontal: false, vertical: true)
        } else if entry.wasPasted {
            line("Once it’s sent, it’s cleared from the clipboard too.")
        } else {
            line("Goes encrypted to \(machine), into a private file for this session. It stays out of the conversation.")
        }
    }

    private func buttons(@ViewBuilder go: () -> some View) -> some View {
        BesideOrOver(overAlignment: .center, spacing: 10) {
            Button(action: decline) {
                Text("Don’t give it").lineLimit(1).minimumScaleFactor(0.8).frame(maxWidth: .infinity)
            }
            .buttonStyle(.content)
            .controlSize(.large)
            .disabled(sending || !connected)
            go()
                .buttonStyle(.contentProminent)
                .tint(Trek.ember)
                .controlSize(.large)
        }
    }

    /// Answered: one quiet line, till the thread's own says it.
    private var outcome: some View {
        Label(entry.phase == .given ? SecretWords.given(ask.name) : SecretWords.notGiven(ask.name),
              systemImage: entry.phase == .given ? "checkmark" : "key.slash")
            .font(.ui(.footnote).weight(.medium))
            .foregroundStyle(Trek.muted)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 4)
    }
}
