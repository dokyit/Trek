import CloudKit
import UserNotifications

/// Rewords a note from a Mac that came through iCloud (CloudNotes): reads its record, puts the
/// thread's title and project in the alert when the Mac sealed them in, and writes the ack that
/// tells the Mac the note arrived. Whatever can't be read in time leaves the alert as Apple
/// worded it: the kind of news, with no names.
final class NotificationService: UNNotificationServiceExtension {
    private var deliver: ((UNNotificationContent) -> Void)?
    private var content: UNMutableNotificationContent?

    override func didReceive(_ request: UNNotificationRequest,
                             withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void) {
        guard let content = request.content.mutableCopy() as? UNMutableNotificationContent else {
            contentHandler(request.content)
            return
        }
        self.content = content
        deliver = contentHandler
        guard CloudNotes.enabled, let pushed = CloudNotes.pushed(request.content.userInfo) else {
            finish()
            return
        }
        CloudNotes.dress(content, pushed)
        let db = CKContainer(identifier: CloudNotes.container).privateCloudDatabase
        db.fetch(withRecordID: CloudNotes.noteID(pushed.record)) { record, _ in
            if let record {
                CloudNotes.fill(content,
                                heading: record.encryptedValues["heading"] as? String,
                                body: record.encryptedValues["body"] as? String)
            }
            let ack = CKRecord(recordType: CloudNotes.ackType, recordID: CloudNotes.ackID(pushed.record))
            ack["note"] = pushed.record as NSString
            let save = CKModifyRecordsOperation(recordsToSave: [ack], recordIDsToDelete: nil)
            save.savePolicy = .allKeys
            save.qualityOfService = .userInitiated
            save.modifyRecordsResultBlock = { _ in self.finish() }
            db.add(save)
        }
    }

    override func serviceExtensionTimeWillExpire() {
        finish()
    }

    private func finish() {
        guard let deliver, let content else { return }
        self.deliver = nil
        deliver(content)
    }
}
