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
    /// already, so it's safe on every launch. Throws what iCloud refused, item by item too: these
    /// calls don't throw for one zone or subscription they couldn't save, they say so in their
    /// results (a refused subscription once left Settings saying "On" with nothing subscribed).
    ///
    /// A new kind of subscription must first be saved in the Development environment and the
    /// schema deployed, or Production refuses it ("attempting to create a subscription in a
    /// production container"): ios/docs/APP_STORE.md, "iCloud".
    static func prepare(zone: String, subscriptions: [CKSubscription]) async throws {
        let db = database
        let zones = try await db.modifyRecordZones(saving: [CKRecordZone(zoneID: zoneID(zone))], deleting: [])
        for (_, result) in zones.saveResults { _ = try result.get() }
        if !subscriptions.isEmpty {
            let saved = try await db.modifySubscriptions(saving: subscriptions, deleting: [])
            for (_, result) in saved.saveResults { _ = try result.get() }
        }
    }
}
