import SwiftUI

/// A page's stand-in for what it asked a machine for, that never turns for ever: `MachineWaiting`
/// ("Asking your Mac…") while the ask is under way or the machine is away, and once the ask
/// failed (the machine didn't answer in time, the connection dropped) why, with Try again.
struct MachineAsk: View {
    var link: HostLink?
    var asking: String
    /// Which ask this page waits for (`HostLink.unanswered`).
    var ask: HostLink.Ask
    /// Asks again.
    var retry: () -> Void

    /// Why the ask failed, while the machine is connected (offline, the page says when it will
    /// show and asks again by itself once it's back).
    private var failure: String? {
        guard let link, link.connection == .connected else { return nil }
        return link.unanswered[ask]
    }

    var body: some View {
        if let failure {
            HStack(spacing: 10) {
                Image(systemName: "wifi.exclamationmark").foregroundStyle(Trek.caution)
                Text(failure)
                    .foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                Button("Try again", action: retry)
                    .font(.ui(.subheadline).weight(.semibold))
                    .buttonStyle(.glass)
            }
            .accessibilityElement(children: .combine)
        } else {
            MachineWaiting(link: link, asking: asking)
        }
    }
}
