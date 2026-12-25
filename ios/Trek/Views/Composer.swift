import PhotosUI
import SwiftUI

/// The floating glass composer. + attaches photos (and, from a Mac that takes them, videos and
/// files); while the agent works, a follow-up either steers the running turn or queues for after
/// it (the desktop's follow-up setting), and the button becomes Stop.
struct Composer: View {
    @Binding var text: String
    @Binding var mode: SendMode
    @Binding var photos: [PickedPhoto]
    @Binding var files: [PickedFile]
    var placeholder: String
    var working: Bool
    /// The Mac takes videos and files (`uploads`).
    var uploads = false
    /// Photos and files can go with a message here. Off where only words are taken: no +.
    var attaches = true
    /// They're going up: the message waits for them, as it is.
    var uploading = false
    /// Bumped to bring the keyboard up.
    var focusRequest = 0
    /// The keyboard wrote back the message just sent and the draft was emptied
    /// (`ComposerState.echoDropped`): the field showing the words is emptied too.
    var echoDropped: (count: Int, text: String) = (0, "")
    /// What's typed didn't go, and why (`HeldNotice`): over the box, the two on one card. Its own
    /// buttons send meanwhile.
    var notice: HeldNotice? = nil
    var send: () -> Void
    var stop: () -> Void
    @FocusState private var focused: Bool
    @State private var voice = Dictation()
    @Environment(AppModel.self) private var model: AppModel?
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.dynamicTypeSize) private var typeSize
    /// Where the caret goes back to if the dictation is dropped.
    @State private var wasFocused = false
    @MotionAllowed private var motion
    @Namespace private var glass

    /// What it's doing, which is what its shape follows: one value, so going from one to the next
    /// (or back, before the last has settled) is one movement.
    private struct Shape: Equatable {
        var listening, working, empty: Bool
        var attached: Int
    }

    private var empty: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && photos.isEmpty && files.isEmpty }

    var body: some View {
        // The notice comes and goes over the row, which stays the same one: the field keeps its caret.
        VStack(spacing: 0) {
            if let notice {
                VStack(spacing: 0) {
                    notice
                    Rectangle().fill(Trek.border).frame(height: 0.75)
                }
                .background(Trek.foreground.opacity(0.05), in: Self.lid)
                .transition(.opacity)
            }
            row
                .padding(notice == nil ? 0 : 4)
        }
        // One card then, as a request's is: read, so nothing shows through it. The row has no glass of its own.
        .background {
            if notice != nil {
                GlassLook.panel.fill(Trek.elevated).shadow(color: .black.opacity(0.1), radius: 16, y: 6)
                    .overlay { GlassLook.panel.strokeBorder(Trek.foreground.opacity(0.12), lineWidth: 1) }
                    .glassRim(GlassLook.panel)
                    .transition(.opacity)
            }
        }
        // With Reduce Motion the field takes the full width, or gives it back, at once.
        .transaction(value: voice.listening) { if !motion { $0.animation = nil } }
        .animation(.glass(motion), value: Shape(listening: voice.listening, working: working, empty: empty,
                                                attached: photos.count + files.count))
        .onChange(of: focusRequest) { focused = true }
        .onChange(of: echoDropped.count) { FieldEcho.clear(echoDropped.text) }
        // Listening can't carry on in the background; keep the words rather than lose them.
        .onChange(of: scenePhase) { _, phase in
            if phase != .active && voice.listening { keepDictation(focus: false) }
        }
        // Leaving the thread stops the engine and keeps the words in the draft.
        .onDisappear { if voice.listening { keepDictation(focus: false) } }
    }

    /// The top of the card, down to the line under the notice.
    private static var lid: UnevenRoundedRectangle {
        let r = Trek.corner(GlassLook.corner)
        return UnevenRoundedRectangle(topLeadingRadius: r, topTrailingRadius: r, style: .continuous)
    }

    /// The +, and the field with its buttons.
    private var row: some View {
        GlassEffectContainer(spacing: GlassLook.gap) {
            HStack(alignment: .bottom, spacing: GlassLook.gap) {
                // While dictating the capsule takes the full width: the + flows into it, and
                // buds off again after.
                if attaches, !voice.listening {
                    AttachPicker(photos: $photos, files: $files, uploads: uploads) { [ink = Trek.foreground] in
                        Image(systemName: "plus")
                            .font(.system(size: 17, weight: .medium))
                            .foregroundStyle(ink)
                            .frame(width: 44, height: 44)
                    }
                    .glassEffect(notice == nil ? .regular.interactive() : .identity, in: .circle)
                    .glassRim(Circle(), shown: notice == nil)
                    .glassEffectID("attach", in: glass)
                    .glassEffectTransition(motion ? .matchedGeometry : .materialize)
                    .disabled(uploading)
                }

                HStack(alignment: .bottom, spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        if !photos.isEmpty || !files.isEmpty { AttachmentStrip(photos: $photos, files: $files, locked: uploading) }
                        // While a turn runs: where a follow-up goes, and a menu to change it.
                        if working {
                            Menu {
                                Picker("Follow-ups", selection: $mode) {
                                    ForEach(SendMode.allCases) { m in
                                        Label {
                                            Text(m.label)
                                            Text(m.help)
                                        } icon: {
                                            Image(systemName: m == .steer ? "arrow.turn.down.right" : "text.line.last.and.arrowtriangle.forward")
                                        }
                                        .tag(m)
                                    }
                                }
                                .pickerStyle(.inline)
                            } label: {
                                HStack(spacing: 3) {
                                    Image(systemName: mode == .steer ? "arrow.turn.down.right" : "text.line.last.and.arrowtriangle.forward")
                                    Text(mode == .steer ? "Steer the running turn" : "Queue for after this turn")
                                    Image(systemName: "chevron.down").font(.system(size: 8, weight: .bold))
                                }
                                .font(.ui(.caption2).weight(.semibold))
                                .foregroundStyle(Trek.muted)
                            }
                            .transition(.opacity)
                            .accessibilityLabel("Follow-up mode: \(mode.label)")
                        }
                        if voice.listening {
                            // A TextField can't style a range, so while dictating it steps aside
                            // for a Text run: typed words plain, interim words italic and muted.
                            Group {
                                if text.isEmpty && voice.heard.isEmpty {
                                    Text("Listening…")
                                        .foregroundStyle(Trek.muted)
                                } else {
                                    listeningText(voice.heard.text)
                                }
                            }
                            .font(.ui(size: 17, relativeTo: .body))
                            .lineLimit(typeSize.isAccessibilitySize ? 3 : 6)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            DictationWave(levels: voice.levels)
                                .frame(height: 22)
                                .padding(.top, 4)
                        } else {
                            // The agent's name left "Messa…" at the accessibility sizes.
                            TextField(text: $text, prompt: .hint(typeSize.isAccessibilitySize ? "Message" : placeholder), axis: .vertical) { Text(placeholder) }
                                // At the accessibility sizes six lines would leave no transcript.
                                .lineLimit(1...(typeSize.isAccessibilitySize ? 3 : 6))
                                .font(.ui(size: 17, relativeTo: .body))
                                .focused($focused)
                                // Going out as it is once its files are up.
                                .disabled(uploading)
                                .opacity(uploading ? 0.6 : 1)
                        }
                    }
                    .padding(.vertical, 11)
                    .padding(.leading, notice == nil ? 16 : 4)

                    if voice.listening {
                        Button {
                            voice.drop()
                            focused = wasFocused
                        } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 13, weight: .bold))
                                .foregroundStyle(Trek.foreground)
                                .frame(width: 34, height: 34)
                                .background(Circle().fill(Trek.foreground.opacity(0.12)))
                        }
                        .buttonStyle(.pressRound)
                        .padding(5)
                        .accessibilityLabel("Discard dictation")
                        Button {
                            keepDictation()
                        } label: {
                            Image(systemName: "checkmark")
                                .font(.system(size: 15, weight: .bold))
                                .foregroundStyle(Trek.background)
                                .frame(width: 34, height: 34)
                                .background(Circle().fill(Trek.foreground))
                        }
                        .buttonStyle(.pressRound)
                        .padding(5)
                        .accessibilityLabel("Keep dictation")
                    } else {
                        Button {
                            wasFocused = focused
                            // Keyboard down first: the waveform takes the field's place.
                            focused = false
                            Task { await voice.start(failed: { model?.show($0, error: true) }) }
                        } label: {
                            // The send button's shape and padding, so the two line up and read as
                            // one pair: a soft round button beside the filled one.
                            Image(systemName: "mic")
                                .font(.system(size: 15, weight: .semibold))
                                .foregroundStyle(Trek.foreground.opacity(0.8))
                                .frame(width: 34, height: 34)
                                .background(Circle().fill(Trek.foreground.opacity(0.08)))
                        }
                        .buttonStyle(.pressRound)
                        .padding(.vertical, 5)
                        .padding(.trailing, -6)
                        .disabled(uploading)
                        .accessibilityLabel("Speak your message")
                        // Send is the screen's one main button: ember. Stop is ink.
                        let stops = working && empty
                        Button {
                            if stops { stop() } else { send() }
                        } label: {
                            Group {
                                if uploading {
                                    ProgressView().tint(Trek.onEmber).controlSize(.small)
                                } else {
                                    Image(systemName: stops ? "stop.fill" : "arrow.up")
                                        .font(.system(size: stops ? 13 : 16, weight: .bold))
                                        .contentTransition(.symbolEffect(.replace))
                                }
                            }
                            .foregroundStyle(stops ? Trek.background : Trek.onEmber)
                            .frame(width: 34, height: 34)
                            .background(Circle().fill(!working && empty || notice != nil ? Trek.muted.opacity(0.35) : stops ? Trek.foreground : Trek.ember))
                        }
                        .buttonStyle(.pressRound)
                        .disabled(!working && empty || uploading || notice != nil)
                        .padding(5)
                        .accessibilityLabel(uploading ? "Sending its files" : working && empty ? "Stop" : "Send")
                    }
                }
                // Not `.interactive()`: its touch tracking took a tap on a menu row over the
                // capsule (the + menu's, the follow-up menu's) and the row never chose.
                .glassEffect(notice == nil ? .regular : .identity, in: GlassLook.panel)
                .glassRim(GlassLook.panel, shown: notice == nil)
                .glassEffectID("field", in: glass)
            }
        }
    }

    /// Typed words plain, the interim dictation italic and muted (a TextField can't style a range,
    /// which is why the field steps aside for this while listening).
    private func listeningText(_ heard: String) -> Text {
        let gap = text.isEmpty || heard.isEmpty || text.last?.isWhitespace == true ? "" : " "
        var said = AttributedString(gap + heard)
        said.inlinePresentationIntent = .emphasized
        said.foregroundColor = Trek.muted
        return Text(AttributedString(text) + said)
    }

    /// Fold what's been heard into the field — after whatever was typed — and stop listening.
    private func keepDictation(focus: Bool = true) {
        let heard = voice.heard
        let kept = voice.keep()
        if !kept.isEmpty { text = heard.merged(into: text) }
        if focus { focused = true }
    }
}

