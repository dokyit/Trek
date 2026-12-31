import SwiftUI

/// Where an account stands, in one line.
enum AccountState: Equatable {
    case ready(String)
    case busy(String)
    case limit(resets: Date?)
    /// It has to be signed in to again, or turned on.
    case off(String)
    case refused(String)
    case unknown(String)

    var words: String {
        switch self {
        case .ready(let s), .busy(let s), .off(let s), .refused(let s), .unknown(let s): s
        case .limit(let resets?): "Usage limit reached · Resets \(Resets.until(Int64(resets.timeIntervalSince1970 * 1000)))"
        case .limit(nil): "Usage limit reached"
        }
    }

    fileprivate var symbol: String {
        switch self {
        case .ready: TrekSymbol.done
        case .busy: TrekSymbol.retry
        case .limit: TrekSymbol.usage
        case .off: TrekSymbol.agents
        case .refused: TrekSymbol.failed
        case .unknown: "wifi.exclamationmark"
        }
    }

    fileprivate var tint: Color {
        switch self {
        case .ready: Trek.done
        case .limit: Trek.caution
        case .refused: Trek.failed
        case .busy, .off, .unknown: Trek.muted
        }
    }
}

/// One account in Settings, ChatGPT's and every other service's alike: whose it is, how it stands,
/// what's used of it, and what can be done with it.
struct AccountCard<Actions: View>: View {
    var title: String
    var state: AccountState
    /// New threads use it, where there's a choice.
    var isDefault = false
    var usage: AccountUsage? = nil
    /// What it answered from this phone this week.
    var week: String? = nil
    /// Where its service shows the rest.
    var page: URL? = nil
    var pageWords = "See usage"
    /// What it needs before it runs again ("Sign in again").
    var fix: String? = nil
    var fixing = false
    var runFix: () -> Void = {}
    @ViewBuilder var actions: Actions
    @ScaledMetric(relativeTo: .subheadline) private var symbol: CGFloat = 13
    @ScaledMetric(relativeTo: .headline) private var more: CGFloat = 16

    /// At its limit, the bars say when each starts again.
    private var standing: String {
        if case .limit = state, usage?.limits.contains(where: { $0.resetsAt != nil }) == true { return AccountState.limit(resets: nil).words }
        return state.words
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top, spacing: 8) {
                VStack(alignment: .leading, spacing: 5) {
                    BesideOrOver(spacing: 8) {
                        Text(title).font(.ui(.headline)).lineLimit(2).truncationMode(.middle)
                        if isDefault {
                            Text("New threads")
                                .font(.ui(.footnote).weight(.semibold))
                                .foregroundStyle(Trek.muted)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 3)
                                .background(Trek.foreground.opacity(0.07), in: Capsule())
                                .accessibilityLabel("Used for new threads")
                        }
                    }
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Image(symbol: state.symbol).font(.system(size: symbol)).foregroundStyle(state.tint).accessibilityHidden(true)
                        Text(standing).foregroundStyle(Trek.muted).fixedSize(horizontal: false, vertical: true)
                    }
                    .font(.ui(.subheadline))
                }
                .accessibilityElement(children: .combine)
                Spacer(minLength: 0)
                Menu { actions } label: {
                    Image(systemName: "ellipsis")
                        .font(.system(size: more, weight: .semibold))
                        .foregroundStyle(Trek.muted)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .padding(.top, -10)
                .padding(.trailing, -12)
                .accessibilityLabel("More for \(title)")
                .accessibilityIdentifier("account-menu")
            }
            if let limits = usage?.limits, !limits.isEmpty {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(limits) { LimitLine(limit: $0) }
                }
            }
            let lines = (usage?.lines ?? []) + [week].compactMap { $0 }
            if !lines.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(lines, id: \.self) { Text($0) }
                }
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .accessibilityElement(children: .combine)
            }
            if fix != nil || page != nil {
                BesideOrOver(spacing: 18) {
                    if let fix {
                        Button(action: runFix) {
                            HStack(spacing: 8) {
                                Text(fix)
                                if fixing { ProgressView().controlSize(.small) }
                            }
                        }
                        .tint(Trek.link)
                        .disabled(fixing)
                        .accessibilityIdentifier("account-fix")
                    }
                    // Only what the account needs is in the colour that asks for the user.
                    if let page { Link(pageWords, destination: page).tint(Trek.foreground) }
                }
                .font(.ui(.subheadline).weight(.semibold))
            }
        }
        .padding(.vertical, 8)
        // The row's own buttons, not one tap for all of them.
        .buttonStyle(.borderless)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("account-card")
    }

    private struct LimitLine: View {
        var limit: UsageLimit

        var body: some View {
            VStack(alignment: .leading, spacing: 5) {
                BesideOrOver(spacing: 8) {
                    Text(limit.label).foregroundStyle(Trek.foreground).frame(maxWidth: .infinity, alignment: .leading)
                    Text("\(Int(limit.percent.rounded()))% used").monospacedDigit().foregroundStyle(Trek.muted)
                }
                .font(.ui(.footnote).weight(.medium))
                UsageBar(percent: limit.percent)
                if let at = limit.resetsAt {
                    Text("Resets \(Resets.until(at))").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
            }
            .accessibilityElement(children: .combine)
        }
    }
}

/// The alert that names an account.
struct AccountRename: ViewModifier {
    @Binding var asked: Asked?
    struct Asked: Identifiable, Equatable {
        /// The account's name in the Keychain, and what it's called now.
        var id: String
        var now: String
    }
    var save: (_ id: String, _ label: String) -> Void
    @State private var text = ""

    func body(content: Content) -> some View {
        content
            .onChange(of: asked) { text = asked?.now ?? "" }
            .alert("Rename", isPresented: Binding(get: { asked != nil }, set: { if !$0 { asked = nil } }), presenting: asked) { a in
                TextField("Work, Personal…", text: $text)
                Button("Save") { save(a.id, text) }
                Button("Cancel", role: .cancel) {}
            } message: { _ in
                Text("What this account is called in Trek. Leave it empty for its own name.")
            }
    }
}
