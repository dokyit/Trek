import SwiftUI

/// What a kind of bot has to be given before it's made: the project it works in, one inbox and
/// whose emails or what about start it, or a switch for each thing it can use.
struct BotNeedsView: View {
    var link: HostLink
    var kind: BotKind
    @Binding var hire: BotHire

    /// The projects a job can work in: it makes its own copy of a repository.
    static func projects(_ all: [ProjectSummary]) -> [ProjectSummary] { all.filter(\.isRepo) }

    /// What `kind`'s form starts with.
    static func start(_ kind: BotKind, projects: [ProjectSummary], _ hire: inout BotHire) {
        hire.projectId = kind.needs == .project ? Self.projects(projects).first?.id : nil
        let on = kind.gives.filter { $0.on == true }.map(\.key)
        // One inbox is read, so it's clear which.
        hire.gives = kind.needs == .mail ? Array(on.prefix(1)) : on
        (hire.people, hire.about) = ("", "")
    }

    /// Why it can't be made yet.
    static func lacks(_ kind: BotKind, _ hire: BotHire, projects: [ProjectSummary], on computer: String) -> String? {
        if let missing = kind.missing { return missing }
        switch kind.needs {
        case .project where hire.projectId == nil:
            return Self.projects(projects).isEmpty ? "It works in a project that’s a git repository, and \(computer) has none in Trek." : "Choose the project it works in."
        case .unknown: return "Make this one on \(computer)."
        default: return nil
        }
    }

    var body: some View {
        switch kind.needs {
        case .project:
            let projects = Self.projects(link.projects)
            if !projects.isEmpty {
                BotFormPart(title: "Works in") {
                    Picker("Works in", selection: $hire.projectId) {
                        ForEach(projects) { Text(verbatim: $0.name).tag(Optional($0.id)) }
                    }
                    .pickerStyle(.menu)
                    .tint(Trek.foreground)
                    .font(.ui(.subheadline))
                    .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                    .padding(.horizontal, 4)
                }
            }
        case .mail:
            if !kind.gives.isEmpty {
                BotFormPart(title: "Inbox", note: kind.gives.first { hire.gives.contains($0.key) }?.note) {
                    Picker("Inbox", selection: Binding(get: { hire.gives.first ?? "" }, set: { hire.gives = $0.isEmpty ? [] : [$0] })) {
                        Text("None").tag("")
                        ForEach(kind.gives) { Text(verbatim: $0.title).tag($0.key) }
                    }
                    .pickerStyle(.menu)
                    .tint(Trek.foreground)
                    .font(.ui(.subheadline))
                    .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                    .padding(.horizontal, 4)
                }
                BotFormPart(title: "Starts on an email", note: "Names or words, with commas between. Leave both empty and it works when you message it.") {
                    VStack(spacing: 0) {
                        TextField("From", text: $hire.people, axis: .vertical)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .padding(14)
                        Divider().overlay(Trek.border)
                        TextField("About", text: $hire.about, axis: .vertical)
                            .padding(14)
                    }
                    .font(.ui(.subheadline))
                }
            }
        case .career:
            if !kind.gives.isEmpty {
                BotFormPart(title: "It can use") {
                    VStack(spacing: 0) {
                        ForEach(kind.gives) { give in
                            if give.key != kind.gives.first?.key { Divider().overlay(Trek.border) }
                            Toggle(isOn: given(give.key)) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(verbatim: give.title).font(.ui(.subheadline)).foregroundStyle(Trek.foreground)
                                    if let note = give.note {
                                        Text(verbatim: note)
                                            .font(.ui(.footnote))
                                            .foregroundStyle(Trek.muted)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }
                            .padding(.horizontal, 16)
                            .padding(.vertical, 10)
                            .frame(minHeight: 48)
                        }
                    }
                }
            }
        case .unknown, nil: EmptyView()
        }
    }

    private func given(_ key: String) -> Binding<Bool> {
        Binding(get: { hire.gives.contains(key) }, set: { on in
            hire.gives.removeAll { $0 == key }
            if on { hire.gives.append(key) }
        })
    }
}

/// What a new bot may do from the start, read before it's made; it's changed on the computer.
struct BotMayCard: View {
    var may: BotMay
    var ends: String?
    var computer: String

    var body: some View {
        BotFormPart(title: "What it may do", note: "Changed on \(computer).") {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: may.level).foregroundStyle(Trek.foreground)
                Text(verbatim: [may.words, ends ?? ""].filter { !$0.isEmpty }.joined(separator: " "))
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .font(.ui(.subheadline))
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .accessibilityElement(children: .combine)
        }
    }
}
