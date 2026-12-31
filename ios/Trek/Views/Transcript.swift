import SwiftUI

struct UserBubble: View {
    var text: String
    var images: Int
    var threadID = ""
    var itemID = ""
    @Environment(AppModel.self) private var model
    @State private var showingAll = false

    var body: some View {
        // A pasted log or crash report can run to megabytes: the bubble shows its start, and the
        // whole of it opens in a sheet that lays it out a stretch at a time.
        let preview = LongText.preview(text)
        HStack {
            Spacer(minLength: 48)
            VStack(alignment: .trailing, spacing: 6) {
                if images > 0, model.serves(.attachment, on: threadID), !itemID.isEmpty {
                    MessageImages(threadID: threadID, itemID: itemID, count: images)
                } else if images > 0 {
                    Label("\(images) image\(images == 1 ? "" : "s")", systemImage: "photo")
                        .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
                RichText(markdown: preview ?? text, size: 16)
                    .lineSpacing(2)
                    .environment(\.trekConversation, true)
                if preview != nil {
                    Button { showingAll = true } label: {
                        Label("Show all · \(LongText.size(text))", systemImage: "text.alignleft")
                            .font(.ui(.footnote).weight(.medium))
                            .foregroundStyle(Trek.link)
                    }
                    .buttonStyle(.plain)
                    .sheet(isPresented: $showingAll) { LongTextSheet(title: "Your message", text: text) }
                }
            }
            .padding(.horizontal, 15)
            .padding(.vertical, 11)
            .background(Trek.surface, in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous).strokeBorder(Trek.border, lineWidth: 0.5))
        }
    }
}

/// A folded run of thinking and tool calls; tap to open it. Open, it shows its newest calls
/// and how many came before, as the Mac's live group does: a turn that runs for hours makes
/// thousands, and laying them all out at once stalls SwiftUI (and in the end exhausts it).
struct ToolGroupView: View {
    var items: [TItem]
    var expanded: Bool
    var toggle: () -> Void
    @State private var shown = Self.shownAtFirst

    /// The calls an open group shows at first, and how many more each "Show earlier" adds.
    static let shownAtFirst = 40
    static let shownMore = 200

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button {
                withAnimation(.snappy(duration: 0.22)) { toggle() }
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .rotationEffect(.degrees(expanded ? 90 : 0))
                        .frame(width: 14)
                    if running {
                        Text(summary).shimmering()
                    } else if failedCount > 0 {
                        // One run of text, so a summary that wraps carries its failures along.
                        Text("\(summary) \(Text("· \(failedCount) failed").foregroundStyle(Trek.failed))")
                    } else {
                        Text(summary)
                    }
                    Spacer(minLength: 0)
                }
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if expanded {
                let hidden = max(0, items.count - shown)
                VStack(alignment: .leading, spacing: 2) {
                    if hidden > 0 {
                        Button {
                            shown += Self.shownMore
                        } label: {
                            Text(hidden > Self.shownMore
                                 ? "Show \(Self.shownMore) earlier · \(hidden) in all"
                                 : "Show \(hidden) earlier")
                                .font(.ui(.footnote).weight(.medium))
                                .foregroundStyle(Trek.link)
                                .padding(.leading, 19)
                                .padding(.vertical, 5)
                        }
                        .buttonStyle(.plain)
                    }
                    ForEach(items.suffix(shown)) { item in
                        ToolRow(item: item)
                    }
                }
                .padding(.leading, 6)
                .padding(.top, 8)
                .overlay(alignment: .leading) {
                    Rectangle().fill(Trek.border).frame(width: 1).padding(.vertical, 6).padding(.leading, 6)
                }
                .transition(.opacity.combined(with: .move(edge: .top)))
            }
        }
    }

    private var running: Bool {
        items.contains { if case .tool(let c) = $0.body { c.status == .running } else { false } }
    }

    private var failedCount: Int {
        items.filter { if case .tool(let c) = $0.body { c.mark == .failed } else { false } }.count
    }

    var summary: String {
        var thought = 0, commands = 0, reads = 0, edits = 0, searches = 0, web = 0, agents = 0, other = 0
        var files = Set<String>()
        for item in items {
            switch item.body {
            case .reasoning: thought += 1
            case .tool(let c):
                switch c.tool {
                case .command: commands += 1
                case .read: reads += 1
                case .edit: edits += 1; files.insert(c.detail)
                case .search: searches += 1
                case .web: web += 1
                case .agent: agents += 1
                case .other: other += 1
                }
            default: break
            }
        }
        func n(_ count: Int, _ one: String, _ many: String) -> String { count == 1 ? one : many.replacingOccurrences(of: "#", with: "\(count)") }
        var parts: [String] = []
        if thought > 0 { parts.append(n(thought, "Thought once", "Thought # times")) }
        if commands > 0 { parts.append(n(commands, "ran 1 command", "ran # commands")) }
        if reads > 0 { parts.append(n(reads, "read 1 file", "read # files")) }
        if edits > 0 { parts.append(n(files.count, "edited 1 file", "edited # files")) }
        if searches > 0 { parts.append(n(searches, "searched once", "searched # times")) }
        if web > 0 { parts.append(n(web, "browsed once", "browsed # times")) }
        if agents > 0 { parts.append(n(agents, "ran 1 sub-agent", "ran # sub-agents")) }
        if other > 0 { parts.append(n(other, "used 1 tool", "used # tools")) }
        guard var s = parts.first else { return "Worked" }
        s = s.prefix(1).uppercased() + s.dropFirst()
        return ([s] + parts.dropFirst()).joined(separator: " · ")
    }
}

