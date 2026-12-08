import CloudKit

/// Trek's iCloud container, shared by every use of it: the notes from a Mac (`CloudNotes`, zone
/// `TrekNotes`) and, later, the phone's own threads (docs/PHONE_STANDALONE.md, zone
/// `PhoneThreads`). Each use is a zone of the user's private database with its own
/// subscriptions; the entitlement, the build flag and setting a zone up are here once.
nonisolated enum TrekCloud {
    static let containerID = "iCloud.dev.trek.Trek"

    /// Whether this build may use iCloud: only one signed with the iCloud entitlement
    /// (ios/scripts/testflight.sh sets `TrekCloudPush`). CloudKit stops an app that asks for a
    /// container it isn't entitled to, so nothing touches it without this.
    static var enabled: Bool {
        (Bundle.main.object(forInfoDictionaryKey: "TrekCloudPush") as? String) == "YES"
    }

    static var container: CKContainer { CKContainer(identifier: containerID) }
    static var database: CKDatabase { container.privateCloudDatabase }

    static func zoneID(_ name: String) -> CKRecordZone.ID {
        CKRecordZone.ID(zoneName: name, ownerName: CKCurrentUserDefaultName)
    }

    /// Make a zone and save its subscriptions. Both are kept as they are when they exist
    /// already, so it's safe on every launch.
    static func prepare(zone: String, subscriptions: [CKSubscription]) async throws {
        let db = database
        _ = try await db.modifyRecordZones(saving: [CKRecordZone(zoneID: zoneID(zone))], deleting: [])
        if !subscriptions.isEmpty {
            _ = try await db.modifySubscriptions(saving: subscriptions, deleting: [])
        }
    }
}
