import SwiftUI

// Giving an agent the secret it asked for (docs/MOBILE.md, "A secret from another computer").

extension AppModel {
    /// The secret `tid`'s composer stands under: its own thread's, or the sub-agent's whose
    /// request is pinned there.
    func secretUp(over tid: String) -> SecretAsk? {
        secretAsker(over: tid)?.secret
    }

    /// The thread asking for it: `tid`'s own, or that sub-agent's.
    private func secretAsker(over tid: String) -> ThreadSummary? {
        guard let t = thread(tid) else { return nil }
        return t.secret != nil ? t : t.needsThread.flatMap { thread($0) }.flatMap { $0.secret == nil ? nil : $0 }
    }

    /// What the message box says under that card, the thread's own or its sub-agent's: nothing
    /// typed there goes (`secretHold`). Nil with none up.
    func secretNote(over tid: String) -> ReplyNote? {
        guard let asker = secretAsker(over: tid), let ask = asker.secret else { return nil }
        return takesSecret(ask, in: asker.id) ? .secretInCard : .held
    }

    /// What's said when words for `tid` are held back under that card; nil with none up.
    func secretHold(over tid: String) -> String? {
        guard let asker = secretAsker(over: tid), let ask = asker.secret else { return nil }
        return takesSecret(ask, in: asker.id) ? SecretWords.inCard : SecretWords.noMessage(ask.name, agent: asker.agent.name)
    }

    /// Why `message` can't go: it puts words in a thread that waits for a secret, which may be the
    /// secret itself, typed in the wrong place. The Mac holds the same back (`asks_for_secret`),
    /// but not in the thread above a sub-agent that asks, whose message box is under the card too;
    /// and a Trek too old to would put it in the conversation.
    func heldForSecret(_ message: ClientMessage) -> String? {
        let tid: String
        switch message {
        case .send(let id, _, _, _, _), .sendConsult(let id, _, _, _, _, _): tid = id
        case .queueAction(let id, _, _, _, let edit) where edit != nil: tid = id
        case .answer(let id, _, .plan(_, let feedback)) where !(feedback ?? "").isEmpty: tid = id
        default: return nil
        }
        return secretHold(over: tid)
    }

    /// The card for `ask` can be answered here, if only to say no.
    func takesSecret(_ ask: SecretAsk, in tid: String) -> Bool {
        !ask.requestId.isEmpty && serves(.secretAnswer, on: tid)
    }

    /// `value` nil: "Don't give it". It goes now or not at all: what couldn't go stays in the
    /// card's field, and nothing waits to be sent later.
    func answerSecret(_ entry: SecretEntry, _ ask: SecretAsk, in tid: String, declined: Bool) {
        let key = entry.request
        guard let link = link(for: tid), link.connection == .connected else { return }
        if declined {
            guard entry.decline() else { return }
        } else {
            // Nobody has said yes to this agent's provider yet: asked first, the field as it is.
            guard !entry.isEmpty, mayShare(with: sharingRecipient(thread: tid), on: link, then: { [weak self, weak entry] in
                guard let entry, entry.request == key else { return }
                self?.answerSecret(entry, ask, in: tid, declined: false)
            }) else { return }
        }
        let tidyClipboard = entry.clipboardTidy()
        let value = declined ? nil : entry.send()
        guard declined || value != nil else { return }
        // Typed into a message box first, as it was: it mustn't go from there later by accident.
        if let typed = value?.reveal() {
            for c in composers.values where c.draft.trimmingCharacters(in: .whitespacesAndNewlines) == typed {
                c.put(Quote.prepend(c.quotes, ""))
            }
        }
        let machine = link.name
        request(.answer(threadId: tid, requestId: ask.requestId, response: .secret(value))) { [weak self, weak entry] reply in
            var refused = false
            if case .error = reply { refused = true }
            if !declined, !refused { tidyClipboard() }
            // It couldn't be saved there, and the request is over: said here, as the card goes.
            if case .error(_, .hostError, let text) = reply {
                if let entry, entry.request == key { entry.forget(); entry.failed(text) }
                self?.show(text, error: true)
                return
            }
            // Another request's card by now: this one's answer has nothing to change there.
            guard let entry, entry.request == key else { return }
            guard case .error(_, let code, let text) = reply else {
                entry.taken(declined: declined)
                let words = declined ? SecretWords.notGiven(ask.name) : SecretWords.given(ask.name)
                AccessibilityNotification.Announcement(words).post()
                return
            }
            switch code {
            case .conflict:
                entry.forget()
                self?.show("\(ask.name) was answered already, so yours wasn’t used.")
                entry.failed("It was answered already.")
            case .dropped, .timedOut:
                entry.failed("\(machine) didn’t say it arrived. If it still asks, send it again.")
            default:
                entry.failed(text)
            }
        }
    }
}