/// One step inside a group: a verb, then what it acted on (a file chip for files). Tap to see output.
struct ToolRow: View {
    var item: TItem
    @State private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button {
                if hasMore { withAnimation(.snappy(duration: 0.2)) { open.toggle() } }
            } label: {
                HStack(alignment: .center, spacing: 9) {
                    Rectangle().fill(Trek.border).frame(width: 10, height: 1)
                    icon
                        .font(.system(size: 13, weight: .medium))
                        .frame(width: 22, height: 22)
                        .foregroundStyle(tint)
                    content
                    Spacer(minLength: 0)
                    statusMark
                }
                .padding(.vertical, 5)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if open {
                detailView
                    .padding(.leading, 41)
                    .transition(.opacity)
            }
            // A finished `watch_video` call has the video and its frames under it, as on the Mac.
            if let watch = item.extras.watch, let threadID, case .tool(let c) = item.body, c.status == .done {
                WatchedVideoView(watch: watch, threadID: threadID)
                    .padding(.leading, 41)
                    .padding(.bottom, 4)
            }
        }
    }

    @Environment(\.liveThreadID) private var threadID

    private var hasMore: Bool {
        switch item.body {
        case .reasoning(let t): !t.isEmpty
        case .tool(let c): !c.output.isEmpty || c.detail.count > 38
        default: false
        }
    }

    private var tint: Color {
        if case .tool(let c) = item.body {
            switch c.mark {
            case .failed, .denied: return Trek.failed
            case .running: return Trek.working
            case .done, .interrupted: return Trek.muted
            }
        }
        return Trek.muted
    }

    @ViewBuilder
    private var icon: some View {
        switch item.body {
        case .reasoning: Image(symbol: TrekSymbol.thought)
        case .tool(let c): Image(symbol: Self.symbol(c.tool))
        default: Image(systemName: "circle")
        }
    }

    /// How the call went, at the row's end, as the Mac marks it: a spinner while it runs, a tick
    /// once done, a red cross when it failed or was denied, a grey one when it was cut off.
    @ViewBuilder
    private var statusMark: some View {
        if case .tool(let c) = item.body {
            Group {
                switch c.mark {
                case .running: ProgressView().controlSize(.mini).tint(Trek.working)
                case .done: Image(systemName: "checkmark").foregroundStyle(Trek.muted.opacity(0.7))
                case .failed, .denied: Image(symbol: TrekSymbol.failed, label: c.mark.rawValue).foregroundStyle(Trek.failed)
                case .interrupted: Image(symbol: TrekSymbol.failed, label: c.mark.rawValue).foregroundStyle(Trek.muted)
                }
            }
            .font(.system(size: 11, weight: .semibold))
            .frame(width: 18, height: 18)
            .accessibilityLabel(c.mark.rawValue)
        }
    }

    static func symbol(_ kind: ToolKind) -> String {
        switch kind {
        case .command: TrekSymbol.command
        case .read: TrekSymbol.read
        case .edit: TrekSymbol.edit
        case .search: TrekSymbol.search
        case .web: TrekSymbol.web
        case .agent: TrekSymbol.subAgents
        case .other: TrekSymbol.tool
        }
    }

    @ViewBuilder
    private var content: some View {
        switch item.body {
        case .reasoning:
            Text("Thought process").font(.ui(.subheadline)).foregroundStyle(Trek.muted)
        case .tool(let c):
            HStack(spacing: 8) {
                Text(verb(c)).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                if (c.tool == .read || c.tool == .edit), !c.detail.contains(" ") {
                    FileChip(path: c.detail, added: c.added, removed: c.removed)
                } else {
                    Text(c.detail)
                        .font(.code(.subheadline))
                        .foregroundStyle(Trek.foreground.opacity(0.85))
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
        default:
            EmptyView()
        }
    }

    private func verb(_ c: ToolCall) -> String {
        switch c.tool {
        case .command: "Run"
        case .read: "Read"
        case .edit: c.title.hasPrefix("Wr") ? "Write" : "Edit"
        case .search: "Search"
        case .web: "Fetch"
        case .agent: "Agent"
        case .other: c.title.isEmpty ? "Tool" : c.title
        }
    }

    @ViewBuilder
    private var detailView: some View {
        switch item.body {
        case .reasoning(let text):
            // Markdown, as the Mac draws a thought: lists, code and emphasis as written.
            MarkdownText(text: text, size: 15)
                .equatable()
                .foregroundStyle(Trek.muted)
                .textSelection(.enabled)
        case .tool(let c):
            VStack(alignment: .leading, spacing: 6) {
                if c.detail.count > 38 || c.tool == .command {
                    Text(c.detail).font(.code(.caption)).foregroundStyle(Trek.foreground)
                }
                if !c.output.isEmpty {
                    SidewaysScroll {
                        Text(c.output)
                            .font(.code(size: 11.5, relativeTo: .caption))
                            .foregroundStyle(c.mark == .failed ? Trek.failed : Trek.muted)
                            .padding(10)
                    }
                    .background(Trek.surface, in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous).strokeBorder(Trek.border, lineWidth: 0.5))
                    ToolOutputRest(call: c, threadID: threadID)
                }
            }
        default:
            EmptyView()
        }
    }
}

