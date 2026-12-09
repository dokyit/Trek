import Foundation
import Testing
@testable import Trek

/// Tapping a Trek notification (0.4.78–0.4.79 crashed on every tap: the tap's handler ran off the
/// main thread and called UIKit's completion there, "Call must be made on main thread"). The tap
/// opens the thread the push names, on the machine it names, whether the tap launched the app or
/// found it running, and what iOS hands the delegate is answered on the main thread.
private final class QuietBackend: Backend {
    var onMessage: ((ServerMessage) -> Void)?
    var onState: ((ConnectionState) -> Void)?
    func start() {}
    func wake() {}
    func stop() {}
    @discardableResult
    func send(_ message: ClientMessage, id: String?) -> Bool { false }
}

@MainActor
struct NotificationTapTests {
    /// A push as CloudKit sends one for the notes subscription, before the notification service
    /// extension has added its link (what `xcrun simctl push` reproduces).
    private func cloudKitPush(thread: String, host: String) -> [AnyHashable: Any] {
        ["aps": ["alert": ["title": "Trek", "loc-key": "%1$@", "loc-args": ["Migrate the schema needs you"]],
                 "mutable-content": 1, "category": "TREK_NOTE"],
         "ck": ["ce": 2, "cid": "iCloud.dev.trek.Trek",
                "qry": ["rid": "note-1", "sid": "trek-notes", "zid": "TrekNotes", "dbs": 1, "fo": 1,
                        "af": ["thread": thread, "host": host, "kind": "needs_you"]]]]
    }

    private func model() -> (AppModel, HostLink) {
        let link = HostLink(paired: .demo, backend: QuietBackend())
        let model = AppModel()
        model.links = [link]
        return (model, link)
    }

    @Test func aCloudKitPushOpensItsThreadOnItsMachine() throws {
        let url = try #require(NotificationTaps.link(cloudKitPush(thread: "t-flaky", host: "mac-1")))
        #expect(url.absoluteString == "trek://open?thread=t-flaky&host=mac-1")
    }

    @Test func theExtensionsLinkWins() throws {
        var info = cloudKitPush(thread: "t-flaky", host: "mac-1")
        info["trekOpen"] = "trek://open?thread=t-other&host=mac-2"
        #expect(NotificationTaps.link(info)?.absoluteString == "trek://open?thread=t-other&host=mac-2")
        #expect(NotificationTaps.link(["aps": ["alert": "Hi"]]) == nil, "another app's push opens nothing")
    }

    @Test func aTapWhileRunningOpensTheThread() {
        let (model, link) = model()
        let taps = NotificationTaps()
        taps.attach { _ = model.openNotification($0) }
        taps.tapped(cloudKitPush(thread: "t-flaky", host: link.id))
        #expect(model.openRequest == link.qualified("t-flaky"))
    }

    @Test func aTapThatLaunchedTheAppWaitsForIt() {
        let (model, link) = model()
        let taps = NotificationTaps()
        taps.tapped(cloudKitPush(thread: "t-flaky", host: link.id))
        #expect(taps.waiting != nil)
        #expect(model.openRequest == nil)
        taps.attach { _ = model.openNotification($0) }
        #expect(taps.waiting == nil)
        #expect(model.openRequest == link.qualified("t-flaky"))
    }

    /// What crashed: iOS's completion handler must be called on the main thread, even when the
    /// delegate is reached from another one.
    @Test func theHandlerRunsOnTheMainThreadFromAnyThread() async {
        let onMain = await withCheckedContinuation { (done: CheckedContinuation<Bool, Never>) in
            DispatchQueue.global().async {
                NotificationTaps.onMain { done.resume(returning: Thread.isMainThread) }
            }
        }
        #expect(onMain)
    }
}
