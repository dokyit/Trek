import Foundation

/// The paywall, asked for by what needed Plus (nil: from Settings, for its own sake).
struct PaywallAsk: Identifiable, Equatable {
    var feature: PlusFeature?
    var id: String { feature?.rawValue ?? "plus" }
}

/// Trek Plus in the model: what's allowed (`Entitlements`, through `PlusStore`), and the paired
/// computers beyond what's allowed, kept but not connected.
extension AppModel {
    /// Whether `feature` may be used now. The demo has everything: it's a sample inside the app,
    /// with nothing of the user's in it.
    func allows(_ feature: PlusFeature) -> Bool {
        mode == .demo || plus.entitlements.allows(feature)
    }

    /// The paywall for `feature`, over whatever's showing.
    func askForPlus(_ feature: PlusFeature?) {
        paywall = PaywallAsk(feature: feature)
    }

    // MARK: Models on this phone

    /// Whether `agent` run on `link` is a model on this phone that comes with Plus
    /// (`PlusFeature.deviceModels`): any but Apple's on-device one and the user's ChatGPT plan.
    /// Agents on a computer never are.
    ///
    /// ChatGPT plan use stays free, with no exception to be made here: OpenAI opens it to
    /// open-source apps, and those terms don't cover selling it (docs/PHONE_STANDALONE.md,
    /// "ChatGPT plan").
    nonisolated static func isDeviceModel(_ agent: String?, onPhone: Bool) -> Bool {
        guard onPhone, let agent, !agent.isEmpty else { return false }
        return agent != PhoneAgents.onDevice && !PhoneAgents.isChatGPT(agent)
    }

    /// Whether a thread may be started with `agent` on `link` now. Starting one is Plus
    /// (`PlusFeature.newThreads`), except on the user's own ChatGPT plan.
    func mayStart(_ agent: String?, on link: HostLink?) -> Bool {
        (link?.isPhone == true && PhoneAgents.isChatGPT(agent)) || allows(.newThreads)
    }

    /// This phone, when the user's ChatGPT plan is ready on it: where free Trek starts threads.
    var chatGPTLink: HostLink? {
        links.first { $0.isPhone && $0.agents.contains { PhoneAgents.isChatGPT($0.key) } }
    }

    /// Whether a thread on `link` may run `agent` now.
    func mayRun(_ agent: String?, on link: HostLink?) -> Bool {
        !Self.isDeviceModel(agent, onPhone: link?.isPhone == true) || allows(.deviceModels)
    }

    /// Trek's own tools, for a thread on this phone: with Plus, all of them.
    var phoneTools: [PhoneToolSpec] { allows(.webPages) ? PhoneTools.all : [] }

    /// What choosing `agent` for a thread on `link` would need Plus for, or nil. `starting`: a new
    /// thread, not one that's there.
    func plusFor(_ agent: String?, on link: HostLink?, starting: Bool) -> PlusFeature? {
        if !mayRun(agent, on: link) { return .deviceModels }
        return starting && !mayStart(agent, on: link) ? .newThreads : nil
    }

    /// Whether `tid` says under an answer that opening links comes with Plus: on this phone, where
    /// its model would be given the tool.
    func notesLinks(_ tid: String) -> Bool {
        guard !allows(.webPages), link(for: tid)?.isPhone == true, let agent = thread(tid)?.agent.key else { return false }
        return agent != PhoneAgents.onDevice
    }

    /// Whether `tid` may run with the agent it has now (a message sent to it, a retry).
    func mayRun(thread tid: String) -> Bool {
        mayRun(thread(tid)?.agent.key, on: link(for: tid))
    }

    /// The agent `message` would set running (a new thread, a message, a retry) or choose for a
    /// thread (a new agent or model), when it has one: what `request` checks for Plus.
    func agentRun(by message: ClientMessage) -> String? {
        switch message {
        case .newThread(_, let agent, _, _, _, _, _, _, _, _, _, _):
            return agent
        case .send(let tid, _, _, _, _), .sendConsult(let tid, _, _, _, _, _):
            return thread(tid)?.agent.key
        case .turnAction(let tid, _, .retry, _, _), .threadAction(let tid, .tryAgain):
            return thread(tid)?.agent.key
        case .threadAction(_, .continueOnAccount(let account)):
            // On this phone an account is an agent's key; on a computer, a name of its own.
            return account
        case .setPrefs(let tid, let agent, let model, _, _, _, _):
            // An effort, access or plan alone chooses no model.
            return agent ?? (model != nil ? thread(tid)?.agent.key : nil)
        default:
            return nil
        }
    }

