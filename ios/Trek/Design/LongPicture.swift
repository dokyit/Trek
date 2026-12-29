import SwiftUI
import UIKit

/// A picture too tall to be read whole at the height an answer or a note shows one: a page's
/// full-length screenshot, not a phone's screen. What's shown of it is its top, and opened it's as
/// wide as the screen and scrolls. The same rule as the Mac's (`long_picture.rs`).
nonisolated enum LongPicture {
    /// This many times as tall as it's wide: more than any phone's screen (a folded one's is 2.57).
    static let ratio: CGFloat = 2.6
    /// One with fewer pixels across isn't blown up to the column's width: a ruler, a rule, or a
    /// long picture an older Trek sent as a sliver.
    static let narrowest: CGFloat = 240

    static func isLong(_ size: CGSize) -> Bool {
        size.width >= narrowest && size.height > size.width * ratio
    }

    /// What the Mac sends of one.
    enum Part: String, Sendable {
        /// Its top, as tall as it's wide.
        case top
        /// All of it, its width kept for as long as it isn't too much to send.
        case whole
    }

    /// The box a picture is drawn in, in a column `width` wide: all of it, no taller than
    /// `tallest`, or of a long one its top, as wide as it may be (a point a pixel at most) and
    /// never taller than that.
    static func box(_ size: CGSize, long: Bool, width: CGFloat, tallest: CGFloat) -> CGSize {
        guard size.width > 0, size.height > 0, width > 0 else { return .zero }
        if long {
            let w = min(width, size.width)
            return CGSize(width: w, height: min(w, tallest))
        }
        let k = min(width / size.width, tallest / size.height)
        return CGSize(width: size.width * k, height: size.height * k)
    }

    /// How big one is drawn in the viewer, `bounds` large: as wide as that, or a point a pixel
    /// where that's less (a phone's page on an iPad).
    static func open(_ size: CGSize, in bounds: CGSize) -> CGSize {
        guard size.width > 0 else { return bounds }
        let w = min(bounds.width, max(size.width, narrowest))
        return CGSize(width: w, height: w * size.height / size.width)
    }
}

/// A picture come from the Mac or the web, as an answer and a note show it: the corners and the
/// border are the picture's, whatever its proportions. A long one's top fades out where it's cut.
struct ShownPicture: View {
    var image: UIImage
    var long: Bool
    var tallest: CGFloat

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous) }

    var body: some View {
        Box(size: image.size, long: long, tallest: tallest) {
            // The box has its proportions, or a long one's width: filling it cuts only the foot.
            Color.clear
                .overlay(alignment: .top) { Image(uiImage: image).resizable().scaledToFill().allowsHitTesting(false) }
                .clipped()
                .mask {
                    if long {
                        LinearGradient(stops: [.init(color: .black, location: 0.72), .init(color: .black.opacity(0.12), location: 1)],
                                       startPoint: .top, endPoint: .bottom)
                    } else {
                        Color.black
                    }
                }
                .overlay(alignment: .bottom) { if long { SeeAll() } }
        }
        .clipShape(shape)
        .overlay(shape.strokeBorder(Trek.border, lineWidth: 0.5))
        // What's cut off isn't there to tap, or for VoiceOver's outline.
        .contentShape([.interaction, .accessibility], shape)
    }

    /// There's more than shows.
    private struct SeeAll: View {
        var body: some View {
            Label("See all", systemImage: "arrow.down")
                .labelStyle(.titleAndIcon)
                .font(.ui(.footnote).weight(.medium))
                .imageScale(.small)
                .foregroundStyle(Trek.foreground)
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(Trek.surface, in: .capsule)
                .overlay(Capsule().strokeBorder(Trek.border, lineWidth: 0.5))
                .padding(.bottom, 12)
                // The picture's label and hint say it.
                .accessibilityHidden(true)
        }
    }

    /// `LongPicture.box` in the width there is, whatever height it's offered: measured with no
    /// limit it's the same as laid out, and it never gives way to the text beside it.
    private struct Box: Layout {
        var size: CGSize
        var long: Bool
        var tallest: CGFloat

        func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
            LongPicture.box(size, long: long, width: proposal.width ?? size.width, tallest: tallest)
        }

        func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
            for view in subviews { view.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size)) }
        }
    }
}

extension View {
    /// What VoiceOver says of a picture that opens full screen: of a long one, that this is only
    /// its top.
    func pictureAccessibility(_ label: String, long: Bool, opens: Bool) -> some View {
        accessibilityElement(children: .ignore)
            .accessibilityAddTraits(.isButton)
            .accessibilityLabel(long ? "\(label), long picture" : label)
            .accessibilityHint(!opens ? "" : long ? "Only its top shows here. Opens all of it full screen." : "Opens it full screen")
    }
}

extension UIWindow {
    /// The window in front: what says where the safe area is before a view is in one.
    static var front: UIWindow? {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        return windows.first(where: \.isKeyWindow) ?? windows.first
    }
}
