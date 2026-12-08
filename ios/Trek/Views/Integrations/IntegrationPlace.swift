import SwiftUI

/// Bots and Connections as places of their own (an iPad's sidebar, Basecamp's rows on an
/// iPhone), not only rows deep in Settings. Both run in Trek on a computer.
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
        case .bots: "person.2.wave.2"
        case .connections: "point.3.connected.trianglepath.dotted"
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
            Form {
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
            .background(Trek.grouped)
            .navigationTitle(kind.title)
        } else {
            IntegrationMissing(kind: kind, computers: computers)
        }
    }

    @ViewBuilder
    private func page(_ link: HostLink) -> some View {
        switch kind {
        case .bots: BotsView(link: link)
        case .connections: ConnectionsView(link: link)
        }
    }
}

/// No computer serves `kind`: why, in a sentence, and the one step that brings it.
private struct IntegrationMissing: View {
    var kind: IntegrationKind
    var computers: [HostLink]
    @Environment(AppModel.self) private var model
    @State private var scanning = false

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                Image(systemName: kind.symbol)
                    .font(.system(size: 40, weight: .light))
                    .foregroundStyle(Trek.accent)
                    .padding(.top, 60)
                    .accessibilityHidden(true)
                Text(kind.title)
                    .font(.ui(size: 24, weight: .semibold))
                Text(kind.about)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                if computers.isEmpty {
                    Text("They run in Trek on your Mac or PC. Pair this \(ThisDevice.noun) with one to see and change them here.")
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
        .background(Trek.grouped)
        .navigationTitle(kind.title)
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
                    Text(link.needsUpdateLine(for: kind.title))
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    Text("Not connected. \(kind.title) show here once \(link.name) is back.")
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

/// Bots and Connections as rows that open their places: Basecamp's, on an iPhone, where the tab
/// bar has no room for two more.
struct IntegrationPlaceRows: View {
    var open: (IntegrationKind) -> Void
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 10) {
            ForEach(IntegrationKind.allCases) { kind in
                Button { open(kind) } label: {
                    HStack(spacing: 8) {
                        Image(systemName: kind.symbol)
                            .font(.system(size: 14, weight: .medium))
                            .foregroundStyle(Trek.accent)
                        Text(kind.title)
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
                .accessibilityHint(kind.summary)
            }
        }
    }
}
