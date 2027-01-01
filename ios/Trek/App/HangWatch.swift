import Foundation
import MachO
import os
import QuartzCore
import Synchronization

/// Notices when the main thread stops answering while Trek is in front, and keeps where it was: a
/// text file in the app's own folder, with the time, the versions and the functions the main thread
/// was in. Nothing the user or an agent wrote is in it, and it's sent nowhere: Settings › Privacy
/// and feedback offers the latest to share, by hand.
///
/// It's written while the app is still stuck, so it survives the app being closed by force, which
/// is how a freeze usually ends, and which leaves no report of its own.
nonisolated final class HangWatch: @unchecked Sendable {
    static let shared = HangWatch(folder: FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appending(path: "hangs"))
    /// The latest few are kept.
    static let kept = 5
    /// How often the main thread is asked.
    static let every = 0.5

    let folder: URL
    private let queue = DispatchQueue(label: "dev.trek.hangs", qos: .userInitiated)
    /// The last question the main thread answered.
    private let answered = Atomic<Int>(0)
    private let threadOpened = Mutex<Double?>(nil)

    // On `queue` from here on.
    private var timer: DispatchSourceTimer?
    private var main: thread_t = 0
    private var asked = 0
    private var last = 0.0
    private var clock = HangClock()
    private var record: (url: URL, text: String)?
    private let stack = MainStack()

    init(folder: URL) { self.folder = folder }

    /// From the front only: iOS stops the app at will behind it.
    @MainActor func start() {
        let main = pthread_mach_thread_np(pthread_self())
        queue.async { [self] in
            guard timer == nil else { return }
            self.main = main
            // Once while nothing is wrong: whatever the walk needs set up is, before it's run
            // with the main thread held still, which may hold the lock that would take.
            _ = stack.read(main)
            last = CACurrentMediaTime()
            let t = DispatchSource.makeTimerSource(queue: queue)
            t.schedule(deadline: .now() + Self.every, repeating: Self.every, leeway: .milliseconds(100))
            t.setEventHandler { [weak self] in self?.tick() }
            timer = t
            t.resume()
        }
    }

    func stop() {
        queue.async { [self] in
            timer?.cancel()
            timer = nil
            if let end = clock.answered() { note(end) }
        }
    }

    /// A thread was just opened: how long before a freeze that was says whether opening it did it.
    func openedThread() { threadOpened.withLock { $0 = CACurrentMediaTime() } }

    /// The latest record, if there is one.
    var latest: URL? { files.last }

    private var files: [URL] {
        let all = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        return all.filter { $0.pathExtension == "txt" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    private func tick() {
        let now = CACurrentMediaTime()
        // (Held up itself, or stopped with the app: that isn't the main thread's doing.)
        let passed = min(now - last, 2 * Self.every)
        last = now
        if answered.load(ordering: .acquiring) == asked {
            if let end = clock.answered() { note(end) }
            asked += 1
            let n = asked
            DispatchQueue.main.async { [weak self] in self?.answered.store(n, ordering: .releasing) }
        } else if let event = clock.waits(passed) {
            note(event)
        }
    }

    private func note(_ event: HangClock.Event) {
        switch event {
        case .stuck(let secs):
            let frames = stack.read(main)
            if record == nil {
                let stamp = Date.now.formatted(.verbatim("\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits)-\(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased))\(minute: .twoDigits)\(second: .twoDigits)",
                                                         timeZone: .current, calendar: .init(identifier: .gregorian)))
                record = (folder.appending(path: "trek-freeze-\(stamp).txt"), heading(stamp))
            }
            record?.text += String(format: "\nAfter %.1f s the main thread was in:\n", secs) + frames.enumerated().map { MainStack.line($0, $1) }.joined()
            save()
        case .over(let secs):
            record?.text += String(format: "\nIt answered again after %.1f s.\n", secs)
            save()
            record = nil
        }
    }

    private func save() {
        guard let record else { return }
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try? Data(record.text.utf8).write(to: record.url)
        for old in files.dropLast(Self.kept) { try? FileManager.default.removeItem(at: old) }
    }

    private func heading(_ stamp: String) -> String {
        var name = utsname()
        uname(&name)
        let device = withUnsafeBytes(of: &name.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        let info = Bundle.main.infoDictionary ?? [:]
        let process = ProcessInfo.processInfo
        let heat = switch process.thermalState {
        case .nominal: "cool"
        case .fair: "warm"
        case .serious: "hot"
        case .critical: "very hot"
        @unknown default: "unknown"
        }
        // (A simulator has no limit to say.)
        let left = os_proc_available_memory()
        let memory = left > 0 ? "\(left / 1_048_576) MB" : "an unknown amount"
        var text = """
        Trek \(info["CFBundleShortVersionString"] ?? "?") (\(info["CFBundleVersion"] ?? "?")), iOS \(process.operatingSystemVersionString), \(device)
        \(stamp): Trek stopped answering.
        Low Power Mode \(process.isLowPowerModeEnabled ? "on" : "off"), the device \(heat), \(memory) of memory left.

        """
        if let at = threadOpened.withLock({ $0 }) {
            text += String(format: "A thread was opened %.1f s before this was noticed.\n", CACurrentMediaTime() - at)
        }
        if let image = MainStack.trek { text += "Trek's binary: \(image.uuid), loaded at 0x\(String(image.base, radix: 16)).\n" }
        return text + "Function names and addresses only: nothing from your threads is in this file.\n"
    }
}

/// When a main thread that doesn't answer is worth noting: after a while, then now and then, so one
/// long piece of work (the same place each time) and a loop (the same few places) read apart.
nonisolated struct HangClock {
    enum Event: Equatable {
        case stuck(Double)
        case over(Double)
    }

    static let notedAt: [Double] = [2.5, 3, 4, 6, 10, 20, 40]
    private var waited = 0.0
    private var noted = 0

    mutating func waits(_ secs: Double) -> Event? {
        waited += secs
        guard noted < Self.notedAt.count, waited >= Self.notedAt[noted] else { return nil }
        noted += 1
        return .stuck(waited)
    }

    mutating func answered() -> Event? {
        defer { self = HangClock() }
        return noted > 0 ? .over(waited) : nil
    }
}

/// Where the main thread is, read from another one: it's held still for as long as it takes to
/// follow its frame pointers, and nothing that could need a lock it holds (memory included) is done
/// meanwhile.
nonisolated private final class MainStack {
    #if arch(arm64)
    private static let most = 512
    private let found = UnsafeMutablePointer<UInt64>.allocate(capacity: most)
    private let pair = UnsafeMutablePointer<UInt64>.allocate(capacity: 2)
    private let state = UnsafeMutablePointer<arm_thread_state64_t>.allocate(capacity: 1)
    /// An address without the signature the system's own code puts in its top bits.
    private static let address: UInt64 = 0x7F_FFFF_FFFF

    init() { state.initialize(to: arm_thread_state64_t()) }

    deinit {
        found.deallocate()
        pair.deallocate()
        state.deallocate()
    }

    func read(_ thread: thread_t) -> [UInt64] {
        let found = found, pair = pair, state = state, most = Self.most, mask = Self.address
        let task = task_self_trap()
        defer { mach_port_deallocate(task, task) }
        let words = MemoryLayout<arm_thread_state64_t>.size / MemoryLayout<natural_t>.size
        var count = mach_msg_type_number_t(words)
        var n = 0
        guard thread_suspend(thread) == KERN_SUCCESS else { return [] }
        let ok = state.withMemoryRebound(to: natural_t.self, capacity: words) { thread_get_state(thread, ARM_THREAD_STATE64, $0, &count) }
        if ok == KERN_SUCCESS {
            found[0] = state.pointee.__pc & mask
            found[1] = state.pointee.__lr & mask
            n = 2
            var frame = state.pointee.__fp & mask
            var size: vm_size_t = 0
            while n < most, frame != 0, frame & 7 == 0,
                  vm_read_overwrite(task, vm_address_t(frame), 16, vm_address_t(UInt(bitPattern: pair)), &size) == KERN_SUCCESS {
                let back = pair[1] & mask, next = pair[0] & mask
                if back == 0 { break }
                found[n] = back
                n += 1
                // The stack grows down: a caller's frame is always above.
                if next <= frame { break }
                frame = next
            }
        }
        thread_resume(thread)
        var out = Array(UnsafeBufferPointer(start: found, count: n))
        // The link register is a frame of its own only in a function that calls nothing.
        if out.count > 2, out[1] == out[2] || out[1] == 0 { out.remove(at: 1) }
        return out
    }
    #else
    /// A simulator on an Intel Mac: no stacks, only that it happened.
    func read(_ thread: thread_t) -> [UInt64] { [] }
    #endif

    /// "  3 SwiftUICore 0x1c2f3a4b8 $s7SwiftUI…: + 120", with Trek's own as an offset in its binary too.
    static func line(_ i: Int, _ address: UInt64) -> String {
        var info = Dl_info()
        let hex = "0x" + String(address, radix: 16)
        guard dladdr(UnsafeRawPointer(bitPattern: UInt(address)), &info) != 0, let base = info.dli_fbase else { return "\(i)\t?\t\(hex)\n" }
        let image = info.dli_fname.map { (String(cString: $0) as NSString).lastPathComponent } ?? "?"
        let at = address - UInt64(UInt(bitPattern: base))
        guard let name = info.dli_sname, let start = info.dli_saddr else { return "\(i)\t\(image)\t\(hex)\t+ \(at)\n" }
        return "\(i)\t\(image)\t\(hex)\t+ \(at)\t\(String(cString: name)) + \(address - UInt64(UInt(bitPattern: start)))\n"
    }

    /// What names Trek's frames afterwards: which build's symbols, and where it was loaded.
    static let trek: (uuid: String, base: UInt)? = {
        var info = Dl_info()
        // In a debug build the code is in a library beside the executable.
        guard dladdr(#dsohandle, &info) != 0, let base = info.dli_fbase else { return nil }
        let header = base.assumingMemoryBound(to: mach_header_64.self)
        var at = base + MemoryLayout<mach_header_64>.size
        for _ in 0..<header.pointee.ncmds {
            let command = at.assumingMemoryBound(to: load_command.self).pointee
            if command.cmd == LC_UUID {
                return (UUID(uuid: at.assumingMemoryBound(to: uuid_command.self).pointee.uuid).uuidString, UInt(bitPattern: base))
            }
            at += Int(command.cmdsize)
        }
        return nil
    }()
}
