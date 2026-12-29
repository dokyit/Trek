import SwiftUI

/// The request waiting on the user, pinned above the composer. Nothing here ever answers by itself:
/// the agent waits, on the Mac and here, until someone decides.
struct PendingRequestCard: View {
    var item: TItem
    var agentName: String
    /// Its thread's qualified id: which machine's settings "Allow for this session" answers to.
    var threadID: String
    var answer: (AnswerResponse) -> Void

    var body: some View {
        switch item.body {
        case .approval(let a): ApprovalCard(request: a, agentName: agentName, threadID: threadID, answer: answer)
        case .question(let q): QuestionCard(request: q, agentName: agentName, answer: answer)
        case .plan(let p): PlanCard(request: p, agentName: agentName, answer: answer)
        default: EmptyView()
        }
    }
}

/// A request card: what it asks as its title, in semibold, and who asks beside it in the muted ink,
/// on the panel colour inside a line of the tint. Every request waits on you, so its tint is ember,
/// and the line and the main button are all that say so: no wash under the card, no icon and no
/// shadow. The computer's card has a breath of ember as its ground (docs/CONTROLS.md); a card
/// that fills a phone's width would turn the screen orange with it.
struct CardChrome<Content: View>: View {
    var tint: Color?
    var title: String
    /// Who asks, where the title doesn't say so: the agent.
    var who: String? = nil
    @ViewBuilder var content: Content
    @Environment(\.colorSchemeContrast) private var contrast

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous) }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            // Who asks stands beside the title where both fit on a line, and under it where
            // they don't (a narrow window, large text).
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    heading.lineLimit(1)
                    Spacer(minLength: 0)
                    asker.lineLimit(1)
                }
                VStack(alignment: .leading, spacing: 2) {
                    heading.fixedSize(horizontal: false, vertical: true)
                    asker.lineLimit(2)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            content
        }
        .padding(16)
        .background(Trek.elevated, in: shape)
        .overlay(shape.strokeBorder(line, lineWidth: 1).allowsHitTesting(false))
    }

    private var heading: some View { Text(title).font(.ui(.headline).weight(.semibold)) }

    @ViewBuilder
    private var asker: some View {
        if let who { Text(who).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
    }

    private var line: Color {
        guard let tint else { return Trek.foreground.opacity(0.12) }
        return tint.opacity(contrast == .increased ? 1 : 0.6)
    }
}

extension View {
    /// The one ground for code, and for someone else's words quoted in a card: a tint of the ink
    /// and no line, in a thread and in a card alike.
    func codeGround(radius: Trek.Corner = .control) -> some View {
        background(Trek.foreground.opacity(0.05), in: RoundedRectangle(cornerRadius: Trek.corner(radius), style: .continuous))
            .background(Trek.underCard, in: RoundedRectangle(cornerRadius: Trek.corner(radius), style: .continuous))
    }
}

/// One answer to pick, in a question's card and in a connection's: a plain row with no box at
/// rest. Picked, its mark wears the theme's accent (docs/COLOUR.md) and the row the firm fill of
/// what's on, so colour isn't all that says so.
struct ChoiceRow: View {
    /// How far the row's ground reaches past its mark and words on each side.
    static let inset: CGFloat = 10

