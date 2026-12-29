import SwiftUI

extension AppModel {
    /// The sign-in a thread's last error asks for, where its computer opens one when asked.
    func offeredSignIn(_ t: ThreadSummary) -> TurnSignIn? {
        guard let offer = t.signIn, serves(.turnSignIn, on: t.id), serves(.agentSignIn, on: t.id) else { return nil }
        return offer
    }
}

/// Under a turn that failed because its agent isn't signed in: the computer's own button for it.
/// The sign-in opens there, where it's finished.
struct TurnSignInRow: View {
    var threadID: String
    var offer: TurnSignIn
    @Environment(AppModel.self) private var model
    @State private var asking = false
    @State private var opened = false
    @State private var refused: String?

    private var computer: String { model.link(for: threadID)?.name ?? "your computer" }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button(action: ask) {
                Text(opened ? "Open again" : offer.label)
                    .font(.ui(.subheadline).weight(.semibold))
                    .foregroundStyle(Trek.foreground)
                    .padding(.horizontal, 16)
                    .frame(minHeight: 44)
                    .background(Trek.surface, in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous).strokeBorder(Trek.foreground.opacity(0.18), lineWidth: 1))
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(asking)
            .opacity(asking ? 0.5 : 1)
            .accessibilityIdentifier("turn-sign-in")
            if let refused {
                Text(refused).foregroundStyle(Trek.failed)
            } else if opened {
                Text("Finish signing in on \(computer).").foregroundStyle(Trek.muted)
            }
        }
        .font(.ui(.footnote))
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.top, 2)
    }

    private func ask() {
        guard let link = model.link(for: threadID) else { return }
        asking = true
        refused = nil
        model.request(.agentSignIn(agent: offer.agent), on: link) { reply in
            asking = false
            switch reply {
            case .ack: opened = true
            case .error(_, _, let why): refused = why
            default: break
            }
        }
    }
}
