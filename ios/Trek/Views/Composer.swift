import PhotosUI
import SwiftUI

/// The message box: one piece of glass. Notices stand at its top as rows, then what's typed, then
/// a row of its own for + (photos and, from a Mac that takes them, videos and files), the thread's
/// controls, the microphone and, once there's something to send, Send. While the agent works a
/// follow-up either steers the running turn or queues for after it (the desktop's follow-up
/// setting), and with nothing typed the button is Stop. Where no controls are given (a side chat)
/// or the box is `lined` (a bot's chat, a thread while a card waits on the user) it is one line:
/// +, the words and the buttons. The same views either way (`BoxLayout`), so the keyboard stays
/// up and an open picker stays open when it changes.
struct Composer: View {
    @Binding var text: String
    @Binding var mode: SendMode
    @Binding var photos: [PickedPhoto]
    @Binding var files: [PickedFile]
    /// Words quoted over the field go with it: enough to send by themselves.
    var quoted = false
    var placeholder: String
    /// What it says at the accessibility sizes, where the agent's name left "Messa…".
    var brief = "Message"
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
    /// What the box says at its top, each a row of its own (`View.notice`).
    var notices: AnyView? = nil
    /// What's typed was sent and waits for its computer (`HeldNotice`, among the notices): that
    /// notice's own buttons send meanwhile.
    var waits = false
    /// The thread's controls (model, access, plan), in the box's last row. Kept in the box while
    /// it's one line too, with nothing to show: the sheets they open are theirs.
    var controls: AnyView? = nil
    /// One line, whatever it was given.
    var lined = false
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

    /// What it's doing, which is what its shape follows: one value, so going from one to the next
    /// (or back, before the last has settled) is one movement.
    private struct Shape: Equatable {
        var listening, working, empty, lined, uploading: Bool
        var attached: Int
    }

    /// How far its buttons stand in from its edge.
    private static let inset: CGFloat = 5
    /// A button's face in it; a finger gets `ControlLook.touch`.
    private static let side: CGFloat = 34

