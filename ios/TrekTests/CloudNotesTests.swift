import CloudKit
import Foundation
import Testing
import UserNotifications
@testable import Trek

/// Notes from a Mac through iCloud: what the push says, where a tap goes, how the alert is worded
/// and grouped, and that the phone's names for the container, zone, types and subscription are
/// the Mac's (crates/trek-app/src/icloud.rs).
struct CloudNotesTests {
    private static let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// A push as CloudKit sends one for the subscription (`ck.qry`, the asked-for fields in `af`).
    private func push(rid: String = "m1-abc", sid: String = "trek-notes", fields: [String: Any] = ["thread": "t1", "host": "m1", "kind": "needs"]) -> [AnyHashable: Any] {
        ["aps": ["alert": ["title": "Trek", "body": "A thread needs you"], "mutable-content": 1],
         "ck": ["ce": 2, "cid": "iCloud.dev.trek.Trek", "ckuserid": "_u", "nid": "n1",
                "qry": ["dbs": 1, "fo": 1, "rid": rid, "sid": sid, "zid": "TrekNotes", "zoid": "_defaultOwner", "af": fields]]]
    }

    @Test func aPushFromTheSubscriptionNamesItsNote() {
        let p = CloudNotes.pushed(push())
        #expect(p == CloudNotes.Pushed(record: "m1-abc", thread: "t1", host: "m1", kind: "needs"))
    }

    @Test func otherPushesAreNotNotes() {
        #expect(CloudNotes.pushed(["aps": ["alert": "hi"]]) == nil)
        #expect(CloudNotes.pushed(push(sid: "someone-else")) == nil)
        #expect(CloudNotes.pushed(push(rid: "")) == nil)
    }

    @Test func tappingOpensTheThreadOnItsMachine() throws {
        let p = try #require(CloudNotes.pushed(push()))
        #expect(CloudNotes.link(p)?.absoluteString == "trek://open?thread=t1&host=m1")
        // The same link ntfy's notes carry, so the app opens it the same way.
        let url = try #require(CloudNotes.link(p))
        let c = URLComponents(url: url, resolvingAgainstBaseURL: false)
        #expect(c?.host == "open")
        // A test note names no thread: nothing to open.
        let test = try #require(CloudNotes.pushed(push(fields: ["host": "m1", "kind": "test"])))
        #expect(CloudNotes.link(test) == nil)
    }

    @Test func theAlertIsGroupedByThreadAndTakesTheSealedWords() throws {
        let p = try #require(CloudNotes.pushed(push()))
        let content = UNMutableNotificationContent()
        content.title = "Trek"
        content.body = "A thread needs you"
        CloudNotes.dress(content, p)
        #expect(content.threadIdentifier == "m1:t1")
        #expect(content.userInfo["trekOpen"] as? String == "trek://open?thread=t1&host=m1")
        #expect(content.categoryIdentifier == CloudNotes.category)
        // Names off: nothing sealed, Apple's words stay.
        CloudNotes.fill(content, heading: nil, body: nil)
        #expect(content.title == "Trek" && content.body == "A thread needs you")
        CloudNotes.fill(content, heading: "Trek · api", body: "Needs you: Rotate the key")
        #expect(content.title == "Trek · api" && content.body == "Needs you: Rotate the key")
    }

    @Test func theSubscriptionWatchesTheZoneAndWordsTheAlertFromTheSummary() {
        let sub = CloudNotes.subscription()
        #expect(sub.subscriptionID == "trek-notes")
        #expect(sub.recordType == "TrekNote")
        #expect(sub.zoneID == CloudNotes.zone)
        #expect(sub.querySubscriptionOptions == [.firesOnRecordCreation])
        let info = sub.notificationInfo
        #expect(info?.alertLocalizationArgs == ["summary"])
        #expect(info?.shouldSendMutableContent == true)
        #expect(info?.collapseIDKey == "collapse")
        // The sealed fields can't be in a push: Apple can't read them.
        #expect(Set(info?.desiredKeys ?? []) == ["thread", "host", "kind"])
        #expect(CloudNotes.ackID("m1-abc").recordName == "ack-m1-abc")
    }

    @Test func thePhoneAndTheMacAgreeOnNames() throws {
        let rust = try String(contentsOf: Self.root.appending(path: "crates/trek-app/src/icloud.rs"), encoding: .utf8)
        for (name, value) in [("CONTAINER", CloudNotes.container), ("ZONE", CloudNotes.zoneName),
                              ("NOTE_TYPE", CloudNotes.noteType), ("ACK_TYPE", CloudNotes.ackType),
                              ("SUBSCRIPTION", CloudNotes.subscriptionID), ("PHONE_RECORD", CloudNotes.phoneRecord)] {
            #expect(rust.contains("pub const \(name): &str = \"\(value)\";"), "\(name) differs from the Mac's")
        }
        #expect(rust.contains("format!(\"ack-{name}\")"))
        // The fields the Mac writes are the ones read here.
        for field in ["\"kind\"", "\"summary\"", "\"thread\"", "\"host\"", "\"collapse\"", "\"heading\"", "\"body\""] {
            #expect(rust.contains(field), "\(field) isn't written by the Mac")
        }
    }

    /// The Mac can't see this app's subscription, so the phone says it's here with a record the
    /// Mac reads by name: an ack-type record (deployed schema), never taken for a note's ack.
    @Test func thePhoneSaysItsHereWithARecordTheMacReadsByName() {
        let here = CloudNotes.here("iPhone · iOS 27.2 · user _abc")
        #expect(here.recordType == CloudNotes.ackType)
        #expect(here.recordID.recordName == "phone")
        #expect(here.recordID.zoneID == CloudNotes.zone)
        #expect(here["note"] as? String == "iPhone · iOS 27.2 · user _abc")
        #expect(!here.recordID.recordName.hasPrefix("ack-"))
    }

    /// Production takes only a subscription whose kind was saved in Development and deployed: the
    /// program that saves it there must make the same one the phone saves.
    @Test func theDevelopmentSaveMakesThePhonesSubscription() throws {
        let dev = try String(contentsOf: Self.root.appending(path: "ios/cloudkit/save-in-development.swift"), encoding: .utf8)
        let sub = CloudNotes.subscription()
        let info = try #require(sub.notificationInfo)
        for piece in ["recordType: \"\(sub.recordType ?? "")\"", "subscriptionID: \"\(sub.subscriptionID)\"",
                      "zoneName: \"\(CloudNotes.zoneName)\"", "i.title = \"\(info.title ?? "")\"",
                      "i.alertLocalizationKey = \"\(info.alertLocalizationKey ?? "")\"",
                      "i.alertLocalizationArgs = [\"summary\"]", "i.soundName = \"\(info.soundName ?? "")\"",
                      "i.shouldSendMutableContent = true", "i.category = \"\(info.category ?? "")\"",
                      "i.desiredKeys = [\"thread\", \"host\", \"kind\"]", "i.collapseIDKey = \"\(info.collapseIDKey ?? "")\"",
                      "options: [.firesOnRecordCreation]"] {
            #expect(dev.contains(piece), "save-in-development.swift lacks \(piece)")
        }
        #expect(sub.querySubscriptionOptions == [.firesOnRecordCreation])
    }

    @Test func aDevelopmentBuildLeavesICloudAlone() {
        // Tests run unsigned: TrekCloudPush isn't YES, so nothing may touch CloudKit.
        #expect(!CloudNotes.enabled)
    }
}
