import SwiftUI

/// A small, muted icon button with a full-size tap target (44 by 44), for the rows under messages
/// and turns. The rows are 32 high as before: the target reaches 6 over and under them.
struct RowIconButton: View {
    var symbol: String
    var label: String
    var disabled = false
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            RowIcon(symbol: symbol)
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .opacity(disabled ? 0.35 : 1)
        .accessibilityLabel(label)
    }
}

private struct RowIcon: View {
    var symbol: String
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let big = typeSize.isAccessibilitySize
        Image(symbol: symbol)
            .font(.system(size: big ? 19 : 13, weight: .medium))
            .foregroundStyle(Trek.muted)
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .padding(.vertical, big ? 0 : -6)
    }
}

/// Under each turn: copy the response, quote words of it, when it finished and how long it took,
/// then retry, and a menu with undo, fork and retry with another model. An earlier turn keeps retry
/// in the menu too, so the transcript stays quiet.
struct TurnActions: View {
    /// The turn's `turn_end` item.
    var end: String
    /// How long it worked (nil for a turn that stopped with an error, a limit or an interruption).
    var secs: Int?
    var at: Int64?
    var latest: Bool
    /// A turn is running: undo and retry wait for it.
    var busy: Bool
    /// Other models to retry with.
    var models: [ModelOption]
    /// The turn ran the project's verification CLI: the Mac's "Verified" badge.
    var verified: Verification? = nil
    var act: (RowAction) -> Void
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.isBotChat) private var botChat

    var body: some View {
        if botChat {
            botFoot
        } else if typeSize.isAccessibilitySize {
            // When it finished on a line of its own: beside the buttons, it pushed them off the side.
            VStack(alignment: .leading, spacing: 0) {
                finished.padding(.leading, 8)
                HStack(spacing: 0) {
                    copy
                    Spacer(minLength: 0)
                    actions
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            HStack(spacing: 0) {
                copy
                // All the room there is, before the line's: a long date is cut short, never a button.
                finished.layoutPriority(1)
                Rectangle().fill(Trek.border).frame(height: 0.5).padding(.horizontal, 8)
                actions
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            // The icons stand where they stood: only their targets are wider.
            .padding(.horizontal, -4)
        }
    }

    private var copy: some View {
        HStack(spacing: 0) {
            RowIconButton(symbol: "doc.on.doc", label: "Copy response") { act(.copyResponse(end: end)) }
            RowIconButton(symbol: TrekSymbol.quote, label: "Quote part of the response") { act(.quoteResponse(end: end)) }
        }
    }

    /// In a bot's chat: when it answered, and no more. What can be done with the answer is a
    /// long press away, and VoiceOver's actions. One that stopped short has no time to show, so
    /// the way to try again stays in sight.
    @ViewBuilder
    private var botFoot: some View {
        Group {
            if let at {
                Text(When.hour(at))
                    .font(.ui(.footnote).monospacedDigit())
                    .foregroundStyle(Trek.muted.opacity(0.85))
                    .accessibilityLabel("Answered at \(When.clock(at))")
            } else if latest {
                Button("Try again") { act(.retry(end: end, model: nil)) }
                    .font(.ui(.footnote).weight(.medium))
                    .buttonStyle(.plain)
                    .foregroundStyle(Trek.link)
                    .frame(minHeight: 32)
                    .disabled(busy)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private var finished: some View {
        HStack(spacing: 0) {
            if at != nil || secs != nil {
                let words = [at.map { When.clock($0) }, secs.map { When.duration($0) }].compactMap { $0 }
                Group {
                    if typeSize.isAccessibilitySize || words.count < 2 {
                        // On a line of its own at the accessibility sizes, where an older turn's date can need two.
                        stamp(words.joined(separator: " · "))
                    } else {
                        // Whole words or none: beside the buttons of a narrow phone, an older
                        // turn's date and how long it took don't both fit, and then when is all it says.
                        ViewThatFits(in: .horizontal) {
                            stamp(words.joined(separator: " · "))
                            stamp(words[0])
                        }
                    }
                }
                .accessibilityLabel("Finished\(at.map { " at \(When.clock($0))" } ?? "")\(secs.map { ", worked for \(When.duration($0))" } ?? "")")
            }
            if let verified {
                VerifiedBadge(verification: verified, compact: latest)
                    .padding(.leading, 8)
            }
        }
    }

    private func stamp(_ words: String) -> some View {
        Text(words)
            .font(.ui(.footnote).monospacedDigit())
            .foregroundStyle(Trek.muted.opacity(0.85))
            .lineLimit(typeSize.isAccessibilitySize ? nil : 1)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// Retry stays out under the latest turn; the rest, and all of an earlier turn's, are in the menu.
    private var actions: some View {
        HStack(spacing: 0) {
            if latest {
                RowIconButton(symbol: TrekSymbol.retry, label: "Retry", disabled: busy) { act(.retry(end: end, model: nil)) }
            }
            Menu {
                Button("Undo this turn", symbol: TrekSymbol.undo) { act(.undo(end: end)) }.disabled(busy)
                if !latest {
                    Button("Retry", symbol: TrekSymbol.retry) { act(.retry(end: end, model: nil)) }.disabled(busy)
                }
                Button("Fork from here", symbol: TrekSymbol.fork) { act(.fork(item: end)) }
                if !models.isEmpty {
                    Menu { retryWith } label: { Label("Retry with", symbol: TrekSymbol.models) }.disabled(busy)
                }
            } label: {
                RowIcon(symbol: "ellipsis")
            }
            // As written also when it opens upward, so it reads the same on every phone.
            .menuOrder(.fixed)
            .accessibilityLabel("Turn actions")
        }
    }

    @ViewBuilder
    private var retryWith: some View {
        Section("Retry with") {
            ForEach(models) { m in
                Button(m.label) { act(.retry(end: end, model: m)) }
            }
        }
    }
}

/// Under each of the user's messages, as on the Mac: when it was sent, edit (rewind, then change
/// it in the composer), rewind, fork, and copy. The latest message's are out; earlier ones keep
/// theirs in a menu beside copy.
struct MessageActions: View {
    /// The message's `user` item.
    var item: String
    var text: String
    var at: Int64?
    var latest: Bool
    /// A turn is running: edit and rewind wait for it.
    var busy: Bool
    /// Not a prompt (a command Trek answered, a typed answer): there's nothing to go back to.
    var aside = false
    var act: (RowAction) -> Void
    @Environment(\.isBotChat) private var botChat

    var body: some View {
        if botChat {
            // In a bot's chat: when it was sent, and no more (`menu` is on the message itself).
            if let at {
                Text(When.hour(at))
                    .font(.ui(.footnote).monospacedDigit())
                    .foregroundStyle(Trek.muted.opacity(0.85))
                    .padding(.trailing, 6)
                    .accessibilityLabel("Sent at \(When.clock(at))")
            }
        } else {
            row
        }
    }

    private var row: some View {
        BesideOrOver(overAlignment: .trailing, spacing: 0) {
            if let at {
                Text(When.clock(at))
                    .font(.ui(.footnote).monospacedDigit())
                    .foregroundStyle(Trek.muted.opacity(0.85))
                    .padding(.trailing, 4)
                    .accessibilityLabel("Sent at \(When.clock(at))")
            }
            buttons
        }
        .padding(.trailing, -12)
    }

    private var buttons: some View {
        HStack(spacing: 0) {
            if aside {
                EmptyView()
            } else if latest {
                RowIconButton(symbol: TrekSymbol.rename, label: "Edit", disabled: busy) { act(.rewind(user: item, edit: true)) }
                RowIconButton(symbol: TrekSymbol.rewind, label: "Rewind to here", disabled: busy) { act(.rewind(user: item, edit: false)) }
                RowIconButton(symbol: TrekSymbol.fork, label: "Fork from here") { act(.fork(item: item)) }
            } else {
                Menu {
                    Button("Edit", symbol: TrekSymbol.rename) { act(.rewind(user: item, edit: true)) }.disabled(busy)
                    Button("Rewind to here", symbol: TrekSymbol.rewind) { act(.rewind(user: item, edit: false)) }.disabled(busy)
                    Button("Fork from here", symbol: TrekSymbol.fork) { act(.fork(item: item)) }
                } label: {
                    RowIcon(symbol: "ellipsis")
                }
                .accessibilityLabel("Message actions")
            }
            RowIconButton(symbol: "doc.on.doc", label: "Copy message") { act(.copy(text)) }
        }
    }
}

/// The Mac takes undo, retry and fork at a turn boundary, never at an assistant item.
/// Keep all parts of an answer tied to their own turn, including when a newer one is live.
nonisolated struct BotAnswerActions: Equatable {
    let end: String
    let hasPrompt: Bool

    static func byMessage(_ blocks: [Block], ends: Set<String>) -> [String: Self] {
        var result: [String: Self] = [:]
        var messages: [String] = []
        var prompted = false
        for block in blocks {
            if case .user(let text, _, _, false) = block.kind {
                messages.removeAll(keepingCapacity: true)
                prompted = !WakeNote.isWake(text)
            }
            if case .assistant = block.kind { messages.append(block.id) }
            if ends.contains(block.id) {
                for id in messages { result[id] = Self(end: block.itemID, hasPrompt: prompted) }
                messages.removeAll(keepingCapacity: true)
                prompted = false
            }
        }
        return result
    }
}

/// A long press on a message of a bot's chat, and VoiceOver's actions on it: what the rows of
/// buttons under a thread's messages do, for a chat that has none.
struct BotMessageMenu<Items: View>: ViewModifier {
    var on: Bool
    var items: Items

    init(on: Bool, @ViewBuilder items: () -> Items) {
        self.on = on
        self.items = items()
    }

    func body(content: Content) -> some View {
        if on {
            content
                .accessibilityElement(children: .contain)
                .contextMenu { items }
                .accessibilityActions { items }
        } else {
            content
        }
    }
}

/// Where a day starts in a bot's chat.
struct BotDayLine: View {
    var words: String

    var body: some View {
        Text(words)
            .font(.ui(.footnote))
            .foregroundStyle(Trek.muted)
            .frame(maxWidth: .infinity)
            .padding(.top, 12)
            .padding(.bottom, 10)
            .accessibilityAddTraits(.isHeader)
    }
}
