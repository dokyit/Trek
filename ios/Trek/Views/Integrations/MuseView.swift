import SwiftUI

/// Muse's page in Bots: how its use of Trek stands on `link`, what it may do there and what it did
/// lately, a way to Muse itself, and Turn off. Muse's chat isn't shown here: Open Muse leaves
/// Trek for Muse's own app, or the browser. Turning Muse on and letting it do more are the Mac's,
/// which takes neither from a phone.
struct MuseView: View {
    var link: HostLink
    @Binding var list: BotsList?
    @Environment(AppModel.self) private var model
    @Environment(\.openURL) private var openURL
    @State private var turningOff = false
    /// Counts the asks, so an answer from before Turn off doesn't undo what it said.
    @State private var asks = 0

    private var muse: MuseRow? { list?.muse }

    var body: some View {
        CardForm {
            if let muse {
                Section {
                    HStack(spacing: 14) {
                        BotAvatar(hash: muse.avatar, bot: muse.id, link: link, size: 52)
                        VStack(alignment: .leading, spacing: 5) {
                            Text(muse.name).font(.ui(.title3).weight(.semibold))
                            StateLine(words: muse.words, tint: muse.state.tint)
                        }
                    }
                    .padding(.vertical, 4)
                    Button {
                        openURL(MuseRow.page)
                    } label: {
                        SettingsLabel(title: "Open Muse", symbol: "arrow.up.forward.app")
                    }
                    .accessibilityIdentifier("muse-open")
                }

                Section {
                    Text(muse.mayHere)
                        .accessibilityIdentifier("muse-may")
                    if muse.state != .off {
                        Button(role: .destructive) { turnOff(muse) } label: {
                            HStack {
                                Text("Turn off")
                                Spacer()
                                if turningOff { ProgressView() }
                            }
                        }
                        .disabled(turningOff)
                        .accessibilityIdentifier("muse-turn-off")
                    }
                } header: {
                    Text("Muse may")
                } footer: {
                    Text(muse.changedOn(link.name)).font(.ui(.footnote))
                }

                if muse.state != .off {
                    Section("In these projects") {
                        if muse.projects.isEmpty {
                            Text("None yet").foregroundStyle(Trek.muted)
                        }
                        ForEach(Array(muse.projects.enumerated()), id: \.offset) { _, project in
                            SettingsLabel(title: project.name, symbol: TrekSymbol.folder)
                        }
                    }
                }

                if !muse.activity.isEmpty {
                    Section("Activity") {
                        ForEach(Array(muse.activity.enumerated()), id: \.offset) { _, note in
                            MuseNoteRow(note: note)
                        }
                    }
                }
            } else if list != nil {
                Text("Muse isn't on \(link.name) any more.").foregroundStyle(Trek.muted)
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(muse?.name ?? "Muse")
        .navigationBarTitleDisplayMode(.inline)
        .task {
            // What it does shows as it does it.
            while !Task.isCancelled {
                if !turningOff { load() }
                try? await Task.sleep(for: .seconds(muse?.state == .connecting ? 2 : 5))
            }
        }
        .onDisappear { asks += 1 }
    }

    private func load() {
        asks += 1
        let ask = asks
        model.loadBots(on: link) { after in
            if ask == asks { list = after }
        }
    }

    private func turnOff(_ muse: MuseRow) {
        asks += 1
        turningOff = true
        model.botAction(.turnOff(muse.id), on: link) { after in
            turningOff = false
            if let after { list = after }
        }
    }
}

/// Muse in the list, as any bot's row: its picture, its name, what it may do and how it stands.
struct MuseRowLabel: View {
    var muse: MuseRow
    var link: HostLink
    /// Beside a chat, among the bots' rows there: their size, and one line under the name.
    var small = false

    var body: some View {
        if small {
            HStack(spacing: 12) {
                BotAvatar(hash: muse.avatar, bot: muse.id, link: link, size: 44)
                VStack(alignment: .leading, spacing: 1) {
                    Text(muse.name).font(.ui(.body).weight(.semibold)).foregroundStyle(Trek.foreground).lineLimit(1)
                    Text([muse.words, muse.may ?? ""].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.ui(.subheadline))
                        .foregroundStyle(Trek.muted)
                        .lineLimit(1)
                }
            }
            .padding(.vertical, 8)
            .accessibilityElement(children: .combine)
        } else {
            HStack(spacing: 12) {
                BotAvatar(hash: muse.avatar, bot: muse.id, link: link)
                VStack(alignment: .leading, spacing: 3) {
                    Text(muse.name).foregroundStyle(Trek.foreground)
                    if let may = muse.may, !may.isEmpty {
                        Text(may).font(.ui(.footnote)).foregroundStyle(Trek.muted).lineLimit(1)
                    }
                    StateLine(words: muse.words, tint: muse.state.tint)
                }
                .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
            }
            .accessibilityElement(children: .combine)
        }
    }
}

/// A line of what it did, and how long ago.
private struct MuseNoteRow: View {
    var note: MuseNote

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            // Verbatim: a thread's title in it may be Muse's words, or someone's it read.
            Text(verbatim: note.text)
                .font(.ui(.subheadline))
                .foregroundStyle(note.failed == true ? Trek.failed : Trek.foreground)
                .fixedSize(horizontal: false, vertical: true)
            TimelineView(.everyMinute) { now in
                Text(RemoteCard.ago(note.at, now: RemoteCard.nowMs(now.date)))
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

extension MuseState {
    /// As a bot's: green when it's there, red when it can't be reached, quiet otherwise.
    var tint: Color {
        switch self {
        case .connected: Trek.done
        case .cantReach: Trek.failed
        case .off, .connecting, .unknown: Trek.muted
        }
    }
}
