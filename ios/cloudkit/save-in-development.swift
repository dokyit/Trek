// Saves the phone's iCloud subscription once in the Development environment, so its kind exists
// in the schema and can be deployed to Production (ios/docs/APP_STORE.md, "iCloud"): Production
// refuses a query subscription it hasn't seen deployed. Keep it the same as
// CloudNotes.subscription(); a change to either needs this run again, then Deploy Schema Changes.
//
// It runs as the Mac's iCloud user, in an app signed for Development:
//   swiftc -O -o save-in-development ios/cloudkit/save-in-development.swift
//   put it in a bundle as Contents/MacOS/Trek with bundle id dev.trek.Trek, embed a
//   MAC_APP_DEVELOPMENT profile for dev.trek.Trek that lists this Mac (App Store Connect API:
//   POST /v1/devices, then POST /v1/profiles with the team's DEVELOPMENT certificate; made as
//   "Trek Mac Development (CloudKit schema)" on 2026-12-07), and sign it with that certificate
//   and the entitlements application-identifier JARVVQ2RK3.dev.trek.Trek, the iCloud container
//   iCloud.dev.trek.Trek, CloudKit, and icloud-container-environment Development.

import CloudKit
import Foundation

let container = CKContainer(identifier: "iCloud.dev.trek.Trek")
let db = container.privateCloudDatabase
let zone = CKRecordZone.ID(zoneName: "TrekNotes", ownerName: CKCurrentUserDefaultName)
let s = CKQuerySubscription(recordType: "TrekNote", predicate: NSPredicate(value: true),
                            subscriptionID: "trek-notes", options: [.firesOnRecordCreation])
s.zoneID = zone
let i = CKSubscription.NotificationInfo()
i.title = "Trek"
i.alertLocalizationKey = "%1$@"
i.alertLocalizationArgs = ["summary"]
i.soundName = "default"
i.shouldSendMutableContent = true
i.category = "TREK_NOTE"
i.desiredKeys = ["thread", "host", "kind"]
i.collapseIDKey = "collapse"
s.notificationInfo = i
let done = DispatchSemaphore(value: 0)
Task {
    print("user:", (try? await container.userRecordID().recordName) ?? "?")
    do {
        _ = try await db.modifyRecordZones(saving: [CKRecordZone(zoneID: zone)], deleting: [])
        let r = try await db.modifySubscriptions(saving: [s], deleting: [])
        switch r.saveResults[s.subscriptionID] {
        case .success?: print("trek-notes saved in this environment")
        case .failure(let e)?: print("FAILED:", (e as NSError).code, e.localizedDescription)
        case nil: print("no result")
        }
    } catch { print("THREW:", error.localizedDescription) }
    done.signal()
}
done.wait()