    /// How many paired computers connect. Until StoreKit has ever answered, all of them: a phone
    /// updated from a version before Plus isn't cut off while the answer comes.
    var computerAllowance: Int { plus.known ? plus.entitlements.computers : .max }

    /// The pairings that connect and those that wait for Plus, oldest pairing first.
    var computerSplit: (connected: [PairedMac], paused: [PairedMac]) {
        let all = PairedMac.all()
        let n = min(computerAllowance, all.count)
        return (Array(all.prefix(n)), Array(all.dropFirst(n)))
    }

    /// Paired computers kept but not connected, for Settings.
    var pausedComputers: [PairedMac] {
        _ = pairingsVersion
        return mode == .live ? computerSplit.paused : []
    }

    /// Whether this phone may pair with `hostId` now (nil: not known until it pairs).
    func mayPair(hostId: String?) -> Bool {
        // A manual re-pair doesn't know its host until the handshake; once known it must
        // still be an existing computer, rather than a way to add a second free computer.
        if pairingAgain != nil, hostId == nil { return true }
        let paired = PairedMac.all().map(\.hostId)
        if let hostId, paired.contains(hostId) { return true }
        return paired.count < computerAllowance
    }

    /// Why a pairing was refused for Plus, said where a pairing failure is.
    static var pairingNeedsPlus: String {
        "Free Trek connects one computer. Forget the one you have in Settings to pair this one, or get Trek Plus to keep both."
    }

    /// Plus came or went: connect the pairings now allowed, and close (not forget) those that
    /// aren't. The oldest pairing is the one that stays.
    func applyPlus() {
        guard booted, mode == .live else { return }
        // The Live Activity's rows come and go with it.
        activities.threadsChanged()
        let (connected, paused) = computerSplit
        var closed: [String] = []
        for p in paused {
            if let link = link(id: p.hostId) {
                pause(link)
                closed.append(p.hostName)
            }
        }
        for p in connected where link(id: p.hostId) == nil { startLive(p) }
        pairingsVersion += 1
        if !closed.isEmpty {
            show("\(closed.joined(separator: ", ")) paused: free Trek connects one computer. Trek Plus connects them all.")
        }
    }

    /// Make `hostId` the pairing that connects on free Trek: it goes first, the others wait.
    func preferComputer(_ hostId: String) {
        PairedMac.moveFirst(hostId: hostId)
        guard mode == .live else { return }
        let (connected, paused) = computerSplit
        for p in paused { if let link = link(id: p.hostId) { pause(link) } }
        for p in connected where link(id: p.hostId) == nil { startLive(p) }
        pairingsVersion += 1
    }

    /// Close a computer's link for Plus, keeping what it hadn't saved yet of the notes left on it
    /// for its next link (`startLive`). Its drafts are kept on disk as any link's are.
    func pause(_ link: HostLink) {
        detach(link)
        if !link.notesToSave.isEmpty { pausedNotes[link.id, default: [:]].merge(link.notesToSave) { _, new in new } }
    }

    /// Forget a paired computer that waits for Plus (it has no link to close).
    func forgetPaused(_ hostId: String) {
        pausedNotes[hostId] = nil
        PairedMac.remove(hostId: hostId)
        VoiceCatalog.forget(host: hostId)
        forgetLook(of: hostId)
        drafts.forget(host: hostId)
        pairingsVersion += 1
    }
}

extension PairedMac {
    /// Put `hostId`'s pairing first (the one free Trek connects).
    static func moveFirst(hostId: String) {
        var list = all()
        guard let i = list.firstIndex(where: { $0.hostId == hostId }) else { return }
        list.insert(list.remove(at: i), at: 0)
        clear()
        for p in list { save(p) }
    }
}
