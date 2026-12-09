#if DEBUG
import SwiftUI

/// Debug builds only (`-TrekGallery YES -TrekGalleryPage activity`, `-TrekActivityState <name>`
/// for one state): the Live Activity's own views in every state, as the Lock Screen card and the
/// Dynamic Island's compact, minimal and expanded shapes, for screenshots and design review. A
/// simulator doesn't draw a Live Activity in its island, and a screenshot leaves the island out.
struct ActivityGallery: View {
    static let names = ["working", "steps", "asking", "ask", "background", "done", "failed", "stale",
                        "threads1", "threads2", "threads3", "threads3ask", "threads5"]

    var body: some View {
        let only = UserDefaults.standard.string(forKey: "TrekActivityState")
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                ForEach(Self.names.filter { only == nil || $0 == only }, id: \.self) { name in
                    if let state = Self.state(name) {
                        let stale = name == "stale"
                        VStack(alignment: .leading, spacing: 10) {
                            Text(name.uppercased()).font(.caption2.weight(.semibold)).foregroundStyle(.white.opacity(0.6))
                            HStack(spacing: 14) {
                                compact(state, stale: stale)
                                minimal(state, stale: stale)
                            }
                            expanded(state, stale: stale)
                            ActivityCard(state: state, stale: stale)
                                .background(ActivityInk.ground.opacity(0.94), in: RoundedRectangle(cornerRadius: 24, style: .continuous))
                        }
                    }
                }
            }
            .padding(16)
        }
        .background(LinearGradient(colors: [Color(red: 0.45, green: 0.38, blue: 0.32), Color(red: 0.2, green: 0.18, blue: 0.2)],
                                   startPoint: .top, endPoint: .bottom).ignoresSafeArea())
        .environment(\.colorScheme, .dark)
    }

    static func state(_ name: String) -> TurnState? {
        UserDefaults.standard.set(name, forKey: "TrekActivitySample")
        defer { UserDefaults.standard.removeObject(forKey: "TrekActivitySample") }
        return TurnActivities.sample(.now)
    }

    /// The compact island: leading and trailing either side of the camera.
    private func compact(_ s: TurnState, stale: Bool) -> some View {
        HStack(spacing: 0) {
            ActivityRing(state: s, stale: stale, size: 20).frame(width: 36)
            Spacer(minLength: 0)
            ActivityCompactTrailing(state: s, stale: stale).frame(width: 52, alignment: .trailing)
        }
        .padding(.horizontal, 8)
        .frame(width: 250, height: 37)
        .background(.black, in: Capsule())
        .overlay(Capsule().fill(Color(white: 0.06)).frame(width: 120, height: 37))
    }

    private func minimal(_ s: TurnState, stale: Bool) -> some View {
        ActivityRing(state: s, stale: stale, size: 20)
            .frame(width: 37, height: 37)
            .background(.black, in: Circle())
    }

    /// The expanded island: leading, center and trailing at the top, the bottom under them.
    private func expanded(_ s: TurnState, stale: Bool) -> some View {
        VStack(spacing: 4) {
            if s.isList {
                ActivityTally(state: s, stale: stale).padding(.bottom, 6)
            } else {
                HStack(alignment: .top, spacing: 8) {
                    ActivityRing(state: s, stale: stale, size: 40).padding(.leading, 4).padding(.top, 4)
                    ActivityQuietLine(state: s, stale: stale).padding(.top, 6)
                    ActivityElapsed(state: s, stale: stale).font(.caption.weight(.medium)).padding(.trailing, 4).padding(.top, 6)
                }
            }
            ActivityExpandedBottom(state: s, stale: stale)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 14)
        .frame(maxWidth: .infinity)
        .background(.black, in: RoundedRectangle(cornerRadius: 44, style: .continuous))
    }
}
#endif
