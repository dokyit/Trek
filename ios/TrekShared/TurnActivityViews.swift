import AppIntents
import SwiftUI

// The Live Activity's views, as the widget extension draws them on the Lock Screen and in the
// Dynamic Island (ios/TrekActivity/TurnActivityWidget.swift places them), and as the app's debug
// gallery draws them side by side (`-TrekGallery YES -TrekGalleryPage activity`). This folder is
// compiled into both.
//
// The Lock Screen card and the Dynamic Island. Both are always on a dark ground, so the palette
// here is Night's (docs/COLOUR.md). iOS keeps the app from running for long once it's left, so a
// card that has gone stale says so rather than go on looking live.
//
// One idea runs through every size: the ring is the turn. Blue while it works (filling as its
// plan's steps get done), an ember disc with a raised hand when it waits on you, emerald and
// closed when it's done, red when it broke. Beside the ring, one line in plain words says what
// it's doing; the thread and its project sit quietly under and over that line.

enum ActivityInk {
    /// Night's window (#0A101C): the card's ground.
    static let ground = Color(red: 0.039, green: 0.063, blue: 0.110)
    /// Night's text (#E3E8F2) and muted text (#8A97B0).
    static let text = Color(red: 0.890, green: 0.910, blue: 0.949)
    static let muted = Color(red: 0.541, green: 0.592, blue: 0.690)
    /// Night's border (#223049): the ring's empty track.
    static let track = Color(red: 0.133, green: 0.188, blue: 0.286)
    /// Night's raised surface (#192336): Deny's fill.
    static let raised = Color(red: 0.098, green: 0.137, blue: 0.212)
    /// Needs you, and only that (#FF7A3D); text on it (#1D1A2C).
    static let ember = Color(red: 1, green: 0.478, blue: 0.239)
    static let onEmber = Color(red: 0.114, green: 0.102, blue: 0.173)
    /// Working (#7DB3FF).
    static let working = Color(red: 0.490, green: 0.702, blue: 1)
    /// Done (#3FCF8E) and failed (#FF5A5F).
    static let done = Color(red: 0.247, green: 0.812, blue: 0.557)
    static let failed = Color(red: 1, green: 0.353, blue: 0.373)
}

typealias TurnState = TurnActivityAttributes.ContentState

extension TurnActivityAttributes.ContentState {
    /// The state's colour; grey once the card can't vouch for it.
    func tint(stale: Bool) -> Color {
        if stale && kind != .finished && kind != .failed { return ActivityInk.muted }
        switch kind {
        case .working, .waiting: return ActivityInk.working
        case .asking: return ActivityInk.ember
        case .finished: return ActivityInk.done
        case .failed: return ActivityInk.failed
        }
    }

    /// The state in a word or two.
    func word(stale: Bool) -> String {
        if stale && kind != .finished && kind != .failed {
            return "Last heard \(heard.formatted(date: .omitted, time: .shortened))"
        }
        switch kind {
        case .working: return "Working"
        case .waiting: return "In the background"
        case .asking: return "Needs you"
        case .finished: return "Done"
        case .failed: return "Failed"
        }
    }

    /// Project and agent: "Trek · Claude Code".
    var whose: String {
        [project, agent].compactMap { $0 }.filter { !$0.isEmpty && $0 != "No project" }.joined(separator: " · ")
    }
}

/// The Lock Screen's: the ring, what it's doing in words, the thread, and the rest quietly.
struct ActivityCard: View {
    var state: TurnState
    var stale: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 14) {
                ActivityRing(state: state, stale: stale, size: 36)
                    .padding(.top, 2)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        ActivityQuietLine(state: state, stale: stale)
                        Spacer(minLength: 4)
                        ActivityElapsed(state: state, stale: stale)
                            .font(.caption.weight(.medium))
                    }
                    ActivityStepAndTitle(state: state, stepFont: .title3.weight(.semibold))
                }
            }
            ActivityFooter(state: state, stale: stale)
                .padding(.leading, 50)
            ActivityAnswer(state: state)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
    }
}

/// "Working · Trek · Claude Code": the state's word in its colour, then whose it is.
struct ActivityQuietLine: View {
    var state: TurnState
    var stale: Bool

