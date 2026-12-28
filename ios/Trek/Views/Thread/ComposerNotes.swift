import SwiftUI

/// Over the composer, as the Mac's: this thread's turn was cut off when Trek closed, how its agent
/// comes back, and Resume. Words and buttons as the Mac's own bar has them (`interrupted_bar`).
struct CutShortBar: View {
    var thread: ThreadSummary
    var cut: CutShort
    @Environment(AppModel.self) private var model

    private var tint: Color {
        switch cut.state {
        case .failed: Trek.failed
        case .resuming: Trek.muted
        case .offered: Trek.needsYou
        }
    }

    var title: String {
        switch cut.state {
        case .resuming: "Resuming…"
        case .failed: "Couldn't resume"
        case .offered: cut.waiting ? "Waiting for you when Trek closed" : "Interrupted"
        }
    }

    var detail: String {
        switch cut.state {
        case .resuming: cut.how
        case .failed: cut.why ?? cut.how
        case .offered: cut.waiting ? (cut.asked ?? "Its question went with Trek. Ask again to bring it back.") : cut.how
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if cut.state == .resuming {
                    RingSpinner(size: 13)
                } else {
                    Image(symbol: TrekSymbol.interrupted)
                        .foregroundStyle(tint)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.foreground)
                    Text(detail).font(.ui(.footnote)).foregroundStyle(Trek.muted).lineLimit(3)
                }
                Spacer(minLength: 0)
            }
            .accessibilityElement(children: .combine)
            if cut.state != .resuming {
                HStack(spacing: 8) {
                    action(cut.state == .failed ? "Retry" : cut.waiting ? "Ask again" : "Resume", strong: true) {
                        model.resumeCutShort(thread.id)
                    }
                    action("Dismiss", strong: false) { model.dismissCutShort(thread.id) }
                    Spacer(minLength: 0)
                }
            }
        }
        .padding(12)
        .glassPanel(rim: cut.state == .resuming ? nil : tint.opacity(0.4))
    }

    private func action(_ title: String, strong: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.ui(.footnote).weight(strong ? .semibold : .medium))
                .foregroundStyle(strong ? CardInk.onButton : Trek.foreground)
                .padding(.horizontal, 12)
                .frame(minHeight: 32)
                .background(strong ? CardInk.button : Trek.foreground.opacity(0.06), in: Capsule())
                .fixedSize()
        }
        .buttonStyle(CardPress())
    }
}

