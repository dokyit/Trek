import Foundation

// What the voice commands that read a thread say and send (Intents.swift holds the intents):
// answer the agent's question, what did my agent do, read me the plan, stop a thread, and what's
// running. Each uses only what the machines already answer: a thread's transcript (`subscribe`,
// read once and let go), `answer` and `interrupt`. As in Voice.swift, nothing waits past its
// patience, and nothing spoken names a product of the phone's maker.

extension Voice {
    // MARK: Reading a thread

    /// How many of a thread's last items are read for its last turn (every pending request comes
    /// along whatever the count).
    static let recapItems = 80

    /// The thread's last items, with every request still pending, as its machine has them now. The
    /// machine is told to stop sending the thread's events afterwards, unless the app has it open.
    func transcript(of id: String) async throws -> [TItem] {
        guard let link = model.link(for: id) else {
            throw VoiceError("Trek isn't connected to that thread's computer any more.")
        }
        if link.connection != .connected {
            throw VoiceError(Self.excuse(missed: [link.name], refused: []) ?? Voice.lost)
        }
        let got = await call(.subscribe(threadId: id, afterSeq: nil, limit: Self.recapItems)) { reply -> [TItem]? in
            if case .transcript(_, _, _, _, let items, _) = reply { items } else { nil }
        }
        // Read once: the machine needn't keep sending it, unless a screen of the app reads it too.
        if model.holders(of: id).isEmpty, model.existingStore(id)?.subscribed != true {
            link.backend.send(.unsubscribe(threadId: link.bare(id)), id: nil)
        }
        return try got.get()
    }

    /// The request of this kind still waiting in a transcript: the newest, as the thread shows it.
    static func pendingQuestion(_ items: [TItem]) -> QuestionRequest? {
        for item in items.reversed() {
            if case .question(let q) = item.body, q.state == .pending { return q }
        }
        return nil
    }

    static func pendingPlan(_ items: [TItem]) -> PlanRequest? {
        for item in items.reversed() {
            if case .plan(let p) = item.body, p.state == .pending { return p }
        }
        return nil
    }

    /// Where a thread's request is answered: its own thread, or its sub-agent's.
    static func asker(_ t: ThreadSummary) -> String { t.needsThread ?? t.id }

    // MARK: Answer the agent

    /// Threads asking a question, newest first.
    static func questions(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        waiting(threads).filter { $0.needs?.kind == .question && $0.secret == nil }
    }

    /// The threads asking, or why there's none.
    func questions() async throws -> [ThreadSummary] {
        let r = try await reached()
        let found = Self.questions(model.threads)
        if found.isEmpty { throw VoiceError(Self.nothingOf("No agent is asking you anything.", model.threads, excuse: r.excuse)) }
        return found
    }

    /// The question a thread asks, as its machine has it now.
    func question(in t: ThreadSummary) async throws -> QuestionRequest {
        if let secret = t.secret ?? t.needsThread.flatMap({ model.thread($0)?.secret }) {
            throw VoiceError("“\(t.title)” needs \(secret.name). Open Trek to enter it rather than say it.")
        }
        let items = try await transcript(of: Self.asker(t))
        guard let q = Self.pendingQuestion(items), !q.questions.isEmpty else {
            throw VoiceError("“\(t.title)” isn't asking anything now.")
        }
        // Said aloud, a password or key would be heard by anyone near.
        if q.questions.contains(where: \.secret) {
            throw VoiceError("“\(t.title)” asks for something secret. Open Trek to type it rather than say it.")
        }
        return q
    }

    /// One question read out, with its options: the first says who asks.
    static func questionWords(_ t: ThreadSummary, _ q: QuestionRequest, index: Int) -> String {
        let question = q.questions[index]
        var s = ""
        if index == 0 {
            s = q.questions.count == 1 ? "\(t.agent.name) in “\(t.title)” asks: "
                : "\(t.agent.name) in “\(t.title)” has \(q.questions.count) questions. First: "
        } else {
            s = index == q.questions.count - 1 ? "Last: " : "Next: "
        }
        s += sentence(spoken(question.question))
        let labels = question.options.map(\.label)
        if !labels.isEmpty {
            s += question.multi ? " Pick any of: " : " Options: "
            s += sentence(list(labels, or: !question.multi))
        }
        return s
    }

