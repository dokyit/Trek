import SwiftUI

/// In the message box: the follow-ups the Mac holds for this thread, after the running turn or
/// for its usage limit's reset. Each can be sent now, changed in place, or taken back to the
/// composer; one another thread's agent sent says whose it is, and isn't theirs to change.
struct QueuedStrip: View {
    var threadID: String
    var queued: [QueuedMessage]
    /// A message taken back: for the composer.
    var takeBack: (String) -> Void
    @Environment(AppModel.self) private var model
    @State private var editing: Editing?

    private struct Editing: Identifiable {
        var index: Int
        var message: QueuedMessage
        var id: String { "\(index)-\(message.reset ?? false)" }
    }

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.offset) { n, row in
                if n > 0 { PanelDivider() }
                line(row.index, row.message)
            }
        }
        .padding(.vertical, 4)
        .notice()
        .sheet(item: $editing) { e in
            // What it quotes stays ahead of the words.
            let (quotes, words) = Quote.split(e.message.text)
            EditQueued(text: words, quotes: !quotes.isEmpty, reset: e.message.reset ?? false) { text in
                model.queueAction(threadID, index: e.index, e.message, edit: Quote.prepend(quotes, text))
            }
        }
    }

    /// Each message with its place among those waiting for the same thing.
    private var rows: [(index: Int, message: QueuedMessage)] {
        var turn = 0, reset = 0
        return queued.map { q in
            if q.reset == true { reset += 1; return (reset - 1, q) }
            turn += 1
            return (turn - 1, q)
        }
    }

    private func line(_ index: Int, _ q: QueuedMessage) -> some View {
        HStack(spacing: 10) {
            Image(symbol: TrekSymbol.paused)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Trek.muted)
                .frame(width: 18)
            VStack(alignment: .leading, spacing: 1) {
                Text(Self.preview(q))
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.foreground.opacity(0.9))
                    .lineLimit(1)
                Text(Self.caption(q))
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .lineLimit(1)
            }
            Spacer(minLength: 4)
            Menu {
                if q.reset != true, model.serves(.queueSend, on: threadID) {
                    Button("Send now", symbol: TrekSymbol.send) { model.queueSend(threadID, index: index, q) }
                }
                if q.from == nil {
                    Button("Edit", symbol: TrekSymbol.rename) { editing = Editing(index: index, message: q) }
                }
                Button("Don't send", systemImage: "xmark") {
                    model.queueAction(threadID, index: index, q) { takeBack($0) }
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(Trek.muted)
                    .frame(width: ControlLook.touch, height: ControlLook.touch)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Queued message actions")
        }
        // The menu's 44 is the row's height and its end.
        .padding(.leading, 12)
        .accessibilityElement(children: .combine)
    }

    /// When it goes, or whose it is when another thread's agent sent it.
    static func caption(_ q: QueuedMessage) -> String {
        let when = q.reset == true ? "Sends when your limit resets" : "Sends after this turn"
        guard let from = q.from else { return when }
        return q.reset == true ? "From \(from) · \(when)" : "From \(from)"
    }

    /// Its first line, or what it quotes, or its photos when it has no words.
    static func preview(_ q: QueuedMessage) -> String {
        preview(q.text, images: q.images)
    }

    static func preview(_ text: String, images: Int?) -> String {
        let (quotes, words) = Quote.split(text)
        let first = words.split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init) ?? ""
        if !first.isEmpty { return first }
        if let quote = quotes.first { return "“\(quote.line)”" }
        let n = images ?? 0
        return "\(n) image\(n == 1 ? "" : "s")"
    }
}

/// Rows at the message box's top: what was sent into the running turn and waits there to be read. Each says
/// what it waits on, with Send now; once it's been read it says so, and goes.
struct SteersStrip: View {
    var threadID: String
    var steers: [Steer]
    @Environment(AppModel.self) private var model

    /// The tallest it gets: about three rows. However many pile up behind one long step, the
    /// prompt and the conversation keep their room, and the rest scroll.
    static let tallest: CGFloat = 156

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                ForEach(Array(steers.enumerated()), id: \.offset) { n, s in
                    if n > 0 { PanelDivider() }
                    line(s)
                }
            }
            .padding(.vertical, 4)
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(maxHeight: Self.tallest)
        .fixedSize(horizontal: false, vertical: true)
        .notice()
    }

    private func line(_ s: Steer) -> some View {
        HStack(spacing: 10) {
            Image(symbol: s.read == true ? "checkmark" : TrekSymbol.paused)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Trek.muted)
                .frame(width: 18)
            VStack(alignment: .leading, spacing: 1) {
                Text(QueuedStrip.preview(s.text, images: s.images))
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.foreground.opacity(0.9))
                    .lineLimit(1)
                Text(s.says)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .lineLimit(2)
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 4)
            if s.sendNow == true {
                Button("Send now") { model.readNow(threadID, s) }
                    .font(.ui(.subheadline).weight(.medium))
                    .buttonStyle(.plain)
                    .foregroundStyle(Trek.foreground)
                    .padding(.horizontal, 10)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                    .accessibilityHint("Stops what it's waiting for, and has this read")
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, 4)
        .padding(.vertical, 4)
        .frame(minHeight: 44)
    }
}

/// Between two rows on a glass panel: the ink's own line, which shows on any ground, clear of the
/// panel's edge.
private struct PanelDivider: View {
    var body: some View {
        Rectangle().fill(Trek.foreground.opacity(0.12)).frame(height: 0.5).padding(.leading, 40).padding(.trailing, 14)
    }
}

/// A queued message's words, changed before it goes.
private struct EditQueued: View {
    @State var text: String
    /// It quotes something, which goes without words too.
    var quotes: Bool
    var reset: Bool
    var save: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool

    var body: some View {
        NavigationStack {
            TextEditor(text: $text)
                .focused($focused)
                .scrollContentBackground(.hidden)
                .padding(.horizontal, 16)
                .background(Trek.background)
                .navigationTitle("Queued message")
                .navigationSubtitle(reset ? "Sends when your limit resets" : "Sends after this turn")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button(role: .cancel) { dismiss() }
                    }
                    .plainInBar()
                    ToolbarItem(placement: .confirmationAction) {
                        Button(role: .confirm) {
                            save(text)
                            dismiss()
                        }
                        .disabled(!quotes && text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                    .plainInBar()
                }
                .onAppear { focused = true }
        }
        .presentationDetents([.medium, .large])
    }
}
