import Foundation

// A message whose computer didn't answer. It stays in its composer, which says why it didn't go;
// woken from there, it goes once by itself when the computer is back.

/// Send was tapped on a message its computer couldn't be reached for.
struct HeldSend {
    enum Stage: Equatable {
        /// It hasn't gone, and nothing will send it by itself.
        case asked
        /// Its computer is being woken since then (`AppModel.now`): it goes once that one is back.
        case waking(since: TimeInterval)
        /// Waking it didn't work: why, when every computer asked refused. Nothing sends it any more.
        case failed(why: String?)

        var isWaking: Bool { if case .waking = self { true } else { false } }
    }

    var stage: Stage
    /// What goes, as it was then: the words, and the photos and files by id.
    private var text: String
    private var photos: [UUID]
    private var files: [PickedFile.ID]
    /// Sends what's in the composer, as a tap on Send does.
    var go: () -> Void

    init(_ stage: Stage, _ composer: ComposerState, go: @escaping () -> Void) {
        self.stage = stage
        text = Self.words(composer)
        photos = composer.photos.map(\.id)
        files = composer.files.map(\.id)
        self.go = go
    }

    /// The composer still holds just what was to go.
    func isStill(_ composer: ComposerState) -> Bool {
        text == Self.words(composer) && photos == composer.photos.map(\.id) && files == composer.files.map(\.id)
    }

    /// With the words of answers that go ahead of it.
    static func words(_ composer: ComposerState) -> String { composer.unsent.trimmingCharacters(in: .whitespacesAndNewlines) }

    // MARK: Words

    /// What its notice says: `strong` goes before the rest, in the ink.
    struct Words: Equatable {
        var title: String
        var strong: String?
        var text: String
    }

    func words(_ link: HostLink) -> Words {
        let name = link.name
        switch stage {
        case .asked:
            let kept = "Your message hasn't been sent. It's still in the box."
            // Asleep only when it said so itself. One that pauses only somebody at it brings back.
            if let at = link.sleptAt {
                let key = link.pauses ? "Press a key on it to go on. " : ""
                return Words(title: "\(name) is asleep", text: "It went to sleep \(When.at(at)). \(key)\(kept)")
            }
            let key = link.pauses ? "If it's asleep, press a key on it. " : ""
            return Words(title: "\(name) isn't answering", text: (link.offlineSince.map { "Offline since \(When.clock($0)). " } ?? "") + key + kept)
        case .waking:
            return Words(title: "Waking \(name)", text: "This can take up to 90 seconds. Your message is safe and sends by itself when \(name) wakes.")
        case .failed(let why?):
            return Words(title: "Couldn't wake \(name)", strong: "Nothing was sent.", text: (why.prefix(1).uppercased() + why.dropFirst()).asSentence)
        case .failed(nil):
            return Words(title: "\(name) didn't answer", strong: "Nothing was sent.",
                         text: "\(name) may be off or not set to wake, or Trek may be closed there.")
        }
    }

    /// "24 seconds so far".
    static func soFar(_ seconds: TimeInterval) -> String {
        let s = max(0, Int(seconds))
        return "\(s) second\(s == 1 ? "" : "s") so far"
    }
}

extension StringProtocol {
    /// A computer's reason is a clause: here it ends as a sentence does.
    var asSentence: String { last.map(".!?…".contains) == true ? String(self) : "\(self)." }
}

extension ComposerState {
    /// What's in the box changed. Edited, a message waiting for its computer isn't the one that
    /// was to go any more: it goes when it's sent again.
    func heldEdited() {
        guard let h = held else { return }
        let empty = HeldSend.words(self).isEmpty && photos.isEmpty && files.isEmpty
        if empty || (h.stage.isWaking && !h.isStill(self)) { held = nil }
    }
}

extension AppModel {
    private func composers(on link: HostLink) -> [(id: String, box: ComposerState, held: HeldSend)] {
        composers.compactMap { id, box in link.owns(id) ? box.held.map { (id, box, $0) } : nil }
    }

    /// Nothing can go to the thread's computer because that one doesn't answer. Not when it's
    /// something else (it refuses this phone, or is still being looked for): that's said as before.
    func canHold(_ tid: String) -> Bool {
        guard let link = link(for: tid), !link.isPhone, !link.notLetIn, !link.detailOpensSettings else { return false }
        switch link.connection {
        case .connected, .unauthorized, .identityChanged: return false
        case .idle, .connecting, .offline: break
        }
        return link.lost || link.sleptAt != nil || link.wakingSince != nil
    }

    /// Send was tapped then: the composer says what can be done. `go` is Send.
    func hold(_ tid: String, go: @escaping () -> Void) {
        guard canHold(tid), let link = link(for: tid) else { return }
        let box = composer(tid)
        box.held = HeldSend(.asked, box, go: go)
        // It's being woken already: this one waits for it too.
        if let since = link.wakingSince { arm(box, since) }
    }

    /// Wake on a held message's notice, as on the banner; offered while a computer can do it.
    func wakeHeld(_ link: HostLink) -> (() -> Void)? {
        guard link.waking == nil, link.connection != .connected, canBeWoken(link) else { return nil }
        return { [weak self] in self?.wake(link) }
    }

    /// `link` is being woken, from here or its banner: what's held for it goes once it's back.
    func armHeld(for link: HostLink) {
        guard let since = link.wakingSince else { return }
        for (_, box, _) in composers(on: link) { arm(box, since) }
    }

    private func arm(_ box: ComposerState, _ since: TimeInterval) {
        guard let go = box.held?.go else { return }
        box.held = HeldSend(.waking(since: since), box, go: go)
        // Connected or not: one that's back and never sends its list leaves nothing to wait for.
        after(Self.wakeFor - (now() - since)) { [weak box] in
            guard let box, box.held?.stage == .waking(since: since) else { return }
            box.held?.stage = .failed(why: nil)
        }
    }

    /// Waking `link` didn't work: nothing goes by itself any more, whenever it comes back.
    func heldFailed(on link: HostLink, why: String? = nil) {
        for (_, box, held) in composers(on: link) where held.stage.isWaking { box.held?.stage = .failed(why: why) }
    }

    /// `link`'s connection moved from `was`.
    func heldMoved(on link: HostLink, from was: ConnectionState) {
        switch link.connection {
        case .connected:
            // Nothing is in the way of Send any more.
            for (_, box, held) in composers(on: link) where !held.stage.isWaking { box.held = nil }
            sendHeld(on: link)
        case .unauthorized, .identityChanged:
            for (_, box, _) in composers(on: link) { box.held = nil }
        case .idle, .connecting, .offline:
            // It answered, and won't let this phone in: its banner says so.
            if link.notLetIn { for (_, box, _) in composers(on: link) { box.held = nil } }
            guard was == .connected else { return }
            link.listedNow = false
            // It went again before it had said anything, and its time is up.
            for (_, box, held) in composers(on: link) {
                if case .waking(let since) = held.stage, now() - since >= Self.wakeFor { box.held?.stage = .failed(why: nil) }
            }
        }
    }

    /// Its connection is up and its list has come: what waited for it goes, once. Not from a thread
    /// that isn't on screen any more or is gone there, nor if what's in the box has changed,
    /// nor while a secret is asked for there: the words may be the secret, typed in the wrong place.
    func sendHeld(on link: HostLink) {
        guard link.connection == .connected, link.listedNow else { return }
        for (id, box, held) in composers(on: link) where held.stage.isWaking {
            box.held = nil
            if screens.contains(id), let t = thread(id), t.secret == nil, !box.uploading, held.isStill(box) { held.go() }
        }
    }
}
