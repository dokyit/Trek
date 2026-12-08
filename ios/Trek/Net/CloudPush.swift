import CloudKit
import UIKit
import UserNotifications

/// This iPhone's side of notifications through iCloud (CloudNotes): allowed notifications, the
/// subscription on the notes zone, and what Settings says about it. Optional all through: no
/// iCloud account, notifications not allowed or a build without iCloud just leave the other
/// routes (ntfy, the web remote) to it.
@Observable
final class CloudPush {
    enum State: Equatable {
        /// Not looked at yet.
        case unknown
        /// This build can't use iCloud (a development build).
        case unavailable
        /// No iCloud account on this device, or it's restricted.
        case noAccount
        /// Notifications aren't allowed (or haven't been asked for yet).
        case notAllowed
        /// iCloud refused to set it up; the words are its own.
        case failed(String)
        /// Notes from a Mac on this Apple Account come here.
        case on
    }

    private(set) var state: State = .unknown
    private var busy = false

    /// What Settings says: the route in use, or what's missing for it.
    var summary: String {
        switch state {
        case .unknown: "Checking iCloud…"
        case .unavailable: "Not in this build"
        case .noAccount: "Sign in to iCloud"
        case .notAllowed: "Notifications are off"
        case .failed: "Couldn't set up"
        case .on: "On"
        }
    }

    var detail: String? {
        switch state {
        case .on: "From a Mac signed in to the same Apple Account, through your iCloud. No server of Trek's; thread names are end-to-end encrypted."
        case .noAccount: "Sign in to iCloud in Settings, with the same Apple Account as your Mac."
        case .notAllowed: "Allow Trek's notifications to get them through iCloud."
        case .failed(let why): why
        case .unknown, .unavailable: nil
        }
    }