    /// What was said, as the card would send it: an option's own label when one was named (by
    /// name, or "the second", "option 2"), every one named for a question that takes several;
    /// otherwise the words themselves, as the card's own answer field takes them.
    static func choose(_ said: String, for question: Question) -> String {
        let words = said.trimmingCharacters(in: .whitespacesAndNewlines)
        let labels = question.options.map(\.label)
        guard !labels.isEmpty else { return words }
        func fold(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }
        let q = fold(words)
        if let exact = labels.first(where: { fold($0) == q }) { return exact }
        let ordinals = ["first", "second", "third", "fourth", "fifth", "sixth"]
        let tokens = words.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
        if tokens.count <= 3 {
            for (i, word) in ordinals.enumerated() where i < labels.count && tokens.contains(word) { return labels[i] }
            if let n = tokens.compactMap(Int.init).first, (1...labels.count).contains(n),
               tokens.contains(where: { ["option", "number", "choice"].contains($0) }) || tokens.count == 1 {
                return labels[n - 1]
            }
        }
        let named = labels.filter { !fold($0).isEmpty && q.contains(fold($0)) }
        if question.multi, !named.isEmpty { return named.joined(separator: ", ") }
        if named.count == 1, q.count <= fold(named[0]).count + 16 { return named[0] }
        return words
    }

    /// The answers said back before they go.
    static func answersWords(_ q: QuestionRequest, _ answers: [QuestionAnswer]) -> String {
        if answers.count == 1 { return "Answer “\(answers[0].answer)”?" }
        return "Send these answers? " + answers.enumerated().map { i, a in "\(i + 1): \(a.answer)." }.joined(separator: " ")
    }

    /// Sends the answers to the question that was read out.
    func answer(_ t: ThreadSummary, question: QuestionRequest, with answers: [QuestionAnswer]) async throws -> String {
        let id = Self.asker(t)
        if let failed = await send(.answer(threadId: id, requestId: question.requestId, response: .questions(answers))) {
            throw VoiceError(failed)
        }
        return "Sent. \(t.agent.name) carries on."
    }

    // MARK: Read me the plan

    /// Threads waiting on a plan's approval, newest first.
    static func plans(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        waiting(threads).filter { $0.needs?.kind == .plan }
    }

    func plans() async throws -> [ThreadSummary] {
        let r = try await reached()
        let found = Self.plans(model.threads)
        if found.isEmpty { throw VoiceError(Self.nothingOf("No plan is waiting for you.", model.threads, excuse: r.excuse)) }
        return found
    }

    func plan(in t: ThreadSummary) async throws -> PlanRequest {
        let items = try await transcript(of: Self.asker(t))
        guard let p = Self.pendingPlan(items) else { throw VoiceError("“\(t.title)” isn't waiting on a plan now.") }
        return p
    }

    /// How much of a plan is read out as it is; past it, its steps.
    static let longestPlan = 700

    /// A plan read out: all of it when it's short, its headings and steps when it's long, and when
    /// even those are long, their start, saying the rest is in the app.
    static func planWords(_ t: ThreadSummary, _ plan: PlanRequest) -> String {
        let intro = "\(t.agent.name)'s plan for “\(t.title)”: "
        let whole = spoken(plan.markdown)
        if whole.count <= longestPlan { return intro + whole }
        let steps = outline(plan.markdown)
        if !steps.isEmpty, steps.count <= longestPlan {
            return "\(t.agent.name)'s plan for “\(t.title)” is long. Its steps: " + steps
        }
        return intro + start(of: steps.isEmpty ? whole : steps, limit: longestPlan) + " That's the start of it: the rest is in Trek."
    }

    /// Approves the plan that was read out, or sends it back with what should change.
    func decide(_ t: ThreadSummary, plan: PlanRequest, approve: Bool, feedback: String?) async throws -> String {
        let note = feedback?.trimmingCharacters(in: .whitespacesAndNewlines)
        let response = AnswerResponse.plan(approve: approve, feedback: approve || note?.isEmpty != false ? nil : note)
        if let failed = await send(.answer(threadId: Self.asker(t), requestId: plan.requestId, response: response)) {
            throw VoiceError(failed)
        }
        return approve ? "Approved. \(t.agent.name) starts on it." : "Sent back. \(t.agent.name) keeps planning."
    }

    /// "No plan is waiting for you.", then what does wait, if anything.
    static func nothingOf(_ none: String, _ threads: [ThreadSummary], excuse: String?) -> String {
        var s = none
        if let other = waiting(threads).first { s += " " + about(other) }
        if let excuse { s += " " + excuse }
        return s
    }

    // MARK: What did my agent do

