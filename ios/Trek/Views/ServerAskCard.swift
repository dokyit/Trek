import SwiftUI

/// A remote server asks before it does something: who asks, its message in its own plain words, and
/// exactly the choices or fields that came, pinned over the composer as every request is. The
/// Mac's card has the same (`server_card.rs`).
struct ServerAskCard: View {
    var ask: ServerAsk
    var threadID: String

    @Environment(AppModel.self) private var model
    @Environment(\.requestScroller) private var scroller
    @State private var given: [String: ServerValue] = [:]
    @State private var note: String?
    @State private var sending = false
    @State private var expanded = false
    @State private var messageHeight: CGFloat = 0
    @State private var felt = 0
    @State private var up: ContinuousClock.Instant?
    @FocusState private var typing: String?

    private var form: ServerForm { ask.form }
    private var link: HostLink? { model.link(for: threadID) }
    private var off: Bool { sending || link?.connection != .connected }
    private static let folded: CGFloat = 170

    var body: some View {
        CardChrome(tint: Trek.ember, wash: true, symbol: TrekSymbol.permissions, title: form.title) {
            if let account = form.account { line(account).padding(.top, -8) }
            if form.again { line("\(form.from) asks again: what it asked before ran out, or it has more to ask.") }
            if !form.message.isEmpty { message }
            if let (field, choices) = form.buttons {
                name(field)
                buttons(field, choices)
            } else {
                ForEach(form.fields, id: \.key) { field in
                    VStack(alignment: .leading, spacing: 8) {
                        name(field)
                        takes(field)
                    }
                }
                BesideOrOver(overAlignment: .center, spacing: 10) {
                    cancel
                    Button { send(given) } label: { PrimaryLabel(title: form.fields.isEmpty ? "Continue" : "Answer") }
                        .buttonStyle(.contentProminent)
                        .tint(Trek.ember)
                        .controlSize(.large)
                        .disabled(off || !form.complete(given))
                }
            }
            if let note {
                Label { Text(note) } icon: { Image(symbol: TrekSymbol.warning) }
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.caution)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if form.lasts {
                line(ask.lasting ? "An “always” choice is kept at \(form.from), not in Trek."
                                 : "An “always” choice is kept at \(form.from), not in Trek. It’s made on \(link?.name ?? "your computer").")
            }
        }
        .onAppear {
            given = form.suggested
            up = .now
        }
        .sensoryFeedback(.impact(weight: .medium), trigger: felt)
        .onChange(of: typing) { if let typing { scroller?.reveal(fieldID(typing)) } }
        .accessibilityIdentifier("server-ask-card")
    }

    private func fieldID(_ key: String) -> String { "\(ask.requestId)-\(key)" }

    private func line(_ text: String) -> some View {
        Text(verbatim: text)
            .font(.ui(.footnote))
            .foregroundStyle(Trek.muted)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The server's words: never Markdown here, so nothing in them is a link or stands out as Trek's.
    private var message: some View {
        let long = messageHeight > Self.folded + 24
        return VStack(alignment: .leading, spacing: 6) {
            ScrollView {
                Text(verbatim: form.message)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.foreground)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(10)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { messageHeight = $0 }
            }
            .scrollDisabled(!expanded)
            .frame(height: long ? (expanded ? min(messageHeight, 320) : Self.folded) : max(messageHeight, 1))
            .background(Trek.foreground.opacity(0.05), in: RoundedRectangle(cornerRadius: Trek.corner(8), style: .continuous))
            if long {
                Button(expanded ? "Show less" : "Show all of it") { withAnimation(.snappy) { expanded.toggle() } }
                    .font(.ui(.footnote).weight(.medium))
                    .foregroundStyle(Trek.needsYou)
            }
        }
    }