    /// Set it up: `ask` asks for notifications when they haven't been asked for (a paired Mac
    /// sends them); otherwise only checks. Safe to call again.
    func start(ask: Bool) async {
        guard CloudNotes.enabled else { state = .unavailable; return }
        guard !busy else { return }
        busy = true
        defer { busy = false }
        let container = TrekCloud.container
        guard (try? await container.accountStatus()) == .available else { state = .noAccount; return }
        let center = UNUserNotificationCenter.current()
        var settings = await center.notificationSettings()
        if settings.authorizationStatus == .notDetermined, ask {
            _ = try? await center.requestAuthorization(options: [.alert, .sound, .badge])
            settings = await center.notificationSettings()
        }
        guard [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus) else {
            state = .notAllowed
            return
        }
        UIApplication.shared.registerForRemoteNotifications()
        do {
            try await TrekCloud.prepare(zone: CloudNotes.zoneName, subscriptions: [CloudNotes.subscription()])
            // Tell the Mac a phone listens, and what it is (its `icloud whoami` shows it).
            let user = (try? await container.userRecordID().recordName) ?? "?"
            let about = "\(UIDevice.current.model) · iOS \(UIDevice.current.systemVersion) · user \(user) · \(Date.now.ISO8601Format())"
            let here = try await TrekCloud.database.modifyRecords(saving: [CloudNotes.here(about)], deleting: [], savePolicy: .allKeys)
            for (_, result) in here.saveResults { _ = try result.get() }
            state = .on
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    // MARK: Details (Settings › Through iCloud, held down)

    /// What came of asking iOS for push: set by the app delegate.
    enum Registration: Equatable {
        case unknown
        case registered
        case failed(String)
    }
    var registration: Registration = .unknown

    /// What this phone knows of iCloud notifications, to compare with the Mac's
    /// `icloud whoami`: the iCloud user (it must be the Mac's), the subscriptions iCloud keeps for
    /// this app, push registration, and the last note, ack and banner it can see.
    func details() async -> [(String, String)] {
        guard CloudNotes.enabled else { return [("iCloud", "Not in this build")] }
        let container = TrekCloud.container
        let db = TrekCloud.database
        var out: [(String, String)] = [("Container", "\(TrekCloud.containerID) (Production)")]
        out.append(("State", summary))
        let account = (try? await container.accountStatus()).map { "\($0.rawValue)" } ?? "?"
        out.append(("Account status", account == "1" ? "Available" : account))
        do {
            out.append(("iCloud user", try await container.userRecordID().recordName))
        } catch {
            out.append(("iCloud user", "Unknown: \(error.localizedDescription)"))
        }
        do {
            let subs = try await db.allSubscriptions()
            out.append(("Subscriptions", subs.isEmpty ? "None" : subs.map(\.subscriptionID).joined(separator: ", ")))
        } catch {
            out.append(("Subscriptions", "Unknown: \(error.localizedDescription)"))
        }
        out.append(("Push registration", {
            switch registration {
            case .unknown: "Not answered yet"
            case .registered: "Registered"
            case .failed(let why): "Failed: \(why)"
            }
        }()))
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        out.append(("Notifications", "\(settings.authorizationStatus.rawValue == 2 ? "Allowed" : "Status \(settings.authorizationStatus.rawValue)"), alerts \(settings.alertSetting == .enabled ? "on" : "off")"))
        do {
            let changes = try await db.recordZoneChanges(inZoneWith: CloudNotes.zone, since: nil)
            let records = changes.modificationResultsByID.values.compactMap { try? $0.get().record }
            func latest(_ keep: (CKRecord) -> Bool) -> String {
                guard let r = records.filter(keep).max(by: { ($0.creationDate ?? .distantPast) < ($1.creationDate ?? .distantPast) }) else { return "None" }
                return "\(r.recordID.recordName) at \((r.creationDate ?? .distantPast).formatted(date: .abbreviated, time: .standard))"
            }
            out.append(("Last note in iCloud", latest { $0.recordType == CloudNotes.noteType }))
            out.append(("Last ack in iCloud", latest { $0.recordType == CloudNotes.ackType && $0.recordID.recordName.hasPrefix("ack-") }))
            out.append(("This phone, as the Mac sees it", latest { $0.recordID.recordName == CloudNotes.phoneRecord }))
        } catch {
            out.append(("Notes zone", "Unknown: \(error.localizedDescription)"))
        }
        let shown = await UNUserNotificationCenter.current().deliveredNotifications()
            .filter { CloudNotes.pushed($0.request.content.userInfo) != nil }
            .max { $0.date < $1.date }
        out.append(("Last note shown", shown.map { "\($0.request.content.body) at \($0.date.formatted(date: .abbreviated, time: .standard))" } ?? "None in Notification Center"))
        return out
    }
}

/// Push registration's answer, for the iCloud details (the app has no other use for the token:
/// CloudKit has iOS send it to Apple itself).
final class TrekAppDelegate: NSObject, UIApplicationDelegate {
    static weak var cloudPush: CloudPush?

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        Self.cloudPush?.registration = .registered
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        Self.cloudPush?.registration = .failed(error.localizedDescription)
    }
}

/// Taps on notes from a Mac (iCloud's or ntfy's links are the same `trek://open`): opens the
/// thread. Set as the notification center's delegate before the app finishes launching, so a tap
/// that launched it isn't lost.
///
/// The completion-handler forms, not `async`: a `nonisolated async` method runs off the main
/// thread, so the handler iOS passes was called from there too, and UIKit's handler for a tap
/// (it updates the app's snapshot) throws "Call must be made on main thread". That was every tap
/// on 0.4.78–0.4.79. Here the tap is handled, and the handler called, on the main thread.
final class NotificationTaps: NSObject, UNUserNotificationCenterDelegate {
    var open: ((URL) -> Void)?
    /// A tap that came before `open` was set.
    private(set) var waiting: URL?

    func attach(_ open: @escaping (URL) -> Void) {
        self.open = open
        if let url = waiting {
            waiting = nil
            open(url)
        }
    }

    /// Where a tapped notification goes: the link the notification service extension (or ntfy)
    /// put on it, else the thread its CloudKit push names (the extension didn't run).
    nonisolated static func link(_ info: [AnyHashable: Any]) -> URL? {
        (info["trekOpen"] as? String).flatMap(URL.init(string:))
            ?? CloudNotes.pushed(info).flatMap(CloudNotes.link)
    }

    /// A tap on a notification whose payload is `info`: opens its thread now, or once `attach`
    /// has been called (a tap that launched the app). Main thread only.
    func tapped(_ info: [AnyHashable: Any]) {
        guard let link = Self.link(info) else { return }
        if let open { open(link) } else { waiting = link }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        nonisolated(unsafe) let info = response.notification.request.content.userInfo
        nonisolated(unsafe) let done = completionHandler
        Self.onMain {
            self.tapped(info)
            done()
        }
    }

    /// In front too: a note through iCloud comes whether or not this phone reaches the Mac, so
    /// it's shown as it would be anywhere else.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        nonisolated(unsafe) let done = completionHandler
        Self.onMain { done([.banner, .sound, .list]) }
    }

    /// Runs `work` on the main thread: at once when already there (iOS calls the delegate there),
    /// else queued to it.
    nonisolated static func onMain(_ work: @escaping @MainActor () -> Void) {
        if Thread.isMainThread {
            MainActor.assumeIsolated { work() }
        } else {
            nonisolated(unsafe) let work = work
            DispatchQueue.main.async { work() }
        }
    }
}
