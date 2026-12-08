import CloudKit
import UserNotifications

/// Notifications from a Mac through the user's own iCloud, with no server of Trek's: the Mac
/// writes a `TrekNote` record into the private database's `TrekNotes` zone
/// (crates/trek-app/src/icloud.rs), and this app's subscription on that zone has Apple's push
/// service show it. What Apple can read is the plain `summary` (the words a note has with names
/// off) and the thread's id; the thread's title and project, when the Mac sends names, are in
/// CloudKit's encrypted fields (`heading`, `body`), which the notification service extension
/// (TrekNotify) decrypts into the alert. It then writes a `TrekAck`, which tells the Mac the note
/// arrived. Shared by the app and the extension.
nonisolated enum CloudNotes {
    static let container = TrekCloud.containerID
    static let zoneName = "TrekNotes"
    static let noteType = "TrekNote"
    static let ackType = "TrekAck"
    static let subscriptionID = "trek-notes"
    /// The phone's "here" record (a `TrekAck`, so the deployed schema has it): what tells the Mac
    /// a phone listens. CloudKit shows an app only the subscriptions that app saved, so the Mac
    /// can't see the phone's subscription itself (icloud.rs, `PHONE_RECORD`).
    static let phoneRecord = "phone"
    static let category = "TREK_NOTE"

    static var zone: CKRecordZone.ID { TrekCloud.zoneID(zoneName) }

    /// Whether this build may use iCloud (`TrekCloud.enabled`).
    static var enabled: Bool { TrekCloud.enabled }

    /// What the push itself says about its note, before the record is read.
    struct Pushed: Equatable {
        var record: String
        var thread: String?
        var host: String?
        var kind: String?
    }

    /// The note a push from the subscription is about, or nil for any other push. Read from the
    /// payload CloudKit sends (`ck.qry`: the record's name, the zone, and the fields the
    /// subscription asked for in `af`).
    static func pushed(_ userInfo: [AnyHashable: Any]) -> Pushed? {
        guard let ck = userInfo["ck"] as? [String: Any],
              let qry = ck["qry"] as? [String: Any],
              // Another zone's subscription (the phone's threads, later) isn't a note.
              (qry["sid"] as? String).map({ $0 == subscriptionID }) ?? true,
              let rid = qry["rid"] as? String, !rid.isEmpty else { return nil }
        let fields = qry["af"] as? [String: Any] ?? [:]
        return Pushed(record: rid,
                      thread: (fields["thread"] as? String).flatMap { $0.isEmpty ? nil : $0 },
                      host: fields["host"] as? String,
                      kind: fields["kind"] as? String)
    }

    /// Where tapping the note goes: the thread, on the machine that sent it, as an ntfy note's
    /// link does (`AppModel.openNotification`).
    static func link(_ p: Pushed) -> URL? {
        guard let thread = p.thread else { return nil }
        var c = URLComponents()
        c.scheme = "trek"
        c.host = "open"
        c.queryItems = [URLQueryItem(name: "thread", value: thread)] + (p.host.map { [URLQueryItem(name: "host", value: $0)] } ?? [])
        return c.url
    }

    /// The alert before the record is read: grouped by thread, carrying where a tap goes.
    static func dress(_ content: UNMutableNotificationContent, _ p: Pushed) {
        if let thread = p.thread { content.threadIdentifier = "\(p.host ?? ""):\(thread)" }
        if let url = link(p) { content.userInfo["trekOpen"] = url.absoluteString }
        content.categoryIdentifier = category
    }

    /// The alert with the record's sealed words, when it has them (names on, on the Mac).
    static func fill(_ content: UNMutableNotificationContent, heading: String?, body: String?) {
        if let heading, !heading.isEmpty { content.title = heading }
        if let body, !body.isEmpty { content.body = body }
    }

    /// The "here" record: `about` is what the phone says of itself (shown by the Mac's
    /// `icloud whoami`).
    static func here(_ about: String) -> CKRecord {
        let record = CKRecord(recordType: ackType, recordID: CKRecord.ID(recordName: phoneRecord, zoneID: zone))
        record["note"] = about as NSString
        return record
    }

    static func noteID(_ name: String) -> CKRecord.ID { CKRecord.ID(recordName: name, zoneID: zone) }

    /// The ack the Mac looks for: one per note, whichever device wrote it.
    static func ackID(_ name: String) -> CKRecord.ID { CKRecord.ID(recordName: "ack-\(name)", zoneID: zone) }

    /// The subscription: every new note in the zone, shown as an alert Apple words from the
    /// record's plain `summary`, which the extension may then reword (mutable content).
    static func subscription() -> CKQuerySubscription {
        let sub = CKQuerySubscription(recordType: noteType, predicate: NSPredicate(value: true),
                                      subscriptionID: subscriptionID, options: [.firesOnRecordCreation])
        sub.zoneID = zone
        let info = CKSubscription.NotificationInfo()
        info.title = "Trek"
        // No such key in the app's strings, so iOS shows the key itself, formatted with the field.
        info.alertLocalizationKey = "%1$@"
        info.alertLocalizationArgs = ["summary"]
        info.soundName = "default"
        info.shouldSendMutableContent = true
        info.category = category
        info.desiredKeys = ["thread", "host", "kind"]
        info.collapseIDKey = "collapse"
        sub.notificationInfo = info
        return sub
    }
}
