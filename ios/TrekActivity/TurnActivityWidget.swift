import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

// The Lock Screen card and the Dynamic Island. Both are always on a dark ground, so the palette
// here is Night's (docs/COLOUR.md). iOS keeps the app from running for long once it's left, so a
// card that has gone stale says so rather than go on looking live.
//
// One idea runs through every size: the ring is the turn. Blue while it works (filling as its
// plan's steps get done), an ember disc with a raised hand when it waits on you, emerald and
// closed when it's done, red when it broke. Beside the ring, one line in plain words says what
// it's doing; the thread and its project sit quietly under and over that line.

private enum Ink {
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

private typealias State = TurnActivityAttributes.ContentState

private extension State {
    /// The state's colour; grey once the card can't vouch for it.
    func tint(stale: Bool) -> Color {
        if stale && kind != .finished && kind != .failed { return Ink.muted }
        switch kind {
        case .working, .waiting: return Ink.working
        case .asking: return Ink.ember
        case .finished: return Ink.done
        case .failed: return Ink.failed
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
        [project, agent].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

struct TurnActivityWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: TurnActivityAttributes.self) { context in
            TurnCard(state: context.state, stale: context.isStale)
                .activityBackgroundTint(Ink.ground.opacity(0.94))
                .activitySystemActionForegroundColor(Ink.text)
                .widgetURL(context.state.link)
        } dynamicIsland: { context in
            let state = context.state
            let stale = context.isStale
            return DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    TurnRing(state: state, stale: stale, size: 40)
                        .padding(.leading, 4)
                        .padding(.top, 4)
                }
                DynamicIslandExpandedRegion(.trailing) {
                    Elapsed(state: state, stale: stale)
                        .font(.caption.weight(.medium))
                        .padding(.trailing, 4)
                        .padding(.top, 6)
                }
                DynamicIslandExpandedRegion(.center) {
                    QuietLine(state: state, stale: stale)
                        .padding(.top, 6)
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(alignment: .leading, spacing: 8) {
                        StepAndTitle(state: state, stepFont: .headline)
                        Footer(state: state, stale: stale)
                        Answer(state: state)
                    }
                    .padding(.horizontal, 4)
                    .padding(.top, 2)
                }
            } compactLeading: {
                TurnRing(state: state, stale: stale, size: 20)
            } compactTrailing: {
                CompactTrailing(state: state, stale: stale)
            } minimal: {
                TurnRing(state: state, stale: stale, size: 20)
            }
            .widgetURL(state.link)
            .keylineTint(state.tint(stale: stale))
        }
    }
}

/// The Lock Screen's: the ring, what it's doing in words, the thread, and the rest quietly.
private struct TurnCard: View {
    var state: State
    var stale: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 14) {
                TurnRing(state: state, stale: stale, size: 36)
                    .padding(.top, 2)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        QuietLine(state: state, stale: stale)
                        Spacer(minLength: 4)
                        Elapsed(state: state, stale: stale)
                            .font(.caption.weight(.medium))
                    }
                    StepAndTitle(state: state, stepFont: .title3.weight(.semibold))
                }
            }
            Footer(state: state, stale: stale)
                .padding(.leading, 50)
            Answer(state: state)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
    }
}

/// "Working · Trek · Claude Code": the state's word in its colour, then whose it is.
private struct QuietLine: View {
    var state: State
    var stale: Bool

