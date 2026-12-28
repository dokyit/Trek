import SwiftUI

/// New bot, on a computer that serves `bot_setup`: every kind it offers, under what starts each,
/// as New bot there lists them. A tap opens its form, filled in.
struct BotKindsView: View {
    var link: HostLink
    var list: BotsList
    /// The list with the new bot in it, and the new bot's id where it can be told.
    var made: (BotsList, String?) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var kinds: BotKinds?
    /// Why they couldn't be read.
    @State private var why: String?
    @State private var picked: BotKind?

    /// `-TrekBotKind flaky` opened that one's form, once.
    private static var shown = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                if let kinds {
                    ForEach(kinds.groups, id: \.when) { group in
                        VStack(alignment: .leading, spacing: 0) {
                            if let when = group.when { BotPageHeading(when) }
                            ForEach(group.kinds) { kind in
                                Button { picked = kind } label: { BotKindRow(kind: kind) }
                                    .buttonStyle(.plain)
                                Divider().overlay(Trek.border)
                            }
                        }
                    }
                    NavigationLink {
                        AddBotView(link: link, list: list, own: false) { made($0, nil) }
                    } label: {
                        Text("Add one you already have")
                            .font(.ui(.subheadline).weight(.medium))
                            .foregroundStyle(Trek.foreground)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                } else {
                    waiting
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .padding(.bottom, 28)
            .readableWidth()
        }
        .background(Trek.background)
        .navigationTitle("New bot")
        .navigationBarTitleDisplayMode(.inline)
        .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
        .navigationDestination(item: $picked) { NewBotView(link: link, list: list, kind: $0, made: made) }
        .onAppear {
            model.botFoots.insert("kinds")
            // Asked again on the way back: an inbox may have been added there since.
            ask()
        }
        .onDisappear { model.botFoots.remove("kinds") }
        .asksAgainOnConnect(link) { ask() }
    }

    private var waiting: some View {
        Group {
            if let why, link.connection == .connected {
                VStack(spacing: 12) {
                    Text(why)
                        .foregroundStyle(Trek.muted)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                    Button { ask() } label: {
                        Text("Try again").frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .font(.ui(.subheadline).weight(.semibold))
                    .foregroundStyle(Trek.foreground)
                    .buttonStyle(.plain)
                }
            } else {
                MachineWaiting(link: link, asking: "Asking \(link.name)…")
            }
        }
        .font(.ui(.subheadline))
        .frame(maxWidth: .infinity)
        .padding(.vertical, 60)
    }

    private func ask() {
        model.botKinds(on: link) { result in
            switch result {
            case .success(let read):
                (kinds, why) = (read, nil)
                if !Self.shown, let key = Launch.botKind, let kind = read.kinds.first(where: { $0.id == key }) {
                    Self.shown = true
                    picked = kind
                }
            case .failure(let no): if kinds == nil { why = no.message }
            }
        }
    }
}

/// A kind: its character, what it's called and what it does.
private struct BotKindRow: View {
    var kind: BotKind
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            if !typeSize.isAccessibilitySize, kind.isOwn {
                BotOutline(size: 44, plus: true)
            } else if !typeSize.isAccessibilitySize, let look = BotCast.of(pal: kind.role.pal) {
                BotFigure(character: look.character, dressed: look.dressed, size: 44, id: "kind-\(kind.id)")
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(kind.role.title)
                    .font(.ui(.subheadline).weight(.medium))
                    .foregroundStyle(Trek.foreground)
                Text(kind.role.blurb)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 6)
            Image(systemName: "chevron.right")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(Trek.muted.opacity(0.7))
                .accessibilityHidden(true)
        }
        .frame(minHeight: 44)
        .padding(.vertical, 8)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}
