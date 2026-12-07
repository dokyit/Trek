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
        let container = CKContainer(identifier: CloudNotes.container)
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
        let db = container.privateCloudDatabase
        do {
            _ = try await db.modifyRecordZones(saving: [CKRecordZone(zoneID: CloudNotes.zone)], deleting: [])
            _ = try await db.modifySubscriptions(saving: [CloudNotes.subscription()], deleting: [])
            state = .on
        } catch {
            state = .failed(error.localizedDescription)
        }
    }
}

/// Taps on notes from a Mac (iCloud's or ntfy's links are the same `trek://open`): opens the
/// thread. Set as the notification center's delegate before the app finishes launching, so a tap
/// that launched it isn't lost.
final class NotificationTaps: NSObject, UNUserNotificationCenterDelegate {
    var open: ((URL) -> Void)?
    /// A tap that came before `open` was set.
    private var waiting: URL?

    func attach(_ open: @escaping (URL) -> Void) {
        self.open = open
        if let url = waiting {
            waiting = nil
            open(url)
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo
        let link = (info["trekOpen"] as? String).flatMap(URL.init(string:))
            ?? CloudNotes.pushed(info).flatMap(CloudNotes.link)
        guard let link else { return }
        await MainActor.run {
            if let open { open(link) } else { waiting = link }
        }
    }

    /// In front, the app already shows what the Mac says: a note goes to Notification Center
    /// only, without a banner or sound.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        CloudNotes.pushed(notification.request.content.userInfo) == nil ? [.banner, .sound, .list] : [.list]
    }
}