/// Over the composer while the thread is paused at its agent's usage limit, as the Mac's limit
/// bar (`composer.rs`): what happened, when the limit resets, and what to do about it — resume
/// by itself at the reset (or not), try again now, snooze the thread until then, or switch to
/// another agent or model.
struct LimitBar: View {
    var thread: ThreadSummary
    var pause: LimitPause
    /// Opens the model picker (Switch agent…).
    var switchAgent: () -> Void
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(symbol: TrekSymbol.usage)
                    .foregroundStyle(Trek.caution)
                VStack(alignment: .leading, spacing: 2) {
                    Text(Self.title(pause))
                        .font(.ui(.subheadline).weight(.semibold))
                        .foregroundStyle(Trek.foreground)
                    TimelineView(.periodic(from: .now, by: 30)) { ctx in
                        Text(onPhone ? Self.phoneDetail(pause, account: account, now: ctx.date) : Self.detail(pause, now: ctx.date))
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.muted)
                    }
                }
                Spacer(minLength: 0)
            }
            if onPhone {
                phoneActions
            } else if model.serves(.limitActions, on: thread.id) {
                // In the card's width: the long words where they fit, the Mac's short ones where not.
                ViewThatFits(in: .horizontal) {
                    actions(compact: false)
                    actions(compact: true)
                    // With another account offered too: that on a row of its own.
                    if let other {
                        VStack(alignment: .leading, spacing: 8) {
                            action("Continue on \(other.label)", strong: true) { model.continueOnAccount(thread.id, other) }
                            actions(compact: true, offering: false)
                        }
                    }
                }
            }
        }
        .padding(12)
        .glassPanel()
        .accessibilityElement(children: .contain)
    }

    /// A thread this phone runs itself: nothing here can wait for the reset and send by itself, so
    /// the ways on are the ones that work now.
    private var onPhone: Bool { model.link(for: thread.id)?.isPhone == true }
    /// Whose limit it is, where there are several accounts.
    private var account: String? { model.link(for: thread.id)?.agents.first { $0.key == thread.agent.key }?.account }

    private var phoneActions: some View {
        let chatGPT = PhoneAgents.isChatGPT(thread.agent.key)
        let page = chatGPT ? ChatGPTEndpoints.usage : PhoneCatalog.provider(agent: thread.agent.key).flatMap { PhoneUsage.page($0.id) }
        return WordFlow(spacing: 8, lineSpacing: 8) {
            // What OpenAI asks to be first at its plan's limit.
            if chatGPT, let page {
                Link(destination: page) { label("Manage usage", strong: true) }.buttonStyle(CardPress())
            }
            if let other {
                action("Continue on \(other.label)", strong: !chatGPT) { model.continueOnAccount(thread.id, other) }
                    .accessibilityHint("Goes on in this thread, on that account from now")
            }
            action("Try again", strong: !chatGPT && other == nil) { model.threadAction(thread.id, .tryAgain) }
            action("Switch…", strong: false, action: switchAgent)
            if !chatGPT, let page {
                Link(destination: page) { label("See usage", strong: false) }.buttonStyle(CardPress())
            }
        }
    }

    /// "Work · Resets 4:30 PM (in 2h 14m)".
    static func phoneDetail(_ pause: LimitPause, account: String?, now: Date) -> String {
        let past = pause.resetsAt.map { Double($0) / 1000 <= now.timeIntervalSince1970 } ?? false
        return [account, past ? "It should be ready again" : detail(pause, now: now)].compactMap { $0 }.joined(separator: " · ")
    }

    /// Another account of the agent with room, where the Mac offers it: the quickest way on, and
    /// the bar says less of the rest then (as the Mac's).
    private var other: OtherAccount? {
        model.serves(.continueOnAccount, on: thread.id) ? pause.otherAccount : nil
    }

    private func actions(compact: Bool, offering: Bool = true) -> some View {
        HStack(spacing: 8) {
            if offering, let other {
                action("Continue on \(other.label)", strong: true) { model.continueOnAccount(thread.id, other) }
                    .accessibilityHint("Goes on now in a new session there, from a recap of this thread")
            }
            if pause.resetsAt != nil {
                if pause.resume {
                    action("Cancel", strong: false) { model.threadAction(thread.id, .cancelResume) }
                } else {
                    action("Resume at reset", strong: other == nil) { model.threadAction(thread.id, .resumeAtReset, done: "Resumes at the reset") }
                }
            } else {
                action(pause.cleared == true ? "Resume" : "Try again", strong: true) { model.threadAction(thread.id, .tryAgain) }
            }
            if pause.resetsAt != nil, thread.snoozedUntil == nil, other == nil {
                action(compact ? "Snooze" : "Snooze until reset", strong: false) {
                    model.threadAction(thread.id, .snoozeUntilReset, done: "Snoozed until the reset")
                }
            }
            action(compact || other != nil ? "Switch…" : "Switch agent…", strong: false, action: switchAgent)
            Spacer(minLength: 0)
        }
    }

    private func action(_ title: String, strong: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.ui(.footnote).weight(strong ? .semibold : .medium))
                .foregroundStyle(strong ? CardInk.onButton : Trek.foreground)
                .padding(.horizontal, 12)
                .frame(minHeight: 32)
                .background(strong ? CardInk.button : Trek.foreground.opacity(0.06), in: Capsule())
                .fixedSize()
        }
        .buttonStyle(CardPress())
    }

    static func title(_ pause: LimitPause) -> String {
        if pause.cleared == true { return "Usage limit reset" }
        return pause.wrapped ? "Wrapped up before the limit" : "Usage limit reached"
    }

    private func label(_ title: String, strong: Bool) -> some View {
        Text(title)
            .font(.ui(.footnote).weight(strong ? .semibold : .medium))
            .foregroundStyle(strong ? CardInk.onButton : Trek.foreground)
            .padding(.horizontal, 12)
            .frame(minHeight: 32)
            .background(strong ? CardInk.button : Trek.foreground.opacity(0.06), in: Capsule())
    }

    /// "Resumes at 4:30 PM (in 2h 14m)", "Resets 4:30 PM (in 2h 14m)", "Reset time unknown".
    static func detail(_ pause: LimitPause, now: Date) -> String {
        guard let at = pause.resetsAt else { return pause.cleared == true ? "Ready to go on" : "Reset time unknown" }
        let left = max(0, Int(Double(at) / 1000 - now.timeIntervalSince1970))
        let clock = When.clock(at)
        let when = left > 0 ? "\(clock) (in \(When.duration(left)))" : clock
        return pause.resume ? "Resumes at \(when)" : "Resets \(when)"
    }
}

/// Over the composer while the network has the thread waiting, as the Mac's offline bar: when it
/// tries again, try now, or stop.
struct OfflineBar: View {
    var thread: ThreadSummary
    var wait: OfflineWait
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "wifi.slash")
                    .foregroundStyle(Trek.caution)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Offline")
                        .font(.ui(.subheadline).weight(.semibold))
                        .foregroundStyle(Trek.foreground)
                    TimelineView(.periodic(from: .now, by: 1)) { ctx in
                        Text(Self.detail(wait, now: ctx.date))
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.muted)
                    }
                }
                Spacer(minLength: 0)
            }
            if model.serves(.limitActions, on: thread.id) {
                HStack(spacing: 8) {
                    action("Try now", strong: true) { model.threadAction(thread.id, .tryAgain) }
                    // A Stop, as the composer's: it still stops the turn if a try has just started.
                    action("Stop", strong: false) { model.interrupt(thread.id) }
                    Spacer(minLength: 0)
                }
            }
        }
        .padding(12)
        .glassPanel()
        .accessibilityElement(children: .contain)
    }

    private func action(_ title: String, strong: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.ui(.footnote).weight(strong ? .semibold : .medium))
                .foregroundStyle(strong ? CardInk.onButton : Trek.foreground)
                .padding(.horizontal, 12)
                .frame(minHeight: 32)
                .background(strong ? CardInk.button : Trek.foreground.opacity(0.06), in: Capsule())
                .fixedSize()
        }
        .buttonStyle(CardPress())
    }

    /// "Trying again in 2 min", in the Mac's words.
    static func detail(_ wait: OfflineWait, now: Date) -> String {
        guard let at = wait.retriesAt else { return "Trying again now" }
        let left = Int((Double(at) / 1000 - now.timeIntervalSince1970).rounded(.up))
        if left <= 0 { return "Trying again now" }
        return left < 60 ? "Trying again in \(left) s" : "Trying again in \((left + 59) / 60) min"
    }
}

/// Under the chips, as the Mac's composer status strip says it: another thread edits this folder.
struct FolderSharedLine: View {
    var body: some View {
        HStack(spacing: 6) {
            Image(symbol: TrekSymbol.warning)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(Trek.caution)
            Text("Another thread is also editing this folder")
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .font(.ui(.caption))
        .foregroundStyle(Trek.muted)
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .glassPill(pressed: false)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}