    /// The thread named, else the one "my agent" most likely means.
    func thread(_ id: String?) async throws -> (thread: ThreadSummary, reach: Reach) {
        let r = try await reached()
        if let id {
            guard let found = model.thread(id) else { throw VoiceError(r.excuse ?? "That thread isn't in Trek any more.") }
            return (found, r)
        }
        guard let found = Self.latest(model.threads) else {
            throw VoiceError(r.excuse ?? "There are no threads yet. Start one in Trek.")
        }
        return (found, r)
    }

    func recap(of id: String?) async throws -> (words: String, thread: ThreadSummary) {
        let (t, _) = try await thread(id)
        let items = try await transcript(of: t.id)
        return (Self.recapWords(t, items: items, place: place(t), now: Date()), t)
    }

    /// The items of the last turn: from the last message the user sent on.
    static func lastTurn(_ items: [TItem]) -> ArraySlice<TItem> {
        let start = items.lastIndex { if case .user(_, _, let aside) = $0.body { !aside } else { false } }
        return items[(start.map { $0 + 1 } ?? items.startIndex)...]
    }

    /// The last turn in a few sentences: what it did, what it said, and whether it waits on you.
    static func recapWords(_ t: ThreadSummary, items: [TItem], place: String = "", now: Date) -> String {
        let name = "“\(t.title)”\(place)"
        let turn = lastTurn(items)
        var tools: [ToolKind: Int] = [:]
        var said: String?
        var changes: TurnChanges?
        var failure: String?
        for item in turn {
            switch item.body {
            case .tool(let call) where call.subAgent == nil: tools[call.tool, default: 0] += 1
            case .tool: tools[.agent, default: 0] += 1
            case .assistant(let text, _) where !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty: said = text
            case .changes(let c): changes = c
            case .error(let text): failure = text
            default: break
            }
        }
        let did = doneWords(tools, changes: changes)
        guard did != nil || said != nil || failure != nil else {
            return t.runState == .working ? "\(name) has only just started." : "\(name) hasn't done anything yet."
        }
        var s: String
        if t.runState == .working {
            s = "\(name) is still on it"
            if let since = t.workingSince { s += ", for \(span(from: since, to: now))" }
            s += did.map { ". So far it \($0)." } ?? "."
        } else {
            s = "In its last turn, \(name)"
            if let did { s += " \(did)." } else if said != nil { s += " answered." }
            else if let failure { s += " stopped with an error: \(sentence(start(of: failure, limit: 160)))" }
            if !t.waitsOnYou { s += " That was \(ago(t.updatedAt, now: now))." }
        }
        if let said {
            let words = start(of: spoken(said), limit: 320)
            if !words.isEmpty { s += (t.runState == .working ? " Last it said: " : " It said: ") + words }
        }
        if let failure, said == nil, did != nil || t.runState == .working {
            s += " It stopped with an error: \(sentence(start(of: failure, limit: 160)))"
        }
        if t.waitsOnYou, t.needs != nil { s += " Now it's waiting on you. " + about(t) }
        else if t.pausedAtLimit, let needs = t.needs { s += " " + sentence(needs.text) }
        return s
    }

    /// "ran 3 commands, read 5 files and edited 2 files (40 lines added, 3 removed)".
    static func doneWords(_ tools: [ToolKind: Int], changes: TurnChanges?) -> String? {
        func n(_ count: Int, _ one: String, _ many: String) -> String { count == 1 ? "1 \(one)" : "\(count) \(many)" }
        var parts: [String] = []
        if let c = tools[.command], c > 0 { parts.append("ran " + n(c, "command", "commands")) }
        if let c = tools[.read], c > 0 { parts.append("read " + n(c, "file", "files")) }
        if let c = tools[.search], c > 0 { parts.append(c == 1 ? "searched once" : "searched \(c) times") }
        if let c = tools[.web], c > 0 { parts.append(c == 1 ? "looked something up on the web" : "looked \(c) things up on the web") }
        if let c = tools[.agent], c > 0 { parts.append("started " + n(c, "sub-agent", "sub-agents")) }
        if let changes, !changes.files.isEmpty {
            parts.append("changed " + n(changes.files.count, "file", "files")
                         + " (\(lines(changes.added)) added, \(changes.removed) removed)")
        } else if let c = tools[.edit], c > 0 {
            parts.append("made " + n(c, "edit", "edits"))
        }
        return parts.isEmpty ? nil : list(parts, or: false)
    }

    // MARK: Stop a thread

    /// Threads at work in a turn (stopping ends the turn), newest first. Sub-agents stop with theirs.
    static func running(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        threads.filter { $0.parentId == nil && $0.runState == .working }
            .sorted { ($0.workingSince ?? $0.updatedAt) > ($1.workingSince ?? $1.updatedAt) }
    }

