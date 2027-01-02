import SwiftUI

/// Plan usage as the Mac's Usage card shows it: the providers it shows (picked on the Mac, three
/// at most), each limit's window, how much of it is left and when it resets, and the resets
/// Codex granted, which can be spent here.
struct UsageView: View {
    @Environment(AppModel.self) private var model

    /// The machine to show, when the caller has one (a thread's own); else the picked one, else
    /// the first connected.
    var host: HostLink? = nil
    private var link: HostLink? { host ?? model.computer }
    private var providers: [ProviderUsage] { link?.usage?.providers ?? [] }
    /// Every limit with a bar here, the added accounts' too.
    private var shown: [UsageLimit] {
        providers.flatMap { p in p.limits + (link?.serves(.usageAccounts) == true ? (p.accounts ?? []).flatMap(\.limits) : []) }
    }
    private var asking: Bool { link?.usageLoading == true || link?.usage?.loading == true }

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                ForEach(providers) { ProviderCard(provider: $0, link: link) }
                if shown.contains(where: { $0.pace(now: RemoteCard.nowMs()) != nil }) {
                    Text("The mark on a bar is an even pace: where you'd be if you used that limit steadily.")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 6)
                }
                if let picked = link?.usage?.picked, !providers.isEmpty {
                    Text(picked ? "The providers you picked for the Usage card on your Mac. Change them there."
                                : "The providers on your Mac's Usage card, picked by Trek. Choose others there.")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 6)
                }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 24)
        }
        .overlay {
            if providers.isEmpty {
                if link?.usage == nil {
                    if let link, link.connection != .connected {
                        // Nothing is asked until it is: a spinner here would turn for ever.
                        // Its own width: the empty list under it is narrower than the words.
                        Text(link.waitingWords).foregroundStyle(Trek.muted)
                            .fixedSize()
                    } else if let link, !asking, let why = link.unanswered[.usage] {
                        // Asked, and no answer came: why, and Try again, not a spinner for ever.
                        ContentUnavailableView {
                            Label("No answer", systemImage: "wifi.exclamationmark")
                        } description: {
                            Text(why)
                        } actions: {
                            Button("Try again") { model.loadUsage(on: link) }
                                .buttonStyle(.content)
                        }
                    } else {
                        ProgressView("Asking your agents…").foregroundStyle(Trek.muted)
                    }
                } else if !asking {
                    ContentUnavailableView("No plan usage", symbol: TrekSymbol.usage,
                                           description: Text(link?.usage?.picked == true ? "No providers picked. Choose some on your Mac's Usage card."
                                                                                       : "None of the agents on your Mac reported a plan."))
                }
            }
        }
        .fadesUnderBottomBars()
        .background(PageGround())
        .navigationTitle("Usage")
        .navigationSubtitle(asking && !providers.isEmpty ? "Asking your agents…" : "")
        .bringsSidebarBack()
        .toolbar {
            if host == nil { ToolbarItem(placement: .topBarTrailing) { MachinePicker(computersOnly: true) }.plainInBar() }
            if asking {
                ToolbarItem(placement: .topBarTrailing) { ProgressView().controlSize(.small) }.plainInBar()
            }
        }
        .refreshable { await reload() }
        .task(id: link?.id) { model.loadUsage(on: link) }
        .asksAgainOnConnect(link) { if link?.usage == nil { model.loadUsage(quiet: true, on: link) } }
    }

    private func reload() async {
        model.loadUsage(on: link)
        for _ in 0..<40 where link?.usageLoading == true {
            try? await Task.sleep(for: .milliseconds(100))
        }
    }
}

/// Usage on its own, over the Threads list or a thread, with Done.
struct UsageSheet: View {
    @Environment(\.dismiss) private var dismiss
    /// The machine whose usage this is (a thread's); nil for the picked one.
    var host: HostLink? = nil

    var body: some View {
        NavigationStack {
            UsageView(host: host)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .topBarLeading) {
                        Button("Done", systemImage: "xmark") { dismiss() }
                    }
                    .plainInBar()
                }
        }
        // A sheet or a popover, over the sidebar and the page alike: no button for the sidebar in it.
        .environment(\.sidebar, nil)
        .presentationDetents([.medium, .large])
    }
}

