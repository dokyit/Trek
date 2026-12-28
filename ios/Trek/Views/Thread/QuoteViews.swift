import SwiftUI
import UIKit

/// Where the words to quote are picked: a column beside the thread wherever the thread stays wide
/// enough to read, so nothing covers it.
enum QuotePlace: Equatable {
    case beside
    /// Beside it once the sidebar is out of the way: an iPad held upright.
    case besideWithoutSidebar
    case sheet

    /// `width`: the thread's, with the column. `whole`: the window's, where a sidebar takes from it.
    static func of(regular: Bool, width: CGFloat, whole: CGFloat?) -> QuotePlace {
        let enough: CGFloat = 780
        guard regular else { return .sheet }
        if width >= enough { return .beside }
        return (whole ?? 0) >= enough ? .besideWithoutSidebar : .sheet
    }
}

/// When the picker's column takes an iPad's sidebar's room, and when it gives it back.
struct QuoteRoom {
    enum Step { case putAway, bringBack, close }
    /// The sidebar went away for the column.
    private(set) var made = false
    /// The reader opened the sidebar while picking, in a window that may not hold both.
    private var opened = false
    /// A window this wide holds the thread, the column and the sidebar at its widest.
    static let both: CGFloat = 780 + 400

    /// The picker opened or closed, or its place changed.
    mutating func changed(quoting: Bool, place: QuotePlace) -> Step? {
        guard quoting else { return left() }
        // (Once: the width still passes through what it was while the sidebar slides away.)
        guard place == .besideWithoutSidebar, !made else { return nil }
        // It's the sidebar they just opened that leaves too little: it stays, and they're done picking.
        if opened { return .close }
        made = true
        return .putAway
    }

    /// The sidebar came or went, in a window `whole` wide.
    mutating func sidebar(shown: Bool, quoting: Bool, whole: CGFloat) -> Step? {
        guard shown, quoting else { return nil }
        // (With room for both it's no reason to be done, nor is turning the iPad upright after.)
        guard made else { opened = whole < Self.both; return nil }
        // Brought back over the column: they're done picking.
        made = false
        return .close
    }

    /// The window is `whole` wide now: turned on its side, it may have room for both.
    mutating func window(_ whole: CGFloat) -> Step? {
        opened = false
        return whole >= Self.both ? giveBack() : nil
    }

    /// The picker closed, or the thread was left.
    mutating func left() -> Step? {
        opened = false
        return giveBack()
    }

    private mutating func giveBack() -> Step? {
        guard made else { return nil }
        made = false
        return .bringBack
    }
}

/// Puts an iPad's sidebar away while the picker's column needs its room, and gives it back.
struct RoomForQuotes: ViewModifier {
    var composer: ComposerState
    var place: QuotePlace
    @Environment(\.sidebar) private var sidebar
    @State private var room = QuoteRoom()

    private var quoting: Bool { composer.quoting != nil }

    func body(content: Content) -> some View {
        content
            .onChange(of: sidebar?.whole) { take(room.window(sidebar?.whole ?? 0)) }
            .onChange(of: quoting) { take(room.changed(quoting: quoting, place: place)) }
            .onChange(of: sidebar?.columns) {
                take(room.sidebar(shown: sidebar.map { $0.columns != .detailOnly } ?? false, quoting: quoting, whole: sidebar?.whole ?? 0))
            }
            .onChange(of: place) { take(room.changed(quoting: quoting, place: place)) }
            // The thread was left while picking: nothing here is told of a change any more.
            .onDisappear { take(room.left()) }
    }

    private func take(_ step: QuoteRoom.Step?) {
        switch step {
        case .putAway: withAnimation(.smooth(duration: 0.25)) { sidebar?.putAway() }
        case .bringBack: withAnimation(.smooth(duration: 0.25)) { sidebar?.bringBack() }
        case .close: composer.quoting = nil
        case nil: break
        }
    }
}