    func running() async throws -> [ThreadSummary] {
        let r = try await reached()
        let found = Self.running(model.threads)
        if found.isEmpty {
            var s = "Nothing is running."
            if let excuse = r.excuse { s += " " + excuse }
            throw VoiceError(s)
        }
        return found
    }

    /// Said before it stops: which thread, how long it's been at it, and what it's doing.
    static func stopWords(_ t: ThreadSummary, place: String = "", now: Date) -> String {
        var s = "Stop “\(t.title)”\(place)?"
        if let since = t.workingSince { s += " It's been working for \(span(from: since, to: now))" } else { s += " It's working" }
        if let doing = t.step ?? t.activity, !doing.isEmpty { s += ": \(sentence(doing))" } else { s += "." }
        return s
    }

    /// Stops the thread's turn, once its machine has taken it.
    func stop(_ t: ThreadSummary) async throws -> String {
        guard let now = model.thread(t.id), now.runState == .working else {
            throw VoiceError("“\(t.title)” isn't running any more.")
        }
        if let failed = await send(.interrupt(threadId: t.id)) { throw VoiceError(failed) }
        return "Stopped “\(t.title)”."
    }

    // MARK: What's running

    func whatsRunning() async throws -> (words: String, threads: [ThreadSummary]) {
        let r = try await reached()
        let busy = model.threads.filter { $0.parentId == nil && $0.atWork }
            .sorted { ($0.workingSince ?? $0.updatedAt) > ($1.workingSince ?? $1.updatedAt) }
        // Every machine, in the order they're paired: the threads of each said together.
        let machines: [(name: String, threads: [ThreadSummary])] = model.links.compactMap { link in
            let mine = busy.filter { link.owns($0.id) }
            return mine.isEmpty ? nil : (link.isPhone ? "this \(ThisDevice.noun)" : link.name, mine)
        }
        var words = Self.runningWords(machines, now: Date(), project: { $0.project.map { " in \($0.name)" } ?? "" })
        if let excuse = r.excuse { words += " " + excuse }
        return (words, machines.flatMap(\.threads))
    }

    /// The threads at work, machine by machine (named only when there's more than one), five at
    /// most read out.
    static func runningWords(_ machines: [(name: String, threads: [ThreadSummary])], now: Date,
                             project: (ThreadSummary) -> String = { _ in "" }) -> String {
        let all = machines.flatMap(\.threads)
        guard !all.isEmpty else { return "Nothing is running." }
        let most = 5
        func one(_ t: ThreadSummary) -> String {
            var s = "“\(t.title)”\(project(t))"
            if t.runState != .working { return s + ", waiting on work it started" }
            if let since = t.workingSince { s += ", for \(span(from: since, to: now))" }
            if let doing = t.step ?? t.activity, !doing.isEmpty { s += ": \(doing.trimmingCharacters(in: .whitespacesAndNewlines))" }
            return s
        }
        var s = all.count == 1 ? "One thread is running" : "\(all.count) threads are running"
        var told = 0
        if machines.count == 1 {
            let read = all.prefix(most).map(one)
            told = read.count
            s += (all.count == 1 ? ": " : ". ") + read.map(sentence).joined(separator: " ")
        } else {
            s += "."
            for m in machines where told < most {
                let read = m.threads.prefix(most - told).map(one)
                told += read.count
                s += " On \(m.name): " + read.map(sentence).joined(separator: " ")
            }
        }
        if all.count > told { s += " And \(all.count - told) more." }
        return s
    }

    // MARK: Waiting for a reply