/// Under output that is only its end: how much of it that is, and the rest when it's asked for.
private struct ToolOutputRest: View {
    var call: ToolCall
    var threadID: String?
    @Environment(AppModel.self) private var model
    @State private var asking = false
    @State private var whole: ToolOutput?
    @State private var showing = false
    @State private var why: String?

    var body: some View {
        // A thread run on this phone keeps its output whole.
        if let threadID, let link = model.link(for: threadID), !link.isPhone,
           let note = call.outputNote(served: link.serves(.toolOutput), on: link.name) {
            HStack(spacing: 8) {
                Text(why.map { "\(note) \($0)" } ?? note).foregroundStyle(Trek.muted)
                if asking {
                    ProgressView().controlSize(.mini)
                } else if call.hasMoreOutput(served: link.serves(.toolOutput)) {
                    Button { ask(threadID) } label: {
                        Text("Show all")
                            .font(.ui(.footnote).weight(.semibold))
                            .foregroundStyle(Trek.link)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .layoutPriority(1)
                }
            }
            .font(.ui(.footnote))
            .sheet(isPresented: $showing) {
                if let whole { LongTextSheet(title: "Output", text: whole.output, note: whole.note) }
            }
        }
    }

    private func ask(_ threadID: String) {
        if whole != nil { return showing = true }
        asking = true
        why = nil
        Task {
            switch await model.toolOutput(threadID, call: call.callId) {
            case .success(let out):
                whole = out
                showing = true
            case .failure(let e): why = e.text
            }
            asking = false
        }
    }
}

/// An answered request, folded into the transcript: "Allowed · rm -rf target/".
struct ResolvedRequestRow: View {
    var item: TItem

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(symbol: symbol).foregroundStyle(color)
            RichText(markdown: text, size: 15, style: .subheadline).lineLimit(2)
        }
        .font(.ui(.subheadline))
        .foregroundStyle(Trek.muted)
    }

    private var symbol: String {
        switch item.body {
        case .approval(let a): a.state == .denied ? TrekSymbol.failed : TrekSymbol.done
        case .question: TrekSymbol.question
        case .plan(let p): p.state == .rejected ? TrekSymbol.undo : TrekSymbol.plan
        default: "circle"
        }
    }

    private var color: Color {
        switch item.body {
        case .approval(let a): a.state == .denied ? Trek.failed : Trek.done
        case .question: Trek.muted
        case .plan: Trek.plan
        default: Trek.muted
        }
    }

    /// Markdown: the approved command in a code chip.
    private var text: String {
        switch item.body {
        case .approval(let a):
            let verb = switch a.state {
            case .allowed: "Allowed"
            case .allowedForSession: a.allowedFor
            case .denied: "Denied"
            default: "Settled by the agent"
            }
            return "\(verb) · `\(a.detail.replacingOccurrences(of: "`", with: "'"))`"
        case .question(let q):
            // A secret answer stays masked in the transcript too.
            let secret = Set(q.questions.filter(\.secret).map(\.question))
            let answers = (q.answers ?? []).map { secret.contains($0.question) ? "••••••" : $0.answer }.joined(separator: ", ")
            return answers.isEmpty ? "Question settled" : "Answered: \(answers)"
        case .plan(let p):
            return p.state == .approved ? "Plan approved" : p.state == .rejected ? "Sent the plan back" : "Plan settled"
        default:
            return ""
        }
    }
}