    var body: some View {
        let whose = state.whose
        (Text(state.word(stale: stale)).foregroundStyle(state.tint(stale: stale)).fontWeight(.semibold)
            + Text(whose.isEmpty ? "" : "  ·  \(whose)").foregroundStyle(Ink.muted))
            .font(.caption)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// What it's doing (or asking) in plain words, then the thread's title on one quiet line.
private struct StepAndTitle: View {
    var state: State
    var stepFont: Font

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(state.line)
                .font(stepFont)
                .foregroundStyle(Ink.text)
                .lineLimit(2)
                .minimumScaleFactor(0.9)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(state.title)
                .font(.subheadline)
                .foregroundStyle(Ink.muted)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// Under it all: the plan's step when known, a warning if it can't be answered here, and the
/// other threads as dots in their own colours with a few words.
private struct Footer: View {
    var state: State
    var stale: Bool

    var body: some View {
        let steps = state.kind == .working ? state.stepsLine : nil
        let others = stale || state.kind == .finished || state.kind == .failed ? "" : state.others
        if let warning = state.warning {
            Label("Looks destructive: \(warning). Open Trek to read it all.", systemImage: "exclamationmark.triangle.fill")
                .font(.caption)
                .foregroundStyle(Ink.failed)
                .lineLimit(2)
        } else if stale {
            Text("Open Trek for the latest.").font(.caption).foregroundStyle(Ink.muted)
        } else if state.kind == .asking, state.requestID == nil {
            HStack { Text("Open Trek to answer.").font(.caption).foregroundStyle(Ink.muted); Spacer(); OthersDots(state: state) }
        } else if steps != nil || !others.isEmpty {
            HStack(spacing: 8) {
                if let steps, let fraction = state.fraction {
                    StepTicks(done: state.stepsDone ?? 0, total: state.steps ?? 0, fraction: fraction)
                    Text(steps).font(.caption.weight(.medium)).monospacedDigit().foregroundStyle(Ink.muted)
                }
                Spacer(minLength: 0)
                OthersDots(state: state)
            }
        }
    }
}

/// A plan's steps as short ticks: the done ones in working blue.
private struct StepTicks: View {
    var done: Int
    var total: Int
    var fraction: Double

    var body: some View {
        let shown = min(total, 8)
        let lit = total > 8 ? Int((fraction * Double(shown)).rounded()) : done
        HStack(spacing: 3) {
            ForEach(0..<shown, id: \.self) { i in
                Capsule()
                    .fill(i < lit ? Ink.working : Ink.track)
                    .frame(width: 10, height: 3)
            }
        }
        .accessibilityHidden(true)
    }
}

/// The other threads: a dot each (up to four) in their state's colour, then a few words.
private struct OthersDots: View {
    var state: State

    var body: some View {
        let words = state.others
        if !words.isEmpty {
            let colours = Array(repeating: Ink.ember, count: state.otherAsking)
                + Array(repeating: Ink.working, count: state.otherWorking)
                + Array(repeating: Ink.working.opacity(0.45), count: state.otherBackground)
            HStack(spacing: 6) {
                HStack(spacing: 3) {
                    ForEach(Array(colours.prefix(4).enumerated()), id: \.offset) { _, c in
                        Circle().fill(c).frame(width: 6, height: 6)
                    }
                }
                Text(words)
                    .font(.caption)
                    .foregroundStyle(state.otherAsking > 0 ? Ink.ember : Ink.muted)
                    .lineLimit(1)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(words)
        }
    }
}

/// Allow and Deny, when the request can be answered from here.
private struct Answer: View {
    var state: State

    var body: some View {
        if state.kind == .asking, state.warning == nil, let request = state.requestID {
            HStack(spacing: 8) {
                Button(intent: AnswerAskIntent(thread: state.threadID, request: request, allow: false)) {
                    Text("Deny")
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(Ink.text)
                        .frame(maxWidth: .infinity, minHeight: 36)
                        .background(Ink.raised, in: Capsule())
                }
                .buttonStyle(.plain)
                Button(intent: AnswerAskIntent(thread: state.threadID, request: request, allow: true)) {
                    Text("Allow")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Ink.onEmber)
                        .frame(maxWidth: .infinity, minHeight: 36)
                        .background(Ink.ember, in: Capsule())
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
private struct TurnRing: View {
    var state: State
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
                    .foregroundStyle(Ink.onEmber)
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
                Circle().inset(by: line / 2).stroke(Ink.track, lineWidth: line)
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
private struct Elapsed: View {
    var state: State
    var stale: Bool

    var body: some View {
        if !stale, state.kind == .working || state.kind == .waiting, let since = state.since {
            Text(timerInterval: since...Date.distantFuture, countsDown: false)
                .monospacedDigit()
                .multilineTextAlignment(.trailing)
                .foregroundStyle(Ink.muted)
                .frame(maxWidth: 60, alignment: .trailing)
        }
    }
}

/// Beside the camera: the plan's step ("3/5") when known, else how long; how many wait on you;
/// a tick or a bang once it's over.
private struct CompactTrailing: View {
    var state: State
    var stale: Bool

    var body: some View {
        if stale {
            Image(systemName: "clock").foregroundStyle(Ink.muted).accessibilityLabel("Last heard a while ago")
        } else {
            switch state.kind {
            case .asking:
                Text(state.waitingOnYou > 1 ? "\(state.waitingOnYou)" : "You")
                    .font(.caption.weight(.semibold))
                    .monospacedDigit()
                    .foregroundStyle(Ink.ember)
                    .accessibilityLabel("\(max(state.waitingOnYou, 1)) waiting on you")
            case .finished:
                Image(systemName: "checkmark").fontWeight(.bold).foregroundStyle(Ink.done).accessibilityLabel("Done")
            case .failed:
                Image(systemName: "exclamationmark").fontWeight(.bold).foregroundStyle(Ink.failed).accessibilityLabel("Failed")
            case .working, .waiting:
                if let steps = state.steps, steps > 1, let done = state.stepsDone {
                    Text("\(min(done + 1, steps))/\(steps)")
                        .font(.caption.weight(.medium))
                        .monospacedDigit()
                        .foregroundStyle(Ink.text)
                        .accessibilityLabel("Step \(min(done + 1, steps)) of \(steps)")
                } else if let since = state.since {
                    Text(timerInterval: since...Date.distantFuture, countsDown: false)
                        .font(.caption.weight(.medium))
                        .monospacedDigit()
                        .multilineTextAlignment(.trailing)
                        .foregroundStyle(Ink.text.opacity(0.8))
                        .frame(maxWidth: 44)
                } else {
                    Image(systemName: "ellipsis").foregroundStyle(Ink.working).accessibilityLabel("Working")
                }
            }
        }
    }
}