    /// Sends `message` and waits for what the machine answers, kept by `take` (nil: an answer of
    /// another kind, which is called lost). Never longer than `replyPatience`.
    func call<T>(_ message: ClientMessage, take: @escaping (ServerMessage) -> T?) async -> Result<T, VoiceError> {
        // The sharing question is the app's to ask, on screen: never raised behind a voice.
        let link = model.route(message)
        if let recipient = model.sharingRecipient(of: message, on: link), !model.sharingAllowed(recipient, on: link) {
            return .failure(VoiceError("Trek asks once before your words go to an agent. Open Trek and send a message there first."))
        }
        let wait = VoiceWait<T>()
        let patience = replyPatience, time = time
        // The answer is kept in `wait`, on this actor: only the moment it came crosses over.
        await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
            let finish = { (r: Result<T, VoiceError>) in
                guard wait.result == nil else { return }
                wait.result = r
                c.resume()
            }
            Task { @MainActor in
                await time.sleep(patience)
                finish(.failure(VoiceError(Voice.lost)))
            }
            model.request(message) { reply in
                if case .error(_, _, let text) = reply { finish(.failure(VoiceError(text))) }
                else if let kept = take(reply) { finish(.success(kept)) }
                else { finish(.failure(VoiceError(Voice.lost))) }
            }
        }
        return wait.result ?? .failure(VoiceError(Voice.lost))
    }

    // MARK: Words for the ear

    /// Markdown as it's heard: no code, marks, links' addresses or tables; a heading or list item
    /// is a sentence of its own.
    static func spoken(_ markdown: String) -> String {
        var out: [String] = []
        var inCode = false
        var prose = ""
        func flush() {
            let p = prose.trimmingCharacters(in: .whitespaces)
            if !p.isEmpty { out.append(p) }
            prose = ""
        }
        for raw in markdown.components(separatedBy: .newlines) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("```") || line.hasPrefix("~~~") { inCode.toggle(); flush(); continue }
            if inCode || line.hasPrefix("|") || line.allSatisfy({ "-*_= ".contains($0) }) && !line.isEmpty { continue }
            if line.isEmpty { flush(); continue }
            if let item = listItem(line) {
                flush()
                let text = inline(item)
                if !text.isEmpty { out.append(sentence(text)) }
            } else {
                prose += (prose.isEmpty ? "" : " ") + inline(line)
            }
        }
        flush()
        return out.map { $0.last.map { ".?!…:".contains($0) } ?? true ? $0 : $0 + "." }.joined(separator: " ")
    }

    /// The headings and steps of a plan, each a sentence: what's read of a long one.
    static func outline(_ markdown: String) -> String {
        var inCode = false
        var steps: [String] = []
        for raw in markdown.components(separatedBy: .newlines) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("```") || line.hasPrefix("~~~") { inCode.toggle(); continue }
            // Top-level items only: a step's own details are left for the app.
            guard !inCode, raw.prefix(while: { $0 == " " }).count < 2, let item = listItem(line) else { continue }
            let text = start(of: inline(item), limit: 140)
            if !text.isEmpty { steps.append(sentence(text)) }
        }
        return steps.joined(separator: " ")
    }

    /// A heading's or list item's text, without its mark; nil for any other line.
    private static func listItem(_ line: String) -> String? {
        for mark in ["#", "- [ ] ", "- [x] ", "- ", "* ", "+ ", "> "] where line.hasPrefix(mark) {
            return String(line.drop { "#".contains($0) }.dropFirst(mark == "#" ? 0 : mark.count))
                .trimmingCharacters(in: .whitespaces)
        }
        if let r = line.range(of: #"^\d{1,3}[.)]\s+"#, options: .regularExpression) { return String(line[r.upperBound...]) }
        return nil
    }

    /// A line without its inline marks: links by their words, code by its text, no emphasis.
    private static func inline(_ text: String) -> String {
        var s = text
        s = s.replacingOccurrences(of: #"!\[[^\]]*\]\([^)]*\)"#, with: "", options: .regularExpression)
        s = s.replacingOccurrences(of: #"\[([^\]]+)\]\([^)]*\)"#, with: "$1", options: .regularExpression)
        for mark in ["**", "__", "`", "~~"] { s = s.replacingOccurrences(of: mark, with: "") }
        s = s.replacingOccurrences(of: #"(?<![\w*])\*(?!\s)([^*]+)(?<!\s)\*(?![\w*])"#, with: "$1", options: .regularExpression)
        return s.replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression).trimmingCharacters(in: .whitespaces)
    }

    /// The first sentences of `text` within `limit` characters; a cut at a word when even the
    /// first is longer.
    static func start(of text: String, limit: Int) -> String {
        guard text.count > limit else { return text }
        let head = String(text.prefix(limit))
        if let end = head.range(of: #"[.!?…](?=\s)(?!.*[.!?…]\s)"#, options: [.regularExpression]), head.distance(from: head.startIndex, to: end.upperBound) > limit / 3 {
            return String(head[..<end.upperBound])
        }
        return clip(text, to: limit)
    }

    /// "a, b and c", or with "or".
    static func list(_ items: [String], or: Bool) -> String {
        switch items.count {
        case 0: return ""
        case 1: return items[0]
        default: return items.dropLast().joined(separator: ", ") + (or ? " or " : " and ") + items.last!
        }
    }
}

/// How a spoken request's wait ended: its answer, or its patience, whichever came first.
private final class VoiceWait<T> {
    var result: Result<T, VoiceError>?
}