/// Usage's toolbar button: a gauge whose needle and tint follow the limit closest to running out
/// (full ink from 80% used, red from 95%, as the Mac's Usage button).
struct UsageButton: View {
    @Environment(AppModel.self) private var model
    var action: () -> Void

    private var usage: Usage? { model.computer?.usage }
    private var peak: Double { usage?.peak ?? 0 }

    var body: some View {
        Button(action: action) {
            Label("Usage", symbol: TrekSymbol.usage)
                .foregroundStyle(peak >= 95 ? Trek.failed : peak >= 80 ? Trek.caution : Trek.foreground)
        }
        .accessibilityValue(usage.map { _ in "\(Int(max(0, 100 - peak).rounded())) percent left on the tightest limit" } ?? "")
    }
}

/// One agent's plan: its logo and name, the plan, then each limit as a bar, and its resets.
private struct ProviderCard: View {
    var provider: ProviderUsage
    var link: HostLink?
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            BesideOrOver(spacing: 10) {
                HStack(spacing: 10) {
                    AgentGlyph(provider.agent, size: 26)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(provider.agent.name).font(.ui(.headline))
                        if let plan = provider.plan {
                            Text(plan).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        }
                    }
                }
                if !typeSize.isAccessibilitySize { Spacer() }
                if let worst = provider.limits.map(\.percent).max() {
                    let left = Int(max(0, 100 - worst).rounded())
                    Text("\(left)% left")
                        .font(.ui(.title3).weight(.semibold).monospacedDigit())
                        .foregroundStyle(worst >= 90 ? Trek.failed : worst >= 70 ? Trek.caution : Trek.foreground)
                        .accessibilityLabel("\(left) percent left on the tightest limit")
                }
            }
            // With other accounts under it, whose limits these are.
            if let name = provider.account, !accounts.isEmpty { AccountHeading(name: name) }
            PlanSays(error: provider.error, note: provider.note, noLimits: provider.noLimits, limits: provider.limits,
                     today: provider.today, asOf: provider.asOf)
            if let resets = provider.resets, !resets.isEmpty, link?.serves(.useReset) == true {
                ResetCredits(resets: resets, link: link)
            }
            // Two accounts may have the same name: told apart by their place.
            ForEach(Array(accounts.enumerated()), id: \.offset) { _, a in
                Rectangle().fill(Trek.border).frame(height: 0.75)
                AccountHeading(name: a.label, plan: a.plan)
                PlanSays(error: a.error, note: a.note, noLimits: a.noLimits ?? false, limits: a.limits,
                         today: a.read ? nil : "Not read yet.", asOf: a.asOf)
            }
        }
        .card(padding: 18)
    }

    private var accounts: [ProviderAccount] { link?.serves(.usageAccounts) == true ? provider.accounts ?? [] : [] }
}

/// An account's name in its agent's card, and its plan.
private struct AccountHeading: View {
    var name: String
    var plan: String? = nil

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(name).font(.ui(.subheadline).weight(.semibold))
            if let plan { Text(plan).font(.ui(.subheadline)).foregroundStyle(Trek.muted) }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// What a plan says of itself: why it couldn't, its limits, and when that was read.
private struct PlanSays: View {
    var error: String?
    var note: String?
    var noLimits: Bool?
    var limits: [UsageLimit]
    var today: String?
    var asOf: Int64?

    var body: some View {
        if let error {
            Label(error, symbol: TrekSymbol.warning)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.caution)
        }
        if let note {
            Text(note).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
        }
        if noLimits ?? (limits.isEmpty && error == nil && note == nil) {
            Text("No usage limits on this plan.").font(.ui(.subheadline)).foregroundStyle(Trek.muted)
        }
        ForEach(limits) { LimitRow(limit: $0) }
        if let today, limits.isEmpty {
            Text(today).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
        }
        if let line = UsageAge.line(asOf, limits: limits) {
            Text(line).font(.ui(.footnote)).foregroundStyle(Trek.muted)
        }
    }
}

/// When numbers were read, in words.
enum UsageAge {
    static func words(_ at: Int64) -> String {
        let ago = When.short(at)
        return ago == "now" ? "As of just now" : "As of \(ago) ago"
    }

