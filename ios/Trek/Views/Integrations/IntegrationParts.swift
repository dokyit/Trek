import SwiftUI
import UIKit

// What Bots and Connections draw with: a listed server's logo (the one the Mac draws, from the
// Mac), a bot's picture, how each stands in Trek's status colours, and the field a key is typed
// in.

/// A listed server's logo on its tile, as the Mac's catalog draws it; its first letter on a quiet
/// tile when Trek has no logo of it.
struct IntegrationLogo: View {
    var hash: String?
    var entry: String?
    var name: String
    var link: HostLink
    var size: CGFloat = 30
    @Environment(AppModel.self) private var model
    @State private var loaded: IconStore.Icon?

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
        ZStack {
            if let image = (loaded ?? hash.flatMap { IconStore.shared.cached($0) })?.image {
                Image(uiImage: image).resizable().interpolation(.high).scaledToFit()
            } else {
                Text(String(name.prefix(1)).uppercased())
                    .font(.system(size: size * 0.45, weight: .semibold))
                    .foregroundStyle(Trek.muted)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Trek.foreground.opacity(0.06))
            }
        }
        .frame(width: size, height: size)
        .clipShape(shape)
        .overlay(shape.strokeBorder(Trek.foreground.opacity(0.08), lineWidth: 1))
        .accessibilityHidden(true)
        .task(id: hash) {
            guard let hash, let entry else { return }
            loaded = await IconStore.shared.icon(hash, ask: model.integrationIcon(integration: entry, on: link))
        }
    }
}

/// A bot's picture, round: one of Trek's characters or the picture it was given.
struct BotAvatar: View {
    var hash: String?
    /// The bot it's of, or the character's number.
    var bot: String? = nil
    var pal: Int? = nil
    var link: HostLink
    var size: CGFloat = 34
    @Environment(AppModel.self) private var model
    @State private var loaded: IconStore.Icon?

    var body: some View {
        ZStack {
            Circle().fill(Trek.foreground.opacity(0.06))
            if let image = (loaded ?? hash.flatMap { IconStore.shared.cached($0) })?.image {
                Image(uiImage: image).resizable().interpolation(.high).scaledToFit()
                    .padding(pal != nil || bot != nil ? size * 0.06 : 0)
            } else {
                // While there's no picture, the Bots mark: one for every bot, never a letter,
                // which beside the characters reads as a person's initial.
                Image(symbol: IntegrationKind.bots.symbol)
                    .font(.system(size: size * 0.44, weight: .regular))
                    .foregroundStyle(Trek.muted)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .accessibilityHidden(true)
        .task(id: hash) {
            guard let hash else { return }
            loaded = await IconStore.shared.icon(hash, ask: model.integrationIcon(bot: bot, pal: pal, on: link))
        }
    }
}

extension BotState {
    /// Its words' colour: green when it's fine, blue at work, ember when it waits on you, red when
    /// something's wrong, quiet when paused.
    var tint: Color {
        switch self {
        case .connected: Trek.done
        case .working: Trek.working
        case .needsYou, .needsKey, .signedOut: Trek.needsYou
        case .error: Trek.failed
        case .paused, .unknown: Trek.muted
        }
    }
}

extension ServerState {
    var tint: Color {
        switch self {
        case .connected: Trek.done
        case .signingIn, .needsSignIn, .needsKey: Trek.needsYou
        case .error: Trek.failed
        case .off, .checking, .unknown: Trek.muted
        }
    }

    /// Something is under way: the page asks again shortly.
    nonisolated var moving: Bool { self == .checking || self == .signingIn }
}

/// The one thing to do on a page: the button that starts a sign-in, as a section's only row.
struct SignInButton: View {
    var title: String
    var busy = false
    var action: () -> Void
    @Environment(\.isEnabled) private var enabled

    init(_ title: String, busy: Bool = false, action: @escaping () -> Void) {
        (self.title, self.busy, self.action) = (title, busy, action)
    }

    var body: some View {
        Button(action: action) {
            ZStack {
                // The theme's ink on the foreground tint, as on "Scan pairing code".
                Text(title).fontWeight(.semibold).foregroundStyle(enabled ? Trek.background : Trek.muted)
                    .multilineTextAlignment(.center)
                    .opacity(busy ? 0 : 1)
                if busy { ProgressView() }
            }
            .frame(maxWidth: .infinity)
        }
        .buttonStyle(.glassProminent)
        .tint(Trek.foreground)
        .controlSize(.large)
        .disabled(busy)
        .accessibilityLabel(title)
        .accessibilityValue(busy ? "Signing in" : "")
        .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 4, trailing: 16))
        .listRowBackground(Color.clear)
        .listRowSeparator(.hidden)
    }
}

/// A row's state line: a dot in the state's colour and the Mac's words.
struct StateLine: View {
    var words: String
    var tint: Color
    /// All of it, on a page that's about this: a row in a list cuts it short.
    var whole = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Circle().fill(tint).frame(width: 7, height: 7).offset(y: -1.5)
            Text(words)
                .font(.ui(.footnote))
                .foregroundStyle(tint == Trek.muted ? Trek.muted : Trek.foreground)
                .lineLimit(whole ? nil : 2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A field for a key, a token or a client's secret: dots, no autocorrection or suggestions, and
/// kept out of screenshots iOS takes for the app switcher.
struct SecretField: View {
    var label: String
    @Binding var text: String

    var body: some View {
        SecureField(label, text: $text)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .textContentType(.none)
            .privacySensitive()
    }
}

extension HostLink {
    /// A key typed here may go to this machine: over an encrypted link (or to the demo Mac, which
    /// is on this phone).
    var takesSecrets: Bool { transport.isEncrypted || id == "demo" }

    /// Said under a field whose key goes to this machine.
    var secretsLine: String {
        takesSecrets
            ? "Sent to \(name) over the encrypted link and kept in its keychain. This \(ThisDevice.noun) keeps none of it."
            : "The link to \(name) isn't encrypted, so a key can't go over it. Pair again to encrypt it."
    }
}

/// Under a key's field on a link that isn't encrypted: the way to one that is.
struct PairAgainRow: View {
    var link: HostLink
    @Environment(AppModel.self) private var model

    var body: some View {
        if !link.takesSecrets {
            Button("Pair again…") { model.pairAgain(link) }
        }
    }
}

/// Bots and Connections for `link`, as Settings rows, where its Mac serves them (an older Mac
/// doesn't list them and the rows aren't there). `onMachine`: under the machine's own name.
struct IntegrationRows: View {
    var link: HostLink
    var onMachine = false

    var body: some View {
        if link.serves(.bots) {
            NavigationLink {
                BotsPlace(link: link)
            } label: {
                SettingsLabel(title: onMachine ? "Bots on \(MachineTag.short(link.name))" : "Bots",
                              subtitle: IntegrationKind.bots.summary, symbol: IntegrationKind.bots.symbol)
            }
        }
        if link.serves(.connections) {
            NavigationLink {
                ConnectionsView(link: link)
            } label: {
                SettingsLabel(title: onMachine ? "Connections on \(MachineTag.short(link.name))" : "Connections",
                              subtitle: "Google Workspace, Microsoft 365, GitHub and more", symbol: TrekSymbol.connections)
            }
        }
    }
}
