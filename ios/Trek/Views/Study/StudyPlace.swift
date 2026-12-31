import SwiftUI

/// Study as a place of its own (an iPad's sidebar, Basecamp's row on an iPhone), as the Mac's
/// Study screen is: start a session of a kind, or go back to one. Sessions run in Trek on a
/// computer, in its study folder; the tutor asks on cards answered here.
struct StudyPlace: View {
    /// Opens a session's thread: pushed over Basecamp on an iPhone, picked in the list on an iPad.
    var open: (String) -> Void
    @Environment(AppModel.self) private var model
    /// The kind of session the New thread sheet is up for.
    @State private var starting: StudyKind?

    private var computers: [HostLink] { model.links.filter { !$0.isPhone } }
    private var serving: [HostLink] { computers.filter { $0.serves(.study) } }
    /// Where a new session starts: the picked computer when it has Study, else the first that does.
    private var machine: HostLink? {
        if let picked = model.computer, picked.serves(.study) { return picked }
        return serving.first
    }
    private var sessions: [ThreadSummary] { StudySessions.of(model.threads) }

    var body: some View {
        Group {
            if serving.isEmpty, sessions.isEmpty {
                PlaceMissing(title: StudySessions.title, symbol: StudySessions.symbol, about: StudySessions.about,
                             runs: "It runs", computers: computers) { $0.needsUpdateLine(for: StudySessions.title) }
            } else {
                CardForm {
                    start
                    past
                }
                .scrollContentBackground(.hidden)
                .readableMargins()
                .background(PageGround(color: Trek.grouped))
                .navigationTitle(StudySessions.title)
            }
        }
        .sheet(item: $starting) { kind in
            NewThreadSheet(on: machine, study: kind) { tid in open(tid) }
        }
    }

    /// The four kinds the phone can answer the tutor's cards for.
    @ViewBuilder
    private var start: some View {
        Section {
            ForEach(StudyKind.allCases) { kind in
                Button { starting = kind } label: {
                    SettingsLabel(title: kind.label, subtitle: kind.blurb, symbol: kind.symbol)
                }
                .tint(Trek.foreground)
                .disabled(machine == nil)
                .accessibilityHint("Starts a \(kind.label) session")
            }
        } header: {
            Text("Start a session")
        } footer: {
            Group {
                if let machine {
                    Text("The tutor asks on cards you answer here. Sessions run on \(machine.name), in its study folder.")
                } else if let link = computers.first(where: { $0.connection == .connected }) {
                    Text(link.needsUpdateLine(for: StudySessions.title))
                } else {
                    Text("Sessions start once \(computers.first?.name ?? "your computer") is connected.")
                }
            }
            .font(.ui(.footnote))
        }
    }

    @ViewBuilder
    private var past: some View {
        Section {
            if sessions.isEmpty {
                Text("No sessions yet. Each one you start is kept here, to come back to.")
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
            }
            ForEach(sessions) { t in
                Button { open(t.id) } label: {
                    SessionRow(thread: t, machine: model.links.count > 1 ? model.hostName(of: t.id) : nil)
                }
                .tint(Trek.foreground)
            }
        } header: {
            Text("Sessions")
        }
    }
}

/// A past session: its topic, then its kind, when it was last at work and (with several machines)
/// where.
private struct SessionRow: View {
    var thread: ThreadSummary
    var machine: String?

    var body: some View {
        let session = StudySessions.session(thread)
        let when = Date(timeIntervalSince1970: Double(thread.updatedAt) / 1000).formatted(.relative(presentation: .named))
        let status: String? = switch thread.runState {
        case .working: "Working"
        case .needsYou: "Needs you"
        default: nil
        }
        SettingsLabel(title: session?.topic ?? thread.title,
                      subtitle: ([session?.kind, status ?? when, machine] as [String?]).compactMap { $0 }.joined(separator: " · "),
                      symbol: session?.symbol ?? StudySessions.symbol)
    }
}