/// Picking words of an answer to ask about: the answer as one text, and Quote. Beside the thread
/// on an iPad with room for both, else a sheet over it.
struct QuotePicker: View {
    /// The answer, as written. Empty as the picker closes: what it showed stays till it has.
    var markdown: String
    @Binding var picked: NSRange
    var quote: (Quote) -> Void
    var close: () -> Void
    /// It's a column beside the thread, under the thread's own bar. Else a sheet with a bar of its
    /// own, over the app's toasts.
    var beside: Bool
    @State private var pieces: [AnswerWords.Piece]?
    /// VoiceOver goes to the column as it opens: nothing else says it's there.
    @AccessibilityFocusState private var heading: Bool
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        Group {
            if beside { column } else { sheet.showsToasts() }
        }
        .task(id: markdown) {
            guard !markdown.isEmpty else { return }
            let markdown = markdown
            pieces = nil
            let read = await Task.detached(priority: .userInitiated) { AnswerWords.pieces(markdown) }.value
            // Another answer's Quote was pressed meanwhile: this one's words aren't wanted any more.
            if !Task.isCancelled { pieces = read }
        }
    }

    @ViewBuilder
    private var words: some View {
        if let pieces {
            PickableText(pieces: pieces, scale: TextScale.factor(typeSize), picked: $picked, quote: take)
        } else {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private var column: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Button(action: close) {
                    Image(systemName: "xmark")
                        .font(.system(size: 14, weight: .semibold))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Close")
                VStack(alignment: .leading, spacing: 1) {
                    Text("Quote").font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.foreground)
                    Text("Pick the words to ask about").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
                .accessibilityFocused($heading)
                Spacer(minLength: 0)
                Button(action: take) {
                    Text("Quote")
                        .font(.ui(.subheadline).weight(.semibold))
                        .foregroundStyle(picked.length == 0 ? Trek.muted : Trek.foreground)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .disabled(picked.length == 0)
            }
            .buttonStyle(.plain)
            .foregroundStyle(Trek.foreground)
            .padding(.horizontal, 4)
            .padding(.vertical, 6)
            Divider().overlay(Trek.border)
            words
        }
        // From under the thread's bar, whose title may reach over it, to the foot of the screen:
        // the thread's own ground, so a picked background runs on behind it as one picture.
        .background { ColumnGround().ignoresSafeArea(edges: .bottom) }
        .overlay(alignment: .leading) { Trek.border.frame(width: 1).ignoresSafeArea(edges: .bottom) }
        .accessibilityElement(children: .contain)
        .accessibilityAction(.escape, close)
        .task {
            // Once it has slid in: focus asked for on the way goes nowhere.
            try? await Task.sleep(for: .milliseconds(400))
            heading = true
        }
    }

    private var sheet: some View {
        NavigationStack {
            words
            .background(PageGround())
            .navigationTitle("Quote")
            .navigationSubtitle("Pick the words to ask about")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark", action: close)
                }
                .plainInBar()
                ToolbarItem(placement: .confirmationAction) {
                    Button("Quote", action: take).disabled(picked.length == 0)
                }
                .plainInBar()
            }
        }
    }

    private func take() {
        guard let pieces else { return }
        let text = AnswerWords.text(pieces)
        guard let range = Range(picked, in: text), let q = Quote.picked(range, in: text) else { return }
        quote(q)
    }
}