    private func name(_ field: ServerField) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: field.required || form.buttons != nil ? field.title : "\(field.title) (optional)")
                .font(.ui(.subheadline).weight(.medium))
            if !field.about.isEmpty { line(field.about) }
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    // MARK: One pick

    /// The yes for this once first, what the server would keep under it, its no last: one over the
    /// other, as their names can be long.
    @ViewBuilder
    private func buttons(_ field: ServerField, _ choices: [ServerChoice]) -> some View {
        let yesOrNo = choices.contains(where: \.no)
        let main = yesOrNo ? choices.first { !$0.no && !$0.lasting } : nil
        let rest = choices.filter { $0 != main && !$0.no }
        let noes = choices.filter(\.no)
        VStack(spacing: 8) {
            if rest.isEmpty, noes.count == 1, let main {
                BesideOrOver(overAlignment: .center, spacing: 10) {
                    plain(field, noes[0])
                    primary(field, main)
                }
            } else {
                if let main { primary(field, main) }
                ForEach(rest, id: \.value) { plain(field, $0) }
                ForEach(noes, id: \.value) { plain(field, $0) }
                if noes.isEmpty { cancel }
            }
        }
    }

    private func primary(_ field: ServerField, _ choice: ServerChoice) -> some View {
        Button { pick(field, choice) } label: { PrimaryLabel(title: choice.title) }
            .buttonStyle(.contentProminent)
            .tint(Trek.ember)
            .controlSize(.large)
            .disabled(off)
    }

    private func plain(_ field: ServerField, _ choice: ServerChoice) -> some View {
        Button { pick(field, choice) } label: {
            Text(verbatim: choice.title).multilineTextAlignment(.center).frame(maxWidth: .infinity)
        }
        .buttonStyle(.content)
        .controlSize(.large)
        .disabled(off || (choice.lasting && !ask.lasting))
    }

    private var cancel: some View {
        Button { send(nil) } label: { Text("Cancel").frame(maxWidth: .infinity) }
            .buttonStyle(.content)
            .controlSize(.large)
            .disabled(off)
    }

    private func pick(_ field: ServerField, _ choice: ServerChoice) { send([field.key: .text(choice.value)]) }

    // MARK: A form

    @ViewBuilder
    private func takes(_ field: ServerField) -> some View {
        switch field.kind {
        case .text, .number:
            TextField(Self.hint(field), text: Binding(get: { given[field.key]?.typed ?? "" }, set: { given[field.key] = .text($0); note = nil }))
                .keyboardType(Self.keyboard(field))
                .textInputAutocapitalization(field.format == nil ? .sentences : .never)
                .autocorrectionDisabled(field.format != nil)
                .font(.ui(.subheadline))
                .padding(.horizontal, 10)
                .padding(.vertical, 10)
                .fieldGround()
                .focused($typing, equals: field.key)
                .accessibilityLabel(field.title)
                .id(fieldID(field.key))
        case .yesNo:
            HStack(spacing: 8) {
                row("Yes", on: given[field.key] == .yes(true), several: false) { given[field.key] = .yes(true) }
                    .disabled(field.lasting && !ask.lasting)
                row("No", on: given[field.key] == .yes(false), several: false) { given[field.key] = .yes(false) }
            }
        case .choice, .several:
            VStack(spacing: 6) {
                ForEach(field.choices, id: \.value) { choice in
                    row(choice.title, on: given[field.key]?.has(choice.value) == true, several: field.kind == .several) { toggle(field, choice.value) }
                        .disabled(choice.lasting && !ask.lasting)
                }
            }
        case .unknown:
            EmptyView()
        }
    }

    private func row(_ title: String, on: Bool, several: Bool, _ tap: @escaping () -> Void) -> some View {
        Button { note = nil; withAnimation(.snappy(duration: 0.15)) { tap() } } label: {
            HStack(spacing: 10) {
                Image(systemName: on ? (several ? "checkmark.square.fill" : "largecircle.fill.circle") : (several ? "square" : "circle"))
                    .foregroundStyle(on ? Trek.accent : Trek.muted)
                    .font(.system(size: 17))
                Text(verbatim: title).font(.ui(.subheadline)).foregroundStyle(Trek.foreground)
                Spacer(minLength: 0)
            }
            .padding(10)
            .background(on ? Trek.accent.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous).strokeBorder(on ? Trek.accent.opacity(0.7) : Trek.foreground.opacity(0.1), lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func toggle(_ field: ServerField, _ value: String) {
        guard field.kind == .several else { return given[field.key] = .text(value) }
        var all: [String] = if case .several(let now)? = given[field.key] { now } else { [] }
        if let at = all.firstIndex(of: value) { all.remove(at: at) } else { all.append(value) }
        given[field.key] = .several(all)
    }

    private static func hint(_ field: ServerField) -> String {
        switch field.format {
        case "email": "name@example.com"
        case "uri": "https://"
        case "date": "2026-12-24"
        case "date-time": "2026-12-24T09:30:00Z"
        default: ""
        }
    }

    private static func keyboard(_ field: ServerField) -> UIKeyboardType {
        switch (field.kind, field.format) {
        case (.number, _): .numbersAndPunctuation
        case (_, "email"): .emailAddress
        case (_, "uri"): .URL
        default: .default
        }
    }

    // MARK: Answering

    /// A choice the server keeps needs the phone's owner, as "Allow for this session" does.
    private func send(_ answer: [String: ServerValue]?) {
        guard ServerAsk.takesTaps(up: up) else { return }
        note = nil
        guard form.picksLasting(answer ?? [:]) else { return go(answer) }
        sending = true
        Task {
            let result = await DeviceOwner.confirm("Let \(form.from) do this without asking again.")
            sending = false
            switch result {
            case .success: go(answer)
            case .failure(let e): if let message = e.message { note = message }
            }
        }
    }

    private func go(_ answer: [String: ServerValue]?) {
        typing = nil
        sending = true
        felt += 1
        model.answerServer(ask, in: threadID, answer) { why in
            sending = false
            note = why
        }
    }
}