    var title: String
    var detail: String = ""
    /// The title in semibold: where rows have a second line under it.
    var strong = false
    var on: Bool
    /// A box to tick, among several; a radio, for one.
    var several: Bool
    var tap: () -> Void
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Button(action: tap) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: on ? (several ? "checkmark.square.fill" : "largecircle.fill.circle") : (several ? "square" : "circle"))
                    .foregroundStyle(on ? Trek.accent : Trek.muted)
                    .font(.system(size: 17))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: title).font(.ui(.subheadline).weight(strong ? .semibold : .regular)).foregroundStyle(Trek.foreground)
                    if !detail.isEmpty {
                        // A step firmer on the picked row's fill (docs/CONTROLS.md).
                        Text(verbatim: detail).font(.ui(.footnote)).foregroundStyle(on ? Trek.foreground.opacity(0.8) : Trek.muted)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(Self.inset)
            .frame(minHeight: ControlLook.touch)
            .background {
                if on { ControlLook.shape(height: ControlLook.touch).fill(Trek.foreground.opacity(ControlLook.firm(scheme))) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// The Mac's primary button: ember, its label in the theme's ink for it.
struct PrimaryLabel: View {
    var title: String
    /// What it says where the whole title doesn't fit (never cut off with an ellipsis).
    var short: String? = nil
    /// It takes all the width it's given. Off where buttons stand at their own width, at the
    /// end of a wide card.
    var fills = true
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        ViewThatFits(in: .horizontal) {
            Text(title).fontWeight(.semibold).lineLimit(1).fixedSize()
            Text(short ?? title).fontWeight(.semibold).lineLimit(1).minimumScaleFactor(0.8)
        }
        // Ember's ink on the grey an unavailable button turns: nothing to read on either theme.
        .foregroundStyle(enabled ? Trek.onEmber : Trek.muted)
        .frame(maxWidth: fills ? .infinity : nil)
    }
}

struct ApprovalCard: View {
    var request: ApprovalRequest
    var agentName: String
    var threadID: String
    var answer: (AnswerResponse) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var expanded = false
    @State private var confirming = false
    @State private var detailHeight: CGFloat = 124
    /// "Always allow…": the rule being written (its sheet is up).
    @State private var writingRule = false

    /// "Run command" → "run a command": the request's title as the end of a sentence.
    static func phrase(_ title: String) -> String {
        let t = title.lowercased()
        if t.hasPrefix("run") || t.hasPrefix("bash") || t.hasPrefix("exec") { return "run a command" }
        if t.hasPrefix("edit") || t.hasPrefix("write") || t.hasPrefix("apply") { return "change files" }
        if t.hasPrefix("fetch") || t.hasPrefix("web") { return "go online" }
        if t.isEmpty { return "do something" }
        return "use \(title)"
    }

    /// The agents' own names for a command or an edit, of more than one word.
    private static let kinds: Set<String> = ["run command", "edit file", "write file", "apply patch"]

    /// "Run command" → "Run this command?": what the card asks, as the question it is. A title of
    /// several words already says what is asked ("Search the web", "Run a script in example.com")
    /// and is the question as it stands; one word is a tool's name.
    static func question(_ title: String) -> String {
        var asked = title.trimmingCharacters(in: .whitespacesAndNewlines)
        while let last = asked.last, ".?!:".contains(last) { asked.removeLast() }
        if asked.isEmpty { return "Allow this?" }
        if asked.contains(" "), !kinds.contains(asked.lowercased()) { return "\(asked)?" }
        return switch phrase(asked) {
        case "run a command": "Run this command?"
        case "change files": "Change these files?"
        case "go online": "Go online?"
        default: "Use \(asked)?"
        }
    }

    /// What is asked, and who asks. A bot's request, and Muse's, already says whose it is: the
    /// agent in the thread isn't the one asking (`card_heading` on the Mac, by the same ids).
    static func heading(_ agent: String, _ request: ApprovalRequest) -> (title: String, who: String?) {
        if request.requestId.hasPrefix("trek-browser-ask-each-time-no-session-bot-") {
            return (request.title, nil)
        }
        return (question(request.title), agent)
    }

    /// The same in one sentence, where the card isn't in sight (the sheet that writes a rule
    /// from it): "Codex wants to run a command".
    static func sentence(_ agent: String, _ request: ApprovalRequest) -> String {
        request.requestId.hasPrefix("trek-browser-ask-each-time-no-session-bot-")
            ? request.title : "\(agent) wants to \(phrase(request.title))"
    }

    /// Muse's words are opened in full before Allow takes them, as on the Mac: they may be someone
    /// else's, and what matters may be at the end.
    static func mustOpen(_ request: ApprovalRequest, isLong: Bool, expanded: Bool) -> Bool {
        isLong && !expanded && request.requestId.hasPrefix("trek-browser-ask-each-time-no-session-bot-send-muse-")
    }

    private var warning: String? { CommandRisk.warning(for: request.detail) }

    /// The card's line when it's asked about every time: by a rule of the user's, or by Trek itself.
    static func everyTime(_ request: ApprovalRequest) -> String? {
        request.askedBy.map { what in
            request.askedByTrek == true
                ? "Trek always asks about \(what)."
                : "Your rule asks about this every time: \(what)."
        }
    }

    /// "Allow for this session" is offered where the Mac takes it: its Settings › Phone allows it
    /// (`macAllows`, nil from a Mac that doesn't say), and it isn't asked about every time.
    static func offersSession(_ request: ApprovalRequest, macAllows: Bool?) -> Bool {
        macAllows != false && request.askedBy == nil && request.sessionLabel == nil
    }

    /// "Always allow…" is offered where the Mac has a rule for it to write, serves `rules`, and
    /// its own Settings › Phone lets this phone write rules (`macAllows`; nil: it doesn't say,
    /// so it doesn't).
    static func offersRule(_ request: ApprovalRequest, served: Bool, macAllows: Bool?) -> Bool {
        served && macAllows == true && request.alwaysAllow != nil && request.askedBy == nil
    }

    private var offersRule: Bool {
        Self.offersRule(request, served: model.serves(.rules, on: threadID), macAllows: model.link(for: threadID)?.macSettings?.phoneRules)
    }

    /// Roughly how many lines the detail wraps to in the card (~40 monospaced characters a line).
    private var estimatedLines: Int {
        request.detail.split(separator: "\n", omittingEmptySubsequences: false)
            .reduce(0) { $0 + max(1, Int((Double($1.count) / 40).rounded(.up))) }
    }

    private var isLong: Bool { estimatedLines > 7 }

    var body: some View {
        let heading = Self.heading(agentName, request)
        // On an iPad the buttons stand at their own width at the card's end; in a narrow window,
        // and at the largest text, they share the width.
        let fills = sizeClass != .regular || typeSize.isAccessibilitySize
        CardChrome(tint: Trek.ember, title: heading.title, who: heading.who) {
            detail

            // Its agent's word for it, which nobody has checked: small, and over the warning.
            if model.serves(.approvalAbout, on: threadID), let about = request.about, !about.isEmpty {
                Text(about)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("approval-about")
            }

            if let warning {
                Label {
                    Text("Looks destructive: \(warning). Read it all before allowing.")
                } icon: {
                    Image(symbol: TrekSymbol.warning)
                }
                .font(.ui(.footnote).weight(.medium))
                .foregroundStyle(Trek.failed)
                .fixedSize(horizontal: false, vertical: true)
            }

            if let why = Self.everyTime(request) {
                Text(why)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }

            BesideOrOver(overAlignment: .center, spacing: 8) {
                if !fills { Spacer(minLength: 0) }
                // The rarer answers first and quiet, so Deny and Allow are the two at the end.
                if !typeSize.isAccessibilitySize { more }

                Button {
                    answer(.approval(.deny))
                } label: {
                    Text("Deny").frame(minWidth: 56).frame(maxWidth: fills ? .infinity : nil)
                }
                .buttonStyle(.content)
                .controlSize(.large)

                // A destructive-looking command gets no visual push towards Allow.
                if warning == nil {
                    Button {
                        answer(.approval(.allow, read: !isLong || expanded))
                    } label: {
                        PrimaryLabel(title: request.sessionLabel == nil ? "Allow" : "Allow once", fills: fills).frame(minWidth: 56)
                    }
                    .buttonStyle(.contentProminent)
                    .tint(Trek.ember)
                    .controlSize(.large)
                    .disabled(Self.mustOpen(request, isLong: isLong, expanded: expanded))
                } else {
                    Button {
                        answer(.approval(.allow, read: !isLong || expanded))
                    } label: {
                        Text(request.sessionLabel == nil ? "Allow" : "Allow once").frame(minWidth: 56).frame(maxWidth: fills ? .infinity : nil)
                    }
                    .buttonStyle(.content)
                    .controlSize(.large)
                    .disabled(Self.mustOpen(request, isLong: isLong, expanded: expanded))
                }

                // One over the other, it comes last.
                if typeSize.isAccessibilitySize { more }
            }

            // An hour of Muse's messages here. No Face ID: whoever holds the phone can send them.
            if let label = request.sessionLabel {
                Button {
                    answer(.approval(.allowForSession, read: !isLong || expanded))
                } label: {
                    Text(label).frame(maxWidth: fills ? .infinity : nil)
                }
                .buttonStyle(.content)
                .controlSize(.large)
                .disabled(Self.mustOpen(request, isLong: isLong, expanded: expanded))
                .accessibilityIdentifier("allow-for-longer")
                // At its own width on an iPad, under Deny and Allow at the card's end.
                .frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        .onAppear { if Launch.sheet == "always-allow", offersRule { writingRule = true } }
        .sheet(isPresented: $writingRule) {
            if let draft = request.alwaysAllow {
                AlwaysAllowSheet(request: request, draft: draft, agentName: agentName, threadID: threadID)
            }
        }
    }

    /// "Allow for this session…" and "Always allow…", only where the Mac takes them (its Settings ›
    /// Phone, the user's rules): it refuses otherwise. A quiet control: the card has two buttons.
    @ViewBuilder
    private var more: some View {
        let session = Self.offersSession(request, macAllows: model.link(for: threadID)?.macSettings?.sessionApprovals)
        if session || offersRule {
            Menu {
                if session {
                    Button("Allow for this session…", systemImage: "checkmark.seal") { allowForSession() }
                }
                if offersRule {
                    Button("Always allow…", symbol: TrekSymbol.permissions) { writingRule = true }
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(Trek.foreground)
                    .quietControl(height: ControlLook.touch)
            }
            .disabled(confirming)
            .accessibilityLabel("More options")
        }
    }

    /// The command or file in full: wrapped, monospaced, selectable. A long one starts folded to
    /// about seven lines with "Show all", then scrolls inside the card.
    @ViewBuilder
    private var detail: some View {
        let text = Text(request.detail)
            .font(.code(.footnote))
            .foregroundStyle(Trek.foreground)
            .frame(maxWidth: .infinity, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
            .padding(10)
        VStack(alignment: .leading, spacing: 6) {
            Group {
                if !isLong {
                    text
                } else {
                    ScrollView {
                        text.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { detailHeight = $0 }
                    }
                    .scrollDisabled(!expanded)
                    .scrollIndicators(expanded ? .automatic : .hidden)
                    .frame(height: expanded ? min(detailHeight, 300) : 124)
                    .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: expanded ? 1 : 0.7),
                                                 .init(color: .black.opacity(expanded ? 1 : 0.15), location: 1)],
                                         startPoint: .top, endPoint: .bottom))
                }
            }
            .codeGround()
            if isLong {
                Button(expanded ? "Show less" : "Show all \(estimatedLines) lines") {
                    withAnimation(.snappy) { expanded.toggle() }
                }
                .font(.ui(.footnote).weight(.medium))
                .foregroundStyle(Trek.needsYou)
            }
        }
    }

    /// "Allow for session" stops the agent asking for this kind of action, so it needs the
    /// phone's owner: Face ID, Touch ID or the passcode before anything is sent.
    private func allowForSession() {
        confirming = true
        Task {
            let result = await DeviceOwner.confirm("Let \(agentName) \(Self.phrase(request.title)) without asking again this session.")
            confirming = false
            switch result {
            case .success: answer(.approval(.allowForSession))
            case .failure(let e): if let message = e.message { model.show(message, error: true) }
            }
        }
    }
}

/// Scrolls the requests over the composer to a field being typed in, once the keyboard is up.
final class RequestScroller {
    var proxy: ScrollViewProxy?

    func reveal(_ id: String) {
        // Now, and again once the keyboard has risen (the requests' room shrinks as it does).
        for delay in [0.05, 0.4] {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                withAnimation(.snappy) { self?.proxy?.scrollTo(id, anchor: .bottom) }
            }
        }
    }
}

extension EnvironmentValues {
    @Entry var requestScroller: RequestScroller? = nil
}

struct QuestionCard: View {
    var request: QuestionRequest
    var agentName: String
    var answer: (AnswerResponse) -> Void
    @State private var picks: [Int: Set<String>] = [:]
    @State private var other: [Int: String] = [:]
    /// The question whose answer is being typed.
    @FocusState private var typing: Int?
    @Environment(\.requestScroller) private var scroller

    private func fieldID(_ qi: Int) -> String { "\(request.requestId)-answer-\(qi)" }

    var body: some View {
        CardChrome(tint: Trek.ember, title: request.questions.count == 1 ? "Question" : "\(request.questions.count) questions", who: agentName) {
            ForEach(Array(request.questions.enumerated()), id: \.offset) { qi, q in
                VStack(alignment: .leading, spacing: 8) {
                    Text(q.question).font(.ui(.body).weight(.medium))
                    ForEach(q.options, id: \.label) { option in
                        ChoiceRow(title: option.label, detail: option.description, strong: true,
                                  on: picks[qi]?.contains(option.label) == true, several: q.multi) {
                            withAnimation(.snappy(duration: 0.15)) { toggle(qi, option.label, multi: q.multi) }
                        }
                        // Its mark stands on the card's text edge.
                        .padding(.horizontal, -ChoiceRow.inset)
                    }
                    AnswerField(secret: q.secret, text: Binding(get: { other[qi] ?? "" }, set: { other[qi] = $0 }))
                        .font(.ui(.subheadline))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .fieldGround()
                        .focused($typing, equals: qi)
                        .id(fieldID(qi))
                }
            }
            Button {
                answer(.questions(answers))
            } label: {
                PrimaryLabel(title: "Answer")
            }
            .buttonStyle(.contentProminent)
            .tint(Trek.ember)
            .controlSize(.large)
            .disabled(answers.count < request.questions.count)
        }
        // An option ticked or cleared is felt, as a picker's wheel is.
        .sensoryFeedback(.selection, trigger: picks)
        .onChange(of: typing) {
            if let qi = typing { scroller?.reveal(fieldID(qi)) }
        }
    }

    private func toggle(_ qi: Int, _ label: String, multi: Bool) {
        var set = picks[qi] ?? []
        if set.contains(label) { set.remove(label) } else {
            if !multi { set = [] }
            set.insert(label)
        }
        picks[qi] = set
        if !multi { other[qi] = "" }
    }

    private var answers: [QuestionAnswer] {
        request.questions.enumerated().compactMap { qi, q in
            let typed = (other[qi] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let chosen = q.options.map(\.label).filter { picks[qi]?.contains($0) == true }
            let value = typed.isEmpty ? chosen.joined(separator: ", ") : typed
            return value.isEmpty ? nil : QuestionAnswer(question: q.question, answer: value)
        }
    }
}

struct PlanCard: View {
    var request: PlanRequest
    var agentName: String
    var answer: (AnswerResponse) -> Void
    @State private var showAll = false
    @State private var feedback = ""
    @State private var revising = false
    @FocusState private var writing: Bool
    @Environment(\.requestScroller) private var scroller
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        CardChrome(tint: Trek.ember, title: "Plan to review", who: agentName) {
            ScrollView {
                MarkdownText(text: request.markdown, size: 15)
            }
            // Enough of it to start reading, however large the text.
            .frame(maxHeight: showAll ? 360 : typeSize.isAccessibilitySize ? 260 : 150)
            .scrollDisabled(!showAll)
            .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: showAll ? 1 : 0.72),
                                         .init(color: showAll ? .black : .clear, location: 1)], startPoint: .top, endPoint: .bottom))
            Button(showAll ? "Show less" : "Show the whole plan") { withAnimation(.snappy) { showAll.toggle() } }
                .font(.ui(.footnote).weight(.medium))
                .foregroundStyle(Trek.needsYou)

            if revising {
                TextField("What should change?", text: $feedback, axis: .vertical)
                    .lineLimit(1...4)
                    .font(.ui(.subheadline))
                    .padding(10)
                    .fieldGround()
                    .focused($writing)
                    .id("\(request.requestId)-feedback")
            } else {
                Text("Nothing has been changed yet.").font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            // At the accessibility sizes, side by side they ran off both sides of the screen, and
            // took the composer under them along.
            BesideOrOver(overAlignment: .center, spacing: 10) {
                Button {
                    if revising { answer(.plan(approve: false, feedback: feedback)) } else { withAnimation(.snappy) { revising = true } }
                } label: {
                    Text(revising ? "Send back" : "Keep planning")
                        .lineLimit(1)
                        .minimumScaleFactor(typeSize.isAccessibilitySize ? 0.6 : 1)
                        .frame(maxWidth: typeSize.isAccessibilitySize ? .infinity : nil)
                }
                .buttonStyle(.content)
                .controlSize(.large)
                .fixedSize(horizontal: !typeSize.isAccessibilitySize, vertical: false)
                Button {
                    answer(.plan(approve: true, feedback: nil))
                } label: {
                    PrimaryLabel(title: "Approve and start", short: "Approve")
                }
                .buttonStyle(.contentProminent)
                .tint(Trek.ember)
                .controlSize(.large)
            }
        }
        .onChange(of: writing) {
            if writing { scroller?.reveal("\(request.requestId)-feedback") }
        }
    }
}