    var body: some View {
        let whose = state.whose
        (Text(state.word(stale: stale)).foregroundStyle(state.tint(stale: stale)).fontWeight(.semibold)
            + Text(whose.isEmpty ? "" : "  ·  \(whose)").foregroundStyle(ActivityInk.muted))
            .font(.caption)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// What it's doing (or asking) in plain words, then the thread's title on one quiet line.
struct ActivityStepAndTitle: View {
    var state: TurnState
    var stepFont: Font

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(state.line)
                .font(stepFont)
                .foregroundStyle(ActivityInk.text)
                .lineLimit(2)
                .minimumScaleFactor(0.9)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(state.title)
                .font(.subheadline)
                .foregroundStyle(ActivityInk.muted)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// Under it all: the plan's step when known, a warning if it can't be answered here, and the
/// other threads as dots in their own colours with a few words.
struct ActivityFooter: View {
    var state: TurnState
    var stale: Bool

    var body: some View {
        let steps = state.kind == .working ? state.stepsLine : nil
        let others = stale || state.kind == .finished || state.kind == .failed ? "" : state.others
        if let warning = state.warning {
            Label("Looks destructive: \(warning). Open Trek to read it all.", systemImage: "exclamationmark.triangle.fill")
                .font(.caption)
                .foregroundStyle(ActivityInk.failed)
                .lineLimit(2)
        } else if stale {
            Text("Open Trek for the latest.").font(.caption).foregroundStyle(ActivityInk.muted)
        } else if state.kind == .asking, state.requestID == nil {
            HStack { Text("Open Trek to answer.").font(.caption).foregroundStyle(ActivityInk.muted); Spacer(); ActivityOthersDots(state: state) }
        } else if steps != nil || !others.isEmpty {
            HStack(spacing: 8) {
                if let steps, let fraction = state.fraction {
                    ActivityStepTicks(done: state.stepsDone ?? 0, total: state.steps ?? 0, fraction: fraction)
                    Text(steps).font(.caption.weight(.medium)).monospacedDigit().foregroundStyle(ActivityInk.muted)
                }
                Spacer(minLength: 0)
                ActivityOthersDots(state: state)
            }
        }
    }
}

/// A plan's steps as short ticks: the done ones in working blue.
struct ActivityStepTicks: View {
    var done: Int
    var total: Int
    var fraction: Double

    var body: some View {
        let shown = min(total, 8)
        let lit = total > 8 ? Int((fraction * Double(shown)).rounded()) : done
        HStack(spacing: 3) {
            ForEach(0..<shown, id: \.self) { i in
                Capsule()
                    .fill(i < lit ? ActivityInk.working : ActivityInk.track)
                    .frame(width: 10, height: 3)
            }
        }
        .accessibilityHidden(true)
    }
}

/// The other threads: a dot each (up to four) in their state's colour, then a few words.
struct ActivityOthersDots: View {
    var state: TurnState

    var body: some View {
        let words = state.others
        if !words.isEmpty {
            let colours = Array(repeating: ActivityInk.ember, count: state.otherAsking)
                + Array(repeating: ActivityInk.working, count: state.otherWorking)
                + Array(repeating: ActivityInk.working.opacity(0.45), count: state.otherBackground)
            HStack(spacing: 6) {
                HStack(spacing: 3) {
                    ForEach(Array(colours.prefix(4).enumerated()), id: \.offset) { _, c in
                        Circle().fill(c).frame(width: 6, height: 6)
                    }
                }
                Text(words)
                    .font(.caption)
                    .foregroundStyle(state.otherAsking > 0 ? ActivityInk.ember : ActivityInk.muted)
                    .lineLimit(1)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(words)
        }
    }
}

/// Allow and Deny, when the request can be answered from here.
struct ActivityAnswer: View {
    var state: TurnState

    var body: some View {
        if state.kind == .asking, state.warning == nil, let request = state.requestID {
            HStack(spacing: 8) {
                Button(intent: AnswerAskIntent(thread: state.threadID, request: request, allow: false)) {
                    Text("Deny")
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(ActivityInk.text)
                        .frame(maxWidth: .infinity, minHeight: 36)
                        .background(ActivityInk.raised, in: Capsule())
                }
                .buttonStyle(.plain)
                Button(intent: AnswerAskIntent(thread: state.threadID, request: request, allow: true)) {
                    Text("Allow")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(ActivityInk.onEmber)
                        .frame(maxWidth: .infinity, minHeight: 36)
                        .background(ActivityInk.ember, in: Capsule())
                }
                .buttonStyle(.plain)
            }
        }
    }
}

/// The turn as a ring. Working: a blue arc on its track, as long as the plan's share done (a
/// short arc when there's no plan). In the background: the track dashed in blue. Waiting on
/// you: an ember disc with a raised hand. Done: closed in emerald with a tick. Failed: closed in
/// red with a bang. Grey once stale.
struct ActivityRing: View {
    var state: TurnState
    var stale: Bool
    var size: CGFloat

    var body: some View {
        let tint = state.tint(stale: stale)
        let line = max(2, size * 0.11)
        ZStack {
            switch state.kind {
            case .asking where !stale:
                Circle().fill(tint)
                Image(systemName: "hand.raised.fill")
                    .resizable()
                    .scaledToFit()
                    .frame(width: size * 0.48, height: size * 0.48)
                    .foregroundStyle(ActivityInk.onEmber)
            case .finished, .failed:
                Circle().strokeBorder(tint, lineWidth: line)
                Image(systemName: state.kind == .finished ? "checkmark" : "exclamationmark")
                    .resizable()
                    .scaledToFit()
                    .fontWeight(.bold)
                    .frame(width: size * 0.4, height: size * 0.4)
                    .foregroundStyle(tint)
            case .waiting:
                Circle()
                    .inset(by: line / 2)
                    .stroke(tint, style: StrokeStyle(lineWidth: line, lineCap: .round, dash: [0.1, line * 1.9]))
            default:
                Circle().inset(by: line / 2).stroke(ActivityInk.track, lineWidth: line)
                Circle()
                    .inset(by: line / 2)
                    .trim(from: 0, to: stale ? 1 : max(0.06, state.fraction ?? 0.28))
                    .stroke(tint, style: StrokeStyle(lineWidth: line, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
        }
        .frame(width: size, height: size)
        .accessibilityElement()
        .accessibilityLabel(state.word(stale: stale))
    }
}

/// How long the turn has run, ticking by itself, quiet beside the words. Nothing to count once
/// it's over or while it waits on you.
struct ActivityElapsed: View {
    var state: TurnState
    var stale: Bool

    var body: some View {
        if !stale, state.kind == .working || state.kind == .waiting, let since = state.since {
            Text(timerInterval: since...Date.distantFuture, countsDown: false)
                .monospacedDigit()
                .multilineTextAlignment(.trailing)
                .foregroundStyle(ActivityInk.muted)
                .frame(maxWidth: 60, alignment: .trailing)
        }
    }
}

/// Beside the camera: the plan's step ("3/5") when known, else how long; how many wait on you;
/// a tick or a bang once it's over.
struct ActivityCompactTrailing: View {
    var state: TurnState
    var stale: Bool

    var body: some View {
        if stale {
            Image(systemName: "clock").foregroundStyle(ActivityInk.muted).accessibilityLabel("Last heard a while ago")
        } else {
            switch state.kind {
            case .asking:
                Text(state.requestID != nil ? "Allow?" : "\(max(state.waitingOnYou, 1))")
                    .font(.caption.weight(.semibold))
                    .monospacedDigit()
                    .foregroundStyle(ActivityInk.ember)
                    .accessibilityLabel("\(max(state.waitingOnYou, 1)) waiting on you")
            case .finished:
                Image(systemName: "checkmark").fontWeight(.bold).foregroundStyle(ActivityInk.done).accessibilityLabel("Done")
            case .failed:
                Image(systemName: "exclamationmark").fontWeight(.bold).foregroundStyle(ActivityInk.failed).accessibilityLabel("Failed")
            case .working, .waiting:
                if let steps = state.steps, steps > 1, let done = state.stepsDone {
                    Text("\(min(done + 1, steps))/\(steps)")
                        .font(.caption.weight(.medium))
                        .monospacedDigit()
                        .foregroundStyle(ActivityInk.text)
                        .accessibilityLabel("Step \(min(done + 1, steps)) of \(steps)")
                } else if let since = state.since {
                    Text(timerInterval: since...Date.distantFuture, countsDown: false)
                        .font(.caption.weight(.medium))
                        .monospacedDigit()
                        .multilineTextAlignment(.trailing)
                        .foregroundStyle(ActivityInk.text.opacity(0.8))
                        .frame(maxWidth: 44)
                } else {
                    Image(systemName: "ellipsis").foregroundStyle(ActivityInk.working).accessibilityLabel("Working")
                }
            }
        }
    }
}

/// The expanded island's lower part: the step, the thread, the plan and the others, the buttons.
struct ActivityExpandedBottom: View {
    var state: TurnActivityAttributes.ContentState
    var stale: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ActivityStepAndTitle(state: state, stepFont: .headline)
            ActivityFooter(state: state, stale: stale)
            ActivityAnswer(state: state)
        }
        .padding(.horizontal, 4)
        .padding(.top, 2)
    }
}
