import SwiftUI

/// Making a bot of Trek's own, on a computer that serves bots as chats: who it is, what it's
/// for, what it should do, and when it runs by itself. The schedule is picked, never typed: the
/// computer gets it in the words its own schedule field takes. Everything here can be changed on
/// the computer later.
struct NewBotView: View {
    var link: HostLink
    var list: BotsList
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

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                who
                if !list.roles.isEmpty { roles }
                if role?.isStudyPartner != true { told }
                schedule
                if list.agents.count > 1 { agent }
                make
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 28)
            .readableWidth()
        }
        .scrollDismissesKeyboard(.interactively)
        .background(Trek.background)
        .navigationTitle("New bot")
        .navigationBarTitleDisplayMode(.inline)
        // The form has the screen, as a thread has: nothing of the tabs lies over its button.
        .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
        .onAppear {
            model.botFoots.insert("new")
            if role == nil, let first = list.roles.first { pick(first) }
        }
        .onDisappear { model.botFoots.remove("new") }
    }

    // MARK: Who it is

    private var who: some View {
        VStack(spacing: 6) {
            // The character the starter comes with, as the bot will stand in its chat.
            if let pal = role?.pal, let look = BotCast.of(pal: pal) {
                BotFigure(character: look.character, dressed: look.dressed, size: 104, id: "new-\(pal)", lively: true)
                    .background(alignment: .bottom) { BotGround(width: 114) }
                    .id(pal)
                    .accessibilityHidden(true)
            } else {
                BotAvatar(hash: role.flatMap { list.pal($0.pal) }, pal: role?.pal, name: name, link: link, size: 96)
                    .id(role?.pal)
            }
            TextField("Name", text: $hire.name)
                .font(.ui(.title2).weight(.bold))
                .multilineTextAlignment(.center)
                .submitLabel(.done)
                .padding(.top, 6)
            TextField("What it’s for, in a few words", text: $hire.role, axis: .vertical)
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
                .submitLabel(.done)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 24)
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
        VStack(alignment: .leading, spacing: 4) {
            BotPageHeading("What it should do")
            BotCard {
                TextField("What it should do, and how", text: $hire.instructions, axis: .vertical)
                    .lineLimit(3...10)
                    .font(.ui(.subheadline))
                    .padding(14)
            }
        }
    }

    private var schedule: some View {
        VStack(alignment: .leading, spacing: 4) {
            BotPageHeading("Runs")
            BotCard {
                VStack(spacing: 0) {
                    Picker("Runs", selection: $runs.kind) {
                        ForEach(BotRuns.Kind.allCases) { Text($0.title).tag($0) }
                    }
                    .pickerStyle(.menu)
                    .tint(Trek.foreground)
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .padding(.horizontal, 4)
                    if runs.kind == .weekly {
                        Divider().overlay(Trek.border)
                        line("On") {
                            Picker("Day", selection: $runs.day) {
                                ForEach(BotRuns.days.indices, id: \.self) { Text(BotRuns.days[$0].capitalized).tag($0) }
                            }
                            .pickerStyle(.menu)
                            .tint(Trek.foreground)
                        }
                    }
                    if runs.kind.timed {
                        Divider().overlay(Trek.border)
                        DatePicker("At", selection: time, displayedComponents: .hourAndMinute)
                            .padding(.horizontal, 16)
                            .frame(minHeight: 48)
                    }
                    if runs.kind == .hours {
                        Divider().overlay(Trek.border)
                        Stepper(runs.every == 1 ? "Every hour" : "Every \(runs.every) hours", value: $runs.every, in: 1...24)
                            .padding(.horizontal, 16)
                            .frame(minHeight: 48)
                    }
                    if runs.kind != .asked {
                        Divider().overlay(Trek.border)
                        TextField("What to do when it runs", text: $hire.routine, axis: .vertical)
                            .lineLimit(2...6)
                            .padding(14)
                    }
                }
                .font(.ui(.subheadline))
            }
            Text(scheduleNote)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .padding(.horizontal, 16)
                .padding(.top, 4)
        }
    }

    private var scheduleNote: String {
        if role?.isStudyPartner == true, runs.kind == .asked {
            return "Its guide and the study folder are set up on \(link.name), with its daily review on a schedule unless you pick one."
        }
        if runs.kind == .asked { return "It works when you message it. A schedule can be added on \(link.name) later." }
        return "\(runs.said), by \(link.name)’s clock."
    }

    /// The time of day as a date, for the system's time picker.
    private var time: Binding<Date> {
        Binding {
            Calendar.current.date(bySettingHour: runs.hour, minute: runs.minute, second: 0, of: .now) ?? .now
        } set: { picked in
            let parts = Calendar.current.dateComponents([.hour, .minute], from: picked)
            (runs.hour, runs.minute) = (parts.hour ?? 9, parts.minute ?? 0)
        }
    }

    private var agent: some View {
        BotCard {
            line("Runs on") {
                Picker("Runs on", selection: Binding(get: { hire.agent ?? list.agents[0].key }, set: { hire.agent = $0 })) {
                    ForEach(list.agents) { Text($0.name).tag($0.key) }
                }
                .pickerStyle(.menu)
                .tint(Trek.foreground)
            }
            .font(.ui(.subheadline))
        }
    }

    private func line(_ name: String, @ViewBuilder value: () -> some View) -> some View {
        HStack {
            Text(name).foregroundStyle(Trek.foreground)
            Spacer(minLength: 8)
            value()
        }
        .padding(.leading, 16)
        .padding(.trailing, 4)
        .frame(minHeight: 48)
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
            .disabled(name.isEmpty || busy)
            if let error {
                Label(error, symbol: TrekSymbol.alert)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.failed)
                    .fixedSize(horizontal: false, vertical: true)
            }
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
        .frame(maxWidth: .infinity)
        .padding(.top, 4)
    }

    private func pick(_ r: BotRole) {
        role = r
        hire.roleKey = r.key
        hire.name = r.name
        hire.role = r.key == "own" ? "" : r.blurb
        hire.instructions = r.instructions ?? ""
        hire.pal = r.pal
        if hire.agent == nil { hire.agent = list.agents.first?.key }
        error = nil
    }

    private func send() {
        var hire = hire
        hire.name = name
        // The Mac uses the role title for its suggested first questions. Keep it for
        // unchanged starters, and send the description as written if the user edited it.
        if let role, role.key != "own", hire.role == role.blurb { hire.role = role.title }
        hire.schedule = runs.text
        // What to do on a run goes only with a schedule.
        if runs.kind == .asked { hire.routine = "" }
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
