import ActivityKit
import SwiftUI
import WidgetKit

// The Lock Screen card and the Dynamic Island: where iOS puts the views of
// TrekShared/TurnActivityViews.swift (which says what they show, and why they look as they do).

struct TurnActivityWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: TurnActivityAttributes.self) { context in
            ActivityCard(state: context.state, stale: context.isStale)
                .activityBackgroundTint(ActivityInk.ground.opacity(0.94))
                .activitySystemActionForegroundColor(ActivityInk.text)
                .widgetURL(context.state.link)
        } dynamicIsland: { context in
            let state = context.state
            let stale = context.isStale
            return DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    ActivityRing(state: state, stale: stale, size: 40)
                        .padding(.leading, 4)
                        .padding(.top, 4)
                }
                DynamicIslandExpandedRegion(.trailing) {
                    ActivityElapsed(state: state, stale: stale)
                        .font(.caption.weight(.medium))
                        .padding(.trailing, 4)
                        .padding(.top, 6)
                }
                DynamicIslandExpandedRegion(.center) {
                    ActivityQuietLine(state: state, stale: stale)
                        .padding(.top, 6)
                }
                DynamicIslandExpandedRegion(.bottom) {
                    ActivityExpandedBottom(state: state, stale: stale)
                }
            } compactLeading: {
                ActivityRing(state: state, stale: stale, size: 20)
            } compactTrailing: {
                ActivityCompactTrailing(state: state, stale: stale)
            } minimal: {
                ActivityRing(state: state, stale: stale, size: 20)
            }
            .widgetURL(state.link)
            .keylineTint(state.tint(stale: stale))
        }
    }
}