    private var empty: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && photos.isEmpty && files.isEmpty && !quoted }
    private var oneLine: Bool { lined || controls == nil }

    var body: some View {
        VStack(spacing: 0) {
            if let notices { notices }
            // Four parts, always these four, the layout's to place.
            BoxLayout(lined: oneLine, inset: Self.inset) {
                HStack(spacing: 0) { attach }
                field
                // While dictating the row is the two answers to it. Out of sight, they're still
                // here: the sheets they open are theirs.
                HStack(spacing: 0) { if let controls { controls } }
                    .opacity(voice.listening || oneLine ? 0 : 1)
                    .allowsHitTesting(!voice.listening && !oneLine)
                    .accessibilityHidden(voice.listening || oneLine)
                HStack(spacing: 0) { buttons }
            }
        }
        // Its whole shape takes touches, and a notice's ground ends at its corners.
        .contentShape(GlassLook.panel)
        .clipShape(GlassLook.panel)
        // Not `.interactive()`: its touch tracking took a tap on a menu row over the box (the +
        // menu's, the follow-up menu's) and the row never chose.
        .glassEffect(.regular, in: GlassLook.panel)
        .glassRim(GlassLook.panel)
        .groundsGlass(GlassLook.panel)
        // With Reduce Motion the row changes at once.
        .transaction(value: voice.listening) { if !motion { $0.animation = nil } }
        .animation(.glass(motion), value: Shape(listening: voice.listening, working: working, empty: empty, lined: oneLine, uploading: uploading,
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

    /// + : a mark with no ground of its own, a finger's 44 square.
    @ViewBuilder
    private var attach: some View {
        if attaches, !voice.listening {
            AttachPicker(photos: $photos, files: $files, uploads: uploads) { [ink = Trek.foreground] in
                Image(systemName: "plus")
                    .font(.system(size: 17, weight: .medium))
                    .foregroundStyle(ink)
                    .frame(width: ControlLook.touch, height: ControlLook.touch)
                    .contentShape(Rectangle())
            }
            .disabled(uploading)
            .transition(.opacity)
        }
    }

    /// What goes with the message, where a follow-up goes, and the words.
    private var field: some View {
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
                    .font(.ui(.footnote).weight(.semibold))
                    .foregroundStyle(Trek.muted)
                    // A menu is touched only in its own frame: the label takes a finger's 44, the
                    // room over the words being part of it.
                    .frame(minWidth: ControlLook.touch, minHeight: ControlLook.touch, alignment: .leading)
                    .contentShape(Rectangle())
                }
                // Under what's attached it keeps to its own room: that strip is touched too.
                .padding(.top, photos.isEmpty && files.isEmpty ? -BoxLayout.pad : 0)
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
                TextField(text: $text, prompt: .hint(typeSize.isAccessibilitySize ? brief : placeholder), axis: .vertical) { Text(placeholder) }
                    // At the accessibility sizes six lines would leave no transcript.
                    .lineLimit(1...(typeSize.isAccessibilitySize ? 3 : 6))
                    .font(.ui(size: 17, relativeTo: .body))
                    .focused($focused)
                    // Going out as it is once its files are up.
                    .disabled(uploading)
                    .opacity(uploading ? 0.6 : 1)
            }
        }
    }

    /// The one button, and while dictating the two answers to it.
    @ViewBuilder
    private var buttons: some View {
        if voice.listening {
            Button {
                voice.drop()
                focused = wasFocused
            } label: {
                face(Trek.foreground.opacity(0.12)) {
                    Image(systemName: "xmark").font(.system(size: 13, weight: .bold)).foregroundStyle(Trek.foreground)
                }
            }
            .buttonStyle(.press)
            .accessibilityLabel("Discard dictation")
            Button {
                keepDictation()
            } label: {
                face(Trek.foreground) {
                    Image(systemName: "checkmark").font(.system(size: 15, weight: .bold)).foregroundStyle(Trek.background)
                }
            }
            .buttonStyle(.press)
            .accessibilityLabel("Keep dictation")
        } else {
            // The microphone, a mark with no ground: beside Send too, since what's spoken goes
            // after what was typed, and beside Stop, since a follow-up can be spoken.
            if !uploading {
                Button {
                    wasFocused = focused
                    // Keyboard down first: the waveform takes the field's place.
                    focused = false
                    Task { await voice.start(failed: { model?.show($0, error: true) }) }
                } label: {
                    Image(systemName: "mic")
                        .font(.system(size: 17, weight: .medium))
                        .foregroundStyle(Trek.foreground.opacity(0.8))
                        .frame(width: ControlLook.touch, height: ControlLook.touch)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.press)
                .transition(.opacity)
                .accessibilityLabel("Speak your message")
            }
            // Send is the screen's one main button: ember. Stop is ink.
            let stops = working && empty
            if !empty || working || uploading {
                Button {
                    if stops { stop() } else { send() }
                } label: {
                    face(waits ? Trek.muted.opacity(0.35) : stops ? Trek.foreground : Trek.ember) {
                        if uploading {
                            ProgressView().tint(Trek.onEmber).controlSize(.small)
                        } else {
                            Image(systemName: stops ? "stop.fill" : "arrow.up")
                                .font(.system(size: stops ? 13 : 16, weight: .bold))
                                .contentTransition(.symbolEffect(.replace))
                                .foregroundStyle(stops ? Trek.background : Trek.onEmber)
                        }
                    }
                }
                .buttonStyle(.press)
                .disabled(uploading || waits)
                .transition(.opacity)
                .accessibilityLabel(uploading ? "Sending its files" : stops ? "Stop" : "Send")
            }
        }
    }

    /// A filled button in the box: `Self.side` square to the eye, 44 to a finger.
    private func face(_ fill: Color, @ViewBuilder _ mark: () -> some View) -> some View {
        mark()
            .frame(width: Self.side, height: Self.side)
            .background(ControlLook.shape(height: Self.side).fill(fill))
            .frame(width: ControlLook.touch, height: ControlLook.touch)
            .contentShape(Rectangle())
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

/// Where the box's four parts go: +, the words, the controls, the buttons, in that order. One
/// line: +, the words and the buttons, standing on the words' last line. Two: the words, and
/// under them +, the controls and the buttons.
struct BoxLayout: Layout {
    var lined: Bool
    /// How far + and the buttons stand in from the box's edge.
    var inset: CGFloat
    /// The words' own margin where nothing stands before or after them.
    static let margin: CGFloat = 16
    /// Above and below the words on one line: with a line of 22 that is a button's 44.
    static let pad: CGFloat = 11

    struct Frames: Equatable {
        var attach, field, controls, buttons: CGRect
        var height: CGFloat
    }

    /// Each part's place in a box `width` wide. `field` says how tall the words are in a width.
    static func frames(lined: Bool, inset: CGFloat, width: CGFloat, attach: CGSize, buttons: CGSize, controls: (CGFloat) -> CGSize,
                       field: (CGFloat) -> CGSize) -> Frames {
        if lined {
            let lead = attach.width > 0 ? inset + attach.width : margin
            let trail = buttons.width > 0 ? inset + buttons.width : margin
            let words = field(max(0, width - lead - trail))
            let height = max(words.height + pad * 2, attach.height, buttons.height)
            return Frames(attach: CGRect(x: inset, y: height - attach.height, width: attach.width, height: attach.height),
                          field: CGRect(x: lead, y: height - pad - words.height, width: max(0, width - lead - trail), height: words.height),
                          // Out of sight: nothing of it is drawn, and its sheets stay.
                          controls: CGRect(x: lead, y: height, width: 0, height: 0),
                          buttons: CGRect(x: width - inset - buttons.width, y: height - buttons.height, width: buttons.width, height: buttons.height),
                          height: height)
        }
        let words = field(max(0, width - margin * 2))
        let top: CGFloat = 12
        // The first control's words stand on the words' edge when no + stands before it (each
        // has 8 inside).
        let lead = attach.width > 0 ? inset + attach.width : margin - 8
        let room = max(0, width - lead - inset - buttons.width)
        let chips = controls(room)
        let row = max(attach.height, buttons.height, chips.height)
        let y = top + words.height + 2
        return Frames(attach: CGRect(x: inset, y: y + (row - attach.height) / 2, width: attach.width, height: attach.height),
                      field: CGRect(x: margin, y: top, width: max(0, width - margin * 2), height: words.height),
                      controls: CGRect(x: lead, y: y + (row - chips.height) / 2, width: room, height: chips.height),
                      buttons: CGRect(x: width - inset - buttons.width, y: y + (row - buttons.height) / 2, width: buttons.width,
                                      height: buttons.height),
                      height: y + row)
    }

    private func frames(width: CGFloat, _ parts: Subviews) -> Frames {
        guard parts.count == 4 else { return Frames(attach: .zero, field: .zero, controls: .zero, buttons: .zero, height: 0) }
        return Self.frames(lined: lined, inset: inset, width: width,
                           attach: parts[0].sizeThatFits(.unspecified), buttons: parts[3].sizeThatFits(.unspecified),
                           controls: { parts[2].sizeThatFits(ProposedViewSize(width: $0, height: nil)) },
                           field: { parts[1].sizeThatFits(ProposedViewSize(width: $0, height: nil)) })
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: 320, height: 44)).width
        return CGSize(width: width, height: frames(width: width, subviews).height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 4 else { return }
        let f = frames(width: bounds.width, subviews)
        for (part, frame) in zip(subviews, [f.attach, f.field, f.controls, f.buttons]) {
            part.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), anchor: .topLeading,
                       proposal: ProposedViewSize(width: frame.width, height: frame.height))
        }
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
