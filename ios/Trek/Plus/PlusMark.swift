import SwiftUI

/// On something Trek Plus gives, where a user without it can see it: the same small mark on a
/// model, a computer, a theme or a setting. What it's on opens the paywall at that feature.
struct PlusMark: View {
    var body: some View {
        Text("Plus")
            .font(.ui(size: 10, weight: .semibold, relativeTo: .caption2))
            .foregroundStyle(Trek.foreground.opacity(0.75))
            .padding(.horizontal, 6)
            .padding(.vertical, 2.5)
            .background(Trek.surface, in: Capsule())
            .overlay(Capsule().strokeBorder(Trek.foreground.opacity(0.22), lineWidth: 0.75))
            .fixedSize()
            .barText()
            .accessibilityLabel("Trek Plus")
    }
}

extension View {
    /// `PlusMark` at the end of a setting's row, while the user hasn't the feature.
    @ViewBuilder func marksPlus(_ locked: Bool) -> some View {
        if locked {
            HStack(spacing: 8) {
                self
                Spacer(minLength: 4)
                PlusMark()
            }
            .accessibilityElement(children: .combine)
        } else {
            self
        }
    }
}

/// One quiet line that something here comes with Trek Plus; a tap opens the paywall at it.
struct PlusRow: View {
    var feature: PlusFeature
    var words: String
    @Environment(AppModel.self) private var model

    var body: some View {
        Button { model.askForPlus(feature) } label: {
            HStack(spacing: 7) {
                Image(symbol: feature.symbol).font(.system(size: 12, weight: .medium))
                    .accessibilityHidden(true)
                Text(words)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                Image(systemName: "chevron.right").font(.system(size: 9, weight: .bold)).opacity(0.7)
                    .accessibilityHidden(true)
            }
            .font(.ui(.footnote))
            .foregroundStyle(Trek.muted)
            .frame(minHeight: ControlLook.touch)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("plus-row-\(feature.rawValue)")
    }
}

/// Where the transcript of a thread on this phone says, once, that opening links comes with Plus.
nonisolated enum LinkNote {
    /// The end of the first turn that answered a message with a link in it and read no page: the
    /// row goes under it. Nil when there's none, or the turn hasn't finished.
    static func turn(_ blocks: [Block]) -> String? {
        var waiting = false
        for b in blocks {
            switch b.kind {
            case .user(let text, _, _, _): waiting = b.isPrompt && PhoneTools.hasLink(text)
            case .group(let items):
                if items.contains(where: { if case .tool(let c) = $0.body { c.tool == .web } else { false } }) { waiting = false }
            case .turnEnd: if waiting { return b.id }
            default: break
            }
        }
        return nil
    }
}
