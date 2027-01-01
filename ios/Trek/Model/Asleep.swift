import Foundation

/// What a computer's sleep does to Trek there (its snapshot's `power`).
nonisolated struct HostPower: Codable, Equatable {
    /// Windows pauses Trek until somebody is at the computer (Modern Standby).
    var pauses = false
    var onBattery = false

    init(pauses: Bool, onBattery: Bool) { (self.pauses, self.onBattery) = (pauses, onBattery) }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        pauses = (try? c.decodeIfPresent(Bool.self, forKey: .pauses)) ?? false
        onBattery = (try? c.decodeIfPresent(Bool.self, forKey: .onBattery)) ?? false
    }
}

extension HostLink {
    /// Windows may run Trek for some seconds in the middle of a sleep: one that's back counts as
    /// awake once it has been for this long, and then still answers.
    static let settled: TimeInterval = 8
    private static let answers: TimeInterval = 5
    /// One that said it would sleep, and whose connection holds, is asked after this.
    static let stillHere: TimeInterval = 45

    /// Trek there is paused as it sleeps, as it last said of itself.
    var pauses: Bool { paired.power?.pauses ?? false }

    /// What to say of it while it can't be reached, when a sleep would explain that.
    var asleepText: String? {
        guard pauses, !notLetIn, !detailOpensSettings else { return nil }
        let pausesTrek = paired.power?.onBattery == true
            ? "Windows pauses Trek while it sleeps on battery." : "Windows pauses Trek while it sleeps."
        switch connection {
        case .connecting, .offline:
            if let sleptAt {
                let at = Date(timeIntervalSince1970: Double(sleptAt) / 1000).formatted(date: .omitted, time: .shortened)
                return "Went to sleep at \(at). \(pausesTrek) Press a key on it to go on."
            }
            // Off, asleep and out of reach look the same from here.
            guard case .offline = connection else { return nil }
            return "No answer. If it’s asleep, press a key on it: \(pausesTrek)"
        default: return nil
        }
    }

    /// Its snapshot said this of its power; nil from one whose sleep doesn't matter here.
    func hears(power: HostPower?) {
        if paired.power != power {
            paired.power = power
            // The saved one has the addresses it answered at since (`AppModel.keepAddresses`).
            if var kept = PairedMac.all().first(where: { $0.hostId == id }) {
                kept.power = power
                PairedMac.save(kept)
            }
        }
        if !pauses { sleptAt = nil }
    }

    func saysItSleeps() {
        guard pauses else { return }
        sleptAt = Self.ms(now())
        askWhetherAwake(after: Self.stillHere)
    }

    /// It answers again: whether that lasts is asked after a moment.
    func backFromSleep() {
        if sleptAt != nil { askWhetherAwake(after: Self.settled) }
    }

    /// Answering then, it's awake. A drop or another return in between ends this.
    private func askWhetherAwake(after wait: TimeInterval) {
        returns += 1
        let this = returns
        after(wait) { [weak self] in
            guard let self, returns == this, connection == .connected else { return }
            backend.wake()
            after(Self.answers) { [weak self] in
                guard let self, returns == this, connection == .connected else { return }
                sleptAt = nil
            }
        }
    }
}
