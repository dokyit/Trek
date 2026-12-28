import SwiftUI

/// Making a bot of Trek's own, on a computer that serves bots as chats: who it is, what it's
/// for, what it should do, and when it runs by itself. The schedule is picked, never typed: the
/// computer gets it in the words its own schedule field takes. Everything here can be changed later.
struct NewBotView: View {
    var link: HostLink
    var list: BotsList
    /// The kind it is, on a computer that lists them (`BotKindsView`): what it needs is asked
    /// here too. None: the starters `bots` lists, picked on this page.
    var kind: BotKind? = nil
    /// The list with the new bot in it, and the new bot's id where it can be told.
    var made: (BotsList, String?) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var role: BotRole?
    @State private var hire = BotHire()
    @State private var runs = BotRuns()
    @State private var busy = false
    @State private var error: String?

    private var name: String { hire.name.trimmingCharacters(in: .whitespaces) }
    /// Why it can't be made yet.
    private var lacks: String? { kind.flatMap { BotNeedsView.lacks($0, hire, projects: link.projects, on: link.name) } }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                who
                if let kind {
                    BotNeedsView(link: link, kind: kind, hire: $hire)
                } else if !list.roles.isEmpty {
                    roles
                }
                if role?.isStudyPartner != true { told }
                schedule
                if list.agents.count > 1 { agent }
                if let kind, let may = kind.may { BotMayCard(may: may, ends: kind.ends, computer: link.name) }
                make
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 28)
            .readableWidth()
        }
        .scrollDismissesKeyboard(.interactively)
        .background(Trek.background)
        .navigationTitle(kind.map { $0.isOwn ? "New bot" : $0.role.title } ?? "New bot")
        .navigationBarTitleDisplayMode(.inline)
        // While the computer is asked: a refusal would find the words gone.
        .navigationBarBackButtonHidden(busy)
        // The form has the screen, as a thread has: nothing of the tabs lies over its button.
        .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
        .onAppear {
            model.botFoots.insert("new")
            if role == nil, let first = kind?.role ?? list.roles.first { pick(first) }
        }
        .onDisappear { model.botFoots.remove("new") }
    }

    // MARK: Who it is

    private var who: some View {
        VStack(spacing: 14) {
            if kind != nil {
                // The one it comes with, until another is picked.
                BotLookPicker(pal: Binding { hire.pal } set: { (hire.pal, hire.picked) = ($0, $0 != nil) }, link: link)
            } else {
                starts
            }
            VStack(spacing: 6) {
                TextField("Name", text: $hire.name)
                    .font(.ui(.title2).weight(.bold))
                    .multilineTextAlignment(.center)
                    .submitLabel(.done)
                TextField("What it’s for, in a few words", text: $hire.role, axis: .vertical)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                    .submitLabel(.done)
            }
            .padding(.horizontal, 24)
        }
        .frame(maxWidth: .infinity)
    }

    /// The character the starter comes with, as the bot will stand in its chat.
    @ViewBuilder private var starts: some View {
        if role?.key == "own" {
            BotOutline(size: 96)
        } else if let pal = role?.pal, let look = BotCast.of(pal: pal) {
            BotFigure(character: look.character, dressed: look.dressed, size: 104, id: "new-\(pal)", lively: true)
                .background(alignment: .bottom) { BotGround(width: 114) }
                .id(pal)
                .accessibilityHidden(true)
        } else {
            BotAvatar(hash: role.flatMap { list.pal($0.pal) }, pal: role?.pal, name: name, link: link, size: 96)
                .id(role?.pal)
        }
    }

    private var roles: some View {
        VStack(alignment: .leading, spacing: 4) {
            BotPageHeading("Start from")
            let columns = typeSize.isAccessibilitySize ? 1 : 2
            VStack(spacing: 10) {
                ForEach(Array(stride(from: 0, to: list.roles.count, by: columns)), id: \.self) { start in
                    HStack(spacing: 10) {
                        ForEach(list.roles[start...].prefix(columns)) { r in starter(r) }
                        if start + columns > list.roles.count { Color.clear }
                    }
                    // Let the longest description set the height for both buttons.
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private func starter(_ r: BotRole) -> some View {
        let picked = role?.key == r.key
        return Button { pick(r) } label: {
            VStack(alignment: .leading, spacing: 3) {
                Text(r.title)
                    .font(.ui(.subheadline).weight(.semibold))
                    .foregroundStyle(Trek.foreground)
                Text(r.blurb)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, minHeight: 64, maxHeight: .infinity, alignment: .topLeading)
            .background(Trek.surface, in: RoundedRectangle(cornerRadius: Trek.corner(14), style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: Trek.corner(14), style: .continuous)
                    .strokeBorder(picked ? Trek.foreground : Trek.border, lineWidth: picked ? 1.5 : 0.5)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }

    // MARK: What it does, and when

    private var told: some View {
        BotFormPart(title: "What it should do") {
            TextField("What it should do, and how", text: $hire.instructions, axis: .vertical)
                .lineLimit(3...10)
                .font(.ui(.subheadline))
                .padding(14)
        }
    }

    private var schedule: some View {
        BotFormPart(title: "Runs", note: scheduleNote) { BotRunsFields(runs: $runs, routine: $hire.routine) }
    }

    /// The kind's own schedule, where it's written some way this app can't: it goes as it is
    /// unless another is picked.
    private var unread: String? {
        guard let written = kind?.schedule, !written.isEmpty, BotRuns(written) == nil, runs == BotRuns() else { return nil }
        return written
    }

    private var scheduleNote: String {
        if let unread { return "It runs \(unread) unless you pick another, by \(link.name)’s clock." }
        if role?.isStudyPartner == true, runs.kind == .asked, kind?.schedule.isEmpty != false {
            return "Its guide and the study folder are set up on \(link.name), with its daily review on a schedule unless you pick one."
        }
        if runs.kind == .asked {
            return kind == nil ? "It works when you message it. A schedule can be added on \(link.name) later." : "It works when you message it. A schedule can be added later."
        }
        return "\(runs.saidHere), by \(link.name)’s clock."
    }

    private var agent: some View {
        BotCard {
            BotFormLine("Runs on") {
                Picker("Runs on", selection: Binding(get: { hire.agent ?? list.agents[0].key }, set: { hire.agent = $0 })) {
                    ForEach(list.agents) { Text($0.name).tag($0.key) }
                }
                .pickerStyle(.menu)
                .tint(Trek.foreground)
            }
            .font(.ui(.subheadline))
        }
    }

    // MARK: Making it

    private var make: some View {
        VStack(spacing: 10) {
            Button(action: send) {
                HStack(spacing: 8) {
                    if busy { ProgressView().controlSize(.small) }
                    Text(name.isEmpty ? "Make bot" : "Make \(name)").lineLimit(1)
                }
                .frame(maxWidth: .infinity)
            }
            .buttonStyle(.contentProminent)
            .controlSize(.large)
            .disabled(name.isEmpty || busy || lacks != nil)
            if let lacks {
                Text(lacks)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let error { BotFormError(text: error) }
            // Under the list of kinds, where there is one.
            if kind == nil {
                NavigationLink {
                    AddBotView(link: link, list: list, own: false) { made($0, nil) }
                } label: {
                    Text("Add one you already have")
                        .font(.ui(.subheadline).weight(.medium))
                        .foregroundStyle(Trek.foreground)
                        .frame(minHeight: 44)
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 4)
    }

    private func pick(_ r: BotRole) {
        role = r
        hire.roleKey = r.key
        hire.name = r.name
        hire.role = r.key == "own" ? "" : r.blurb
        hire.instructions = r.instructions ?? ""
        // Your own is given one no other bot has, unless one is picked.
        hire.pal = kind.map(\.stands) ?? (r.key == "own" ? nil : r.pal)
        hire.picked = false
        if hire.agent == nil { hire.agent = list.agents.first?.key }
        if let kind {
            runs = BotRuns(kind.schedule) ?? BotRuns()
            hire.routine = kind.routine
            BotNeedsView.start(kind, projects: link.projects, &hire)
        }
        error = nil
    }

    private func send() {
        var hire = hire
        hire.name = name
        // The Mac uses the role title for its suggested first questions. Keep it for
        // unchanged starters, and send the description as written if the user edited it.
        if let role, role.key != "own", hire.role == role.blurb { hire.role = role.title }
        hire.schedule = unread ?? runs.text
        // What to do on a run goes only with a schedule, but where the kind came with one: its
        // words without a time say that it was cleared (a Study partner's daily review).
        if runs.kind == .asked, kind?.schedule.isEmpty != false { hire.routine = "" }
        let before = Set(list.bots.map(\.id))
        (busy, error) = (true, nil)
        model.hireBot(hire, on: link) { result in
            busy = false
            switch result {
            case .success(let after):
                model.show("Made \(hire.name)")
                // Other clients can add bots during this request too.
                let added = after.bots.filter { !before.contains($0.id) }
                made(after, added.count == 1 ? added.first?.id : nil)
            case .failure(let no):
                // Nothing was made: what was written stays.
                error = no.message
            }
        }
    }
}