/// The dictation waveform: `levels` drawn newest-at-the-right as centred bars. Silence still draws
/// a minimum-height dot, so the strip reads as a continuous row rather than a blank gap. The left
/// edge fades out where old bars scroll off.
private struct DictationWave: View {
    var levels: [Float]

    var body: some View {
        Canvas { context, size in
            let bar: CGFloat = 2.5
            let gap: CGFloat = 2
            let step = bar + gap
            let shown = levels.suffix(Int(size.width / step))
            for (i, level) in shown.enumerated() {
                let height = max(bar, CGFloat(level) * size.height)
                let x = size.width - CGFloat(shown.count - i) * step
                let dot = height <= bar
                context.fill(
                    Path(roundedRect: CGRect(x: x, y: (size.height - height) / 2, width: bar, height: height),
                         cornerRadius: bar / 2),
                    with: .color(dot ? Trek.muted.opacity(0.5) : Trek.foreground.opacity(0.55)))
            }
        }
        .mask(LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black, location: 0.15)],
                             startPoint: .leading, endPoint: .trailing))
        .accessibilityHidden(true)
    }
}

/// The text field being typed in, emptied when it still shows the message just sent. The
/// keyboard writes into it behind SwiftUI's back (dictation's last pass landing after the send),
/// and SwiftUI then leaves it showing those words though the draft it's bound to is empty: the
/// next keystroke would bring them all back.
enum FieldEcho {
    static func clear(_ echo: String) {
        guard !echo.isEmpty else { return }
        // The field being typed in that shows exactly those words, in whichever window it is.
        for view in FirstResponder.all() {
            if let tv = view as? UITextView, tv.text == echo {
                tv.text = ""
            } else if let tf = view as? UITextField, tf.text == echo {
                tf.text = ""
            }
        }
    }
}

/// The views the keyboard types into: each window's first responder.
enum FirstResponder {
    static func all() -> [UIView] {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        func find(_ v: UIView) -> UIView? {
            if v.isFirstResponder { return v }
            for s in v.subviews { if let f = find(s) { return f } }
            return nil
        }
        return windows.compactMap(find)
    }

    /// The key window's.
    static func find() -> UIView? {
        all().first { $0.window?.isKeyWindow == true } ?? all().first
    }
}