    /// The line under a plan. None where only some of its limits are older: those say so themselves.
    static func line(_ at: Int64?, limits: [UsageLimit]) -> String? {
        limits.contains { $0.asOf != nil } ? nil : at.map(words)
    }

    /// "Resets in 2h 10m · As of 3h ago", what there is of it.
    static func under(_ limit: UsageLimit, resets: Bool = true) -> String? {
        let parts = [resets ? limit.resetsAt.map { "Resets \(Resets.until($0))" } : nil, limit.asOf.map(words)].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

/// "5-hour limit · 42%", its bar, "Resets in 2h 10m".
struct LimitRow: View {
    var limit: UsageLimit
    /// On Basecamp, where the limits are a glance beside the page: a thinner bar.
    var glance = false
    /// Whether its reset is said under it (a glance leaves out one the limit above it said).
    var resets = true
    @Environment(\.dynamicTypeSize) private var typeSize

    private var pace: Double? { limit.pace(now: RemoteCard.nowMs()) }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            BesideOrOver(alignment: .firstTextBaseline, spacing: 8) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(limit.label).font(.ui(.subheadline).weight(.medium))
                    if let window = limit.chip {
                        Text(window)
                            .font(.ui(.footnote).weight(.semibold))
                            .foregroundStyle(Trek.muted)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 1)
                            .background(Trek.foreground.opacity(0.07), in: Capsule())
                    }
                }
                if !typeSize.isAccessibilitySize { Spacer() }
                Text("\(Int(max(0, 100 - limit.percent).rounded()))% left")
                    .font(.ui(.subheadline).monospacedDigit())
                    .foregroundStyle(Trek.muted)
            }
            // What is left, as the words over it say: a bar that filled with what was used
            // stood nearly empty under "82% left". The mark is where an even pace would have it.
            UsageBar(percent: max(0, 100 - limit.percent), left: true, height: glance ? 3 : 6, pace: pace.map { 1 - $0 })
            if let line = UsageAge.under(limit, resets: resets) {
                Text(line).font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
        }
        .accessibilityElement(children: .combine)
        // A reset left out for the eye (the limit above says it) is still said to VoiceOver,
        // which reads one limit at a time.
        .accessibilityValue(resets ? "" : limit.resetsAt.map { "Resets \(Resets.until($0))" } ?? "")
        .accessibilityHint(pace.map { "At an even pace, \(Int((100 - $0 * 100).rounded())) percent would be left" } ?? "")
    }
}

/// "Usage limit resets · 2 available": Codex's granted resets, each with when it lapses and "Use
/// reset" behind the Mac's own warning.
private struct ResetCredits: View {
    var resets: [ResetCredit]
    var link: HostLink?
    @Environment(AppModel.self) private var model
    @State private var confirming: ResetCredit?
    @State private var using: Set<String> = []

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Usage limit resets").font(.ui(.subheadline).weight(.medium))
                Spacer()
                Text("\(resets.count) available").font(.ui(.subheadline).weight(.medium)).foregroundStyle(Trek.done)
            }
            ForEach(resets) { r in
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(r.title).font(.ui(.subheadline)).lineLimit(2)
                        if let at = r.expiresAt {
                            Text("Expires \(Resets.until(at))").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        }
                    }
                    Spacer(minLength: 6)
                    Button {
                        confirming = r
                    } label: {
                        if using.contains(r.id) { ProgressView().controlSize(.small) } else { Text("Use reset") }
                    }
                    .buttonStyle(.content)
                    .controlSize(.small)
                    .disabled(using.contains(r.id))
                }
            }
        }
        .padding(12)
        .overlay(RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous).strokeBorder(Trek.border, lineWidth: 0.75))
        .confirmationDialog(confirming.map { "Use “\($0.title)”?" } ?? "", isPresented: Binding(get: { confirming != nil }, set: { if !$0 { confirming = nil } }),
                            titleVisibility: .visible, presenting: confirming) { r in
            Button("Use reset", role: .destructive) {
                using.insert(r.id)
                model.useReset(r, on: link) { _ in using.remove(r.id) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Your rate limits reset right away. The credit is spent and can't be returned.")
        }
    }
}