/// Under the transcript while the agent is busy, as the Mac's working bar: the hiker walking its
/// dotted trail, then the agent's logo, a trail word ("Breaking trail…") that changes every few
/// seconds, how long the turn has run, and what it's doing now.
struct WorkingLine: View {
    var threadID: String
    var agentKey: String
    var since: Int64?
    var activity: String?
    /// The model at work ("Opus 5.5"), named beside the agent's logo.
    var model: String? = nil
    /// Sub-agents at work, of how many it has.
    var subAgents: (running: Int, total: Int) = (0, 0)
    @MotionAllowed private var motion

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            TrailView(id: threadID, still: !motion)
            if model != nil || subAgents.total > 0 {
                // Who's at it: the model, and the sub-agents out of how many.
                HStack(spacing: 6) {
                    if let model {
                        AgentGlyph(key: agentKey, size: 13)
                        Text(model).foregroundStyle(Trek.foreground.opacity(0.8))
                    }
                    if subAgents.total > 0 {
                        if model != nil { Text("·").foregroundStyle(Trek.muted.opacity(0.6)) }
                        Image(symbol: TrekSymbol.subAgents).font(.system(size: 10, weight: .semibold))
                        Text("\(subAgents.running)/\(subAgents.total) sub-agents").monospacedDigit()
                    }
                }
                .font(.ui(.footnote).weight(.medium))
                .foregroundStyle(Trek.muted)
                .lineLimit(1)
            }
            TimelineView(.periodic(from: .now, by: 1)) { ctx in
                HStack(spacing: 7) {
                    AgentGlyph(key: agentKey, size: 15)
                    Text(TrailWord.line(threadID, since: since, now: ctx.date))
                        .foregroundStyle(Trek.foreground.opacity(0.88))
                        .shimmering()
                        .lineLimit(1)
                        .fixedSize()
                        // The new word in place at once: cross-faded, the old one (often longer)
                        // lay over the clock beside it while it went.
                        .id(TrailWord.line(threadID, since: since, now: ctx.date))
                        .transition(.identity)
                    if let since {
                        Text(When.duration(Int(ctx.date.timeIntervalSince1970 - Double(since) / 1000)))
                            .monospacedDigit()
                            .foregroundStyle(Trek.muted)
                            .fixedSize()
                    }
                    if let activity, !activity.isEmpty {
                        Text("·").foregroundStyle(Trek.muted.opacity(0.6))
                        RichText(markdown: activity, size: 15, style: .subheadline, autoPaths: true)
                            .foregroundStyle(Trek.muted)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                }
                .font(.ui(.subheadline))
            }
        }
        .accessibilityElement(children: .combine)
    }
}

extension View {
    /// A sweep of the page's ink across work under way: motion says it's live, not a hue.
    func shimmering() -> some View { modifier(Shimmer()) }
}

/// A sweep across work under way (the shimmer, a chart's skeleton), placed by the clock.
///
/// Not a repeating animation: a `repeatForever` begun with `withAnimation` goes with whatever
/// else changes in that update, and loops it too. A thread's toolbar buttons took it: their
/// labels slid down their glass every 1.6 s, over and over, for as long as the screen stayed. A
/// clock has no transaction to lend.
nonisolated enum Sweep {
    /// One pass, in seconds.
    static let period: TimeInterval = 1.6

    /// How far through its pass a sweep begun at `start` is at `date`: 0 as a pass begins, rising
    /// evenly to 1, then from 0 again.
    static func progress(at date: Date, since start: Date, period: TimeInterval = period) -> CGFloat {
        let t = max(0, date.timeIntervalSince(start))
        return CGFloat(t.truncatingRemainder(dividingBy: period) / period)
    }
}

private struct Shimmer: ViewModifier {
    /// When the sweep began: it starts from the left as the text comes in.
    @State private var start = Date.now
    @MotionAllowed private var motion

    func body(content: Content) -> some View {
        content
            .overlay {
                if motion {
                    TimelineView(.animation) { ctx in
                        GeometryReader { geo in
                            LinearGradient(colors: [.clear, Trek.foreground.opacity(0.9), .clear],
                                           startPoint: .leading, endPoint: .trailing)
                                .frame(width: geo.size.width * 0.6)
                                .offset(x: (Sweep.progress(at: ctx.date, since: start) * 2 - 1) * geo.size.width * 1.6)
                        }
                    }
                    .mask(content)
                    .allowsHitTesting(false)
                }
            }
            // From the start again each time motion comes back on.
            .onChange(of: motion) { _, on in
                if on { start = .now }
            }
    }
}
