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

/// A request card as the Mac draws it: the icon in the card's colour (muted when it has none), the
/// title in semibold, on the panel colour with a rim of the tint; an approval also gets a wash of it.
/// Every request waits on you, so its tint is ember.
struct CardChrome<Content: View>: View {
    var tint: Color?
    var wash = false
    var symbol: String
    var title: String
    @ViewBuilder var content: Content

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: Trek.corner(16), style: .continuous) }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(symbol: symbol)
                    .font(.ui(size: 14, weight: .medium, relativeTo: .subheadline))
                    .foregroundStyle(tint ?? Trek.muted)
                    // Decoration: VoiceOver read the key as "Passwords".
                    .accessibilityHidden(true)
                Text(title).font(.ui(.subheadline).weight(.semibold))
                Spacer()
            }
            content
        }
        .padding(14)
        .background {
            // The shadow is the shape's: on the whole card its words cast one too, over its own
            // fill, and greyed it.
            shape.fill(Trek.elevated).shadow(color: .black.opacity(0.1), radius: 16, y: 6)
            if wash, let tint { shape.fill(tint.opacity(0.07)) }
        }
        .overlay(shape.strokeBorder(tint.map { $0.opacity(wash ? 0.6 : 0.45) } ?? Trek.foreground.opacity(0.12), lineWidth: 1))
    }
}

/// The Mac's primary button: ember, its label in the theme's ink for it.
struct PrimaryLabel: View {
    var title: String
    /// What it says where the whole title doesn't fit (never cut off with an ellipsis).
    var short: String? = nil
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        ViewThatFits(in: .horizontal) {
            Text(title).fontWeight(.semibold).lineLimit(1).fixedSize()
            Text(short ?? title).fontWeight(.semibold).lineLimit(1).minimumScaleFactor(0.8)
        }
        // Ember's ink on the grey an unavailable button turns: nothing to read on either theme.
        .foregroundStyle(enabled ? Trek.onEmber : Trek.muted)
        .frame(maxWidth: .infinity)
    }
}

struct ApprovalCard: View {
    var request: ApprovalRequest
    var agentName: String
    var threadID: String
    var answer: (AnswerResponse) -> Void
    @Environment(AppModel.self) private var model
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

    /// Who wants to do what. A bot's request, and Muse's, already says whose it is: the agent in
    /// the thread isn't the one asking (`card_heading` on the Mac, by the same ids).
    static func heading(_ agent: String, _ request: ApprovalRequest) -> String {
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
        CardChrome(tint: Trek.ember, wash: true, symbol: TrekSymbol.permissions, title: Self.heading(agentName, request)) {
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

            BesideOrOver(overAlignment: .center, spacing: 10) {
                Button {
                    answer(.approval(.deny))
                } label: {
                    Text("Deny").frame(maxWidth: .infinity)
                }
                .buttonStyle(.content)
                .controlSize(.large)

                // A destructive-looking command gets no visual push towards Allow.
                if warning == nil {
                    Button {
                        answer(.approval(.allow, read: !isLong || expanded))
                    } label: {
                        PrimaryLabel(title: request.sessionLabel == nil ? "Allow" : "Allow once")
                    }
                    .buttonStyle(.contentProminent)
                    .tint(Trek.ember)
                    .controlSize(.large)
                    .disabled(Self.mustOpen(request, isLong: isLong, expanded: expanded))
                } else {
                    Button {
                        answer(.approval(.allow, read: !isLong || expanded))
                    } label: {
                        Text(request.sessionLabel == nil ? "Allow" : "Allow once").frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.content)
                    .controlSize(.large)
                    .disabled(Self.mustOpen(request, isLong: isLong, expanded: expanded))
                }

                // Only where the Mac takes it (its Settings › Phone, the user's rules): it refuses
                // otherwise.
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
                        Image(systemName: "ellipsis").frame(width: 22, height: 22)
                    }
                    .menuStyle(.button)
                    .buttonStyle(.content)
                    .tint(Trek.foreground)
                    .controlSize(.large)
                    .fixedSize()
                    .disabled(confirming)
                    .accessibilityLabel("More options")
                }
            }

            // An hour of Muse's messages here. No Face ID: whoever holds the phone can send them.
            if let label = request.sessionLabel {
                Button {
                    answer(.approval(.allowForSession, read: !isLong || expanded))
                } label: {
                    Text(label).frame(maxWidth: .infinity)
                }
                .buttonStyle(.content)
                .controlSize(.large)
                .disabled(Self.mustOpen(request, isLong: isLong, expanded: expanded))
                .accessibilityIdentifier("allow-for-longer")
            }
        }
        .onAppear { if Launch.sheet == "always-allow", offersRule { writingRule = true } }
        .sheet(isPresented: $writingRule) {
            if let draft = request.alwaysAllow {
                AlwaysAllowSheet(request: request, draft: draft, agentName: agentName, threadID: threadID)
            }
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
            .background(Trek.foreground.opacity(0.05), in: RoundedRectangle(cornerRadius: Trek.corner(8), style: .continuous))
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
        CardChrome(tint: Trek.ember, symbol: TrekSymbol.question, title: "\(agentName) has a question") {
            ForEach(Array(request.questions.enumerated()), id: \.offset) { qi, q in
                VStack(alignment: .leading, spacing: 8) {
                    Text(q.question).font(.ui(.body).weight(.medium))
                    ForEach(q.options, id: \.label) { option in
                        let on = picks[qi]?.contains(option.label) == true
                        Button {
                            withAnimation(.snappy(duration: 0.15)) { toggle(qi, option.label, multi: q.multi) }
                        } label: {
                            HStack(alignment: .top, spacing: 10) {
                                Image(systemName: on ? (q.multi ? "checkmark.square.fill" : "largecircle.fill.circle") : (q.multi ? "square" : "circle"))
                                    .foregroundStyle(on ? Trek.accent : Trek.muted)
                                    .font(.system(size: 17))
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(option.label).font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.foreground)
                                    if !option.description.isEmpty {
                                        Text(option.description).font(.ui(.caption)).foregroundStyle(Trek.muted)
                                    }
                                }
                                Spacer(minLength: 0)
                            }
                            .padding(10)
                            .background(on ? Trek.accent.opacity(0.08) : Color.clear, in: RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous).strokeBorder(on ? Trek.accent.opacity(0.7) : Trek.foreground.opacity(0.1), lineWidth: 1))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.press)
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
        CardChrome(tint: Trek.ember, symbol: TrekSymbol.plan, title: "\(agentName)'s plan") {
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