/// Text to select in, read only: SwiftUI's own copies a whole `Text` and doesn't say what's
/// picked. Its menu over a selection has Quote first.
private struct PickableText: UIViewRepresentable {
    var pieces: [AnswerWords.Piece]
    /// How much larger than Default the text is set (Dynamic Type).
    var scale: CGFloat
    @Binding var picked: NSRange
    var quote: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.isEditable = false
        view.isSelectable = true
        view.backgroundColor = .clear
        view.alwaysBounceVertical = true
        view.textContainerInset = UIEdgeInsets(top: 12, left: 12, bottom: 24, right: 12)
        view.delegate = context.coordinator
        view.accessibilityIdentifier = "quote-text"
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {
        let c = context.coordinator
        c.parent = self
        let look = LookStore.shared.generation
        guard c.pieces != pieces || c.scale != scale || c.look != look else { return }
        // Drawn anew (an iPad turned upright), what was picked is where it was.
        let new = c.pieces != pieces
        let kept = new ? picked : view.selectedRange
        (c.pieces, c.scale, c.look) = (pieces, scale, look)
        view.attributedText = Self.set(pieces, scale: scale)
        guard kept.length > 0, NSMaxRange(kept) <= view.textStorage.length else { return }
        view.selectedRange = kept
        // Once it's in its place, with its size. (A selection is drawn only where the focus is.)
        if new {
            DispatchQueue.main.async {
                view.becomeFirstResponder()
                view.scrollRangeToVisible(kept)
            }
        }
    }

    /// `pieces` in the conversation's face.
    private static func set(_ pieces: [AnswerWords.Piece], scale: CGFloat) -> NSAttributedString {
        let look = LookStore.shared.look
        let size = 16 * scale * look.conversationScale
        func face(_ f: Look.Face, _ weight: Font.Weight, _ size: CGFloat) -> UIFont {
            UIFont(name: f.postScript(weight), size: size) ?? .systemFont(ofSize: size)
        }
        let line = NSMutableParagraphStyle()
        line.lineSpacing = 3
        let out = NSMutableAttributedString()
        for piece in pieces {
            var attributes: [NSAttributedString.Key: Any] = [.paragraphStyle: line, .foregroundColor: UIColor(Trek.foreground)]
            switch piece.style {
            case .plain: attributes[.font] = face(look.conversationFont, .regular, size)
            case .strong: attributes[.font] = face(look.conversationFont, .semibold, size)
            case .italic:
                attributes[.font] = face(look.conversationFont, .regular, size)
                attributes[.obliqueness] = 0.18
            case .code: attributes[.font] = face(.mono, .medium, size * 0.86)
            case .link:
                attributes[.font] = face(look.conversationFont, .regular, size)
                attributes[.foregroundColor] = UIColor(Trek.link)
            }
            out.append(NSAttributedString(string: piece.text, attributes: attributes))
        }
        return out
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: PickableText
        var pieces: [AnswerWords.Piece] = []
        var scale: CGFloat = 0
        var look = -1

        init(_ parent: PickableText) { self.parent = parent }

        func textViewDidChangeSelection(_ view: UITextView) {
            let range = view.selectedRange
            // Setting the text moves the selection inside SwiftUI's own update.
            DispatchQueue.main.async { [self] in
                if parent.picked != range { parent.picked = range }
            }
        }

        func textView(_ view: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
            guard range.length > 0 else { return nil }
            let quote = UIAction(title: "Quote", image: UIImage(named: TrekSymbol.quote)) { [weak self] _ in
                guard let self else { return }
                parent.picked = range
                parent.quote()
            }
            return UIMenu(children: [quote] + suggestedActions)
        }
    }
}

/// The quotes going with the next message, as rows at the message box's top, over the words:
/// each on a line, and taken off with ×.
struct QuoteStrip: View {
    @Binding var quotes: [Quote]

    var body: some View {
        VStack(spacing: 0) {
            ForEach(quotes) { quote in
                HStack(spacing: 8) {
                    Image(symbol: TrekSymbol.quote).font(.system(size: 13)).foregroundStyle(Trek.muted)
                    Text(verbatim: quote.line)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Button {
                        quotes.removeAll { $0.id == quote.id }
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(Trek.muted)
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Remove quote: \(quote.line)")
                }
                .padding(.leading, 14)
            }
        }
        .font(.ui(.subheadline))
        .foregroundStyle(Trek.foreground)
        .notice()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(quotes.count == 1 ? "Quoted words" : "\(quotes.count) quotes")
    }
}
