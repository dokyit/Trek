import SwiftUI

/// Bots and Connections: Bots is a place of its own (an iPad's sidebar, Basecamp's row on an
/// iPhone), and both are rows in Settings. Both run in Trek on a computer.
enum IntegrationKind: String, CaseIterable, Identifiable, Hashable {
    case bots, connections

    var id: String { rawValue }

    var title: String {
        switch self {
        case .bots: "Bots"
        case .connections: "Connections"
        }
    }

    var symbol: String {
        switch self {
        case .bots: TrekSymbol.bots
        case .connections: TrekSymbol.connections
        }
    }

    var feature: MacFeature {
        switch self {
        case .bots: .bots
        case .connections: .connections
        }
    }

    /// What it holds, in a line.
    var summary: String {
        switch self {
        case .bots: "Telegram, MausBot, Manus and Trek's own"
        case .connections: "Google Workspace, Microsoft 365, GitHub and more"
        }
    }

    /// Where it lives, for the page that says how to get it.
    var about: String {
        switch self {
        case .bots: "Bots work for you from other apps, on your computer's agents."
        case .connections: "Connections are the services your agents can use: mail, calendars, GitHub and more."
        }
    }
}

extension HostLink {
    /// What to do when this computer's Trek is too old to serve `what` here: update it there.
    func needsUpdateLine(for what: String) -> String {
        let now = host?.version.isEmpty == false ? " (it has Trek \(host!.version))" : ""
        let ready = release.map { r -> String in
            guard let v = host?.version, AppUpdate.isNewer(r.version, than: v) else { return "" }
            return " Trek \(r.version) is ready to install there."
        } ?? ""
        return "To use \(what) from this \(ThisDevice.noun), update Trek on \(name)\(now).\(ready) On \(name), choose Trek › Check for Updates; this fills in as soon as it's back."
    }
}

/// A place for `kind`: the one computer that serves it opens straight on its page; several list
/// themselves; none says how to get it (pair a computer, or update Trek on it).
struct IntegrationPlace: View {
    var kind: IntegrationKind
    @Environment(AppModel.self) private var model

    private var computers: [HostLink] { model.links.filter { !$0.isPhone } }
    private var serving: [HostLink] { computers.filter { $0.serves(kind.feature) } }

    var body: some View {
        let serving = serving
        if serving.count == 1, let link = serving.first {
            page(link)
        } else if serving.count > 1 {
            CardForm {
                Section {
                    ForEach(serving) { link in
                        NavigationLink {
                            page(link)
                        } label: {
                            SettingsLabel(title: link.name, subtitle: kind.summary, symbol: kind.symbol)
                        }
                    }
                } footer: {
                    Text(kind.about).font(.ui(.footnote))
                }
            }
            .scrollContentBackground(.hidden)
            .readableMargins()
            .background(PageGround(color: Trek.grouped))
            .navigationTitle(kind.title)
        } else {
            PlaceMissing(title: kind.title, symbol: kind.symbol, about: kind.about, runs: "They run", computers: computers) {
                link in link.needsUpdateLine(for: kind.title)
            }
        }
    }

    @ViewBuilder
    private func page(_ link: HostLink) -> some View {
        switch kind {
        case .bots: BotsPlace(link: link)
        case .connections: ConnectionsView(link: link)
        }
    }
}

/// No computer serves a place (Bots, Connections, Study): why, in a sentence, and the one step
/// that brings it.
struct PlaceMissing: View {
    var title: String
    var symbol: String
    var about: String
    /// "They run" or "It runs", before "in Trek on your Mac or PC".
    var runs: String
    var computers: [HostLink]
    /// What a connected computer that doesn't serve it needs (an update, in words).
    var needs: (HostLink) -> String
    @Environment(AppModel.self) private var model
    @State private var scanning = false

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                Image(symbol: symbol)
                    .font(.system(size: 40, weight: .light))
                    .foregroundStyle(Trek.accent)
                    .padding(.top, 60)
                    .accessibilityHidden(true)
                Text(title)
                    .font(.ui(size: 24, weight: .semibold))
                Text(about)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                if computers.isEmpty {
                    Text("\(runs) in Trek on your Mac or PC. Pair this \(ThisDevice.noun) with one to use \(title) here.")
                        .font(.ui(.subheadline))
                        .multilineTextAlignment(.center)
                    Button {
                        scanning = true
                    } label: {
                        Label("Add a machine…", systemImage: "plus")
                            .font(.ui(.subheadline).weight(.semibold))
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(Trek.ember)
                    .padding(.top, 4)
                } else {
                    ForEach(computers) { link in
                        row(link)
                    }
                }
            }
            .padding(.horizontal, 24)
            .frame(maxWidth: 520)
            .frame(maxWidth: .infinity)
        }
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(title)
        .sheet(isPresented: $scanning) {
            ScannerSheet { link in
                scanning = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
            }
        }
    }

    /// One computer: still connecting (it hasn't said what it serves), or too old to serve it.
    @ViewBuilder
    private func row(_ link: HostLink) -> some View {
        HStack(alignment: .top, spacing: 12) {
            MachineMark(kind: link.kind, size: 18)
                .frame(width: 34, height: 34)
                .background(Trek.foreground.opacity(0.06), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            VStack(alignment: .leading, spacing: 4) {
                Text(link.name).font(.ui(.subheadline).weight(.semibold))
                if link.connection == .connected {
                    Text(needs(link))
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    Text("Not connected. This fills in once \(link.name) is back.")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(14)
        .background(Trek.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

/// The places Basecamp opens on an iPhone, where the tab bar has no room for more: Bots and
/// Study (Connections are in Settings).
struct BasecampPlaceRows: View {
    var open: (BasecampRoute) -> Void

    private struct Place: Identifiable {
        var title: String
        var symbol: String
        var hint: String
        var route: BasecampRoute
        var id: String { title }
    }

    private let places = [
        Place(title: IntegrationKind.bots.title, symbol: IntegrationKind.bots.symbol, hint: IntegrationKind.bots.summary,
              route: .integration(.bots)),
        Place(title: StudySessions.title, symbol: StudySessions.symbol, hint: StudySessions.summary, route: .study),
    ]

    var body: some View {
        HStack(spacing: 10) {
            ForEach(places) { place in
                Button { open(place.route) } label: {
                    HStack(spacing: 8) {
                        Image(symbol: place.symbol)
                            .font(.system(size: 14, weight: .medium))
                            .foregroundStyle(Trek.accent)
                        Text(place.title)
                            .font(.ui(.subheadline).weight(.semibold))
                            .foregroundStyle(Trek.foreground)
                        Spacer(minLength: 0)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(Trek.muted)
                    }
                    .padding(.horizontal, 12)
                    .frame(height: 44)
                    .background(Trek.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Trek.border, lineWidth: 0.5))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.press)
                .accessibilityHint(place.hint)
            }
        }
    }
}
