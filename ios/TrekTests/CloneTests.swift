import Foundation
import Testing
@testable import Trek

/// Cloning a repository onto a computer: what was typed, the messages, and how it ends.
@MainActor
struct CloneTests {
    @Test func aRepositoryIsReadFromWhatIsTyped() throws {
        for (typed, url, name) in [
            ("octo/trail", "https://github.com/octo/trail.git", "trail"),
            (" octo/trail.git/ ", "https://github.com/octo/trail.git", "trail"),
            ("github.com/octo/trail", "https://github.com/octo/trail.git", "trail"),
            ("https://github.com/octo/trail/tree/main/docs", "https://github.com/octo/trail.git", "trail"),
            ("https://github.com/octo/trail?tab=readme", "https://github.com/octo/trail.git", "trail"),
            ("https://git.example.com/team/deep/trail.git", "https://git.example.com/team/deep/trail.git", "trail"),
            ("git@example.com:octo/trail.git", "git@example.com:octo/trail.git", "trail"),
            ("ssh://git@example.com:22/octo/trail", "ssh://git@example.com:22/octo/trail", "trail"),
        ] {
            let source = try #require(CloneSource(typed), "\(typed)")
            #expect(source.url == url && source.name == name, "\(typed)")
            #expect(source.folder == "~/\(name)")
        }
        // Nothing the computer would refuse, or git would read as something else.
        for typed in ["", "trail", "../trail", "octo/", "/Users/sam/trail", "~/trail", "file:///trail", "ext::sh -c x", "C:/trail",
                      "-u/trail", "octo/tr ail", "https://", "octo/trail\nmore"] {
            #expect(CloneSource(typed) == nil, "\(typed)")
        }
    }

    @Test func aFolderIsUnderTheHomeFolderUnlessItSaysWhere() {
        for (typed, folder) in [("code/trail", "~/code/trail"), ("~/trail", "~/trail"), ("/srv/trail", "/srv/trail"),
                                ("C:\\code\\trail", "C:\\code\\trail"), (" ", "")] {
            #expect(CloneSource.folder(typed) == folder)
        }
    }

    @Test func theFolderOfferedIsNeverAHiddenOne() throws {
        for (typed, folder) in [("octo/trail", "~/trail"), ("octo/.github", "~/github"), ("octo/..config.d", "~/config.d"), ("octo/...", "~/repo")] {
            #expect(try #require(CloneSource(typed)).folder == folder)
        }
    }

    @Test func gitsPercentIsHowFarItIs() {
        func fraction(_ line: String) -> Double? { CloneRun(name: "trail", folder: "~/trail", line: line).fraction }
        #expect(fraction("Receiving objects:  42% (10/24), 3.1 MiB") == 0.42)
        #expect(fraction("Resolving deltas: 100% (9/9), done.") == 1)
        #expect(fraction("Cloning into 'trail'...") == nil && fraction("%") == nil)
    }

    @Test func theMessagesAreTheComputers() throws {
        let sent = ClientMessage.cloneProject(url: "https://github.com/octo/trail.git", folder: "~/trail", name: "trail")
        let object = try #require(try JSONSerialization.jsonObject(with: sent.encoded(id: "4")) as? [String: String])
        #expect(object == ["type": "clone_project", "id": "4", "url": "https://github.com/octo/trail.git", "folder": "~/trail", "name": "trail"])
        guard case .cloneProgress("~/trail", "Receiving objects:  42%") = try ServerMessage.decode(Data(
            #"{"type":"clone_progress","folder":"~/trail","line":"Receiving objects:  42%"}"#.utf8)) else { Issue.record("no progress"); return }
        guard case .cloned("4"?, "p9") = try ServerMessage.decode(Data(#"{"type":"ack","re":"4","project_id":"p9"}"#.utf8)) else {
            Issue.record("no project"); return
        }
        guard case .ack("5"?, "t1"?, _, _) = try ServerMessage.decode(Data(#"{"type":"ack","re":"5","thread_id":"t1"}"#.utf8)) else {
            Issue.record("an ack of another kind"); return
        }
        guard case .error(_, .cloneFailed, "Repository not found.") = try ServerMessage.decode(Data(
            #"{"type":"error","re":"4","code":"clone_failed","message":"Repository not found."}"#.utf8)) else { Issue.record("no error"); return }
    }

    // MARK: How it goes

    private func setUp() -> (AppModel, HostLink) {
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "Studio", hostId: "studio", transport: .plain),
                            backend: RecordingBackend())
        link.connection = .connected
        link.after = { _, _ in }
        let model = AppModel(drafts: DraftStore(url: nil))
        model.links = [link]
        return (model, link)
    }

    @Test func aCloneBecomesAProjectThere() throws {
        let (model, link) = setUp()
        let source = try #require(CloneSource("octo/trail"))
        model.clone(source, into: source.folder, on: link)
        #expect(link.cloning?.running == true)
        // One at a time.
        model.clone(try #require(CloneSource("octo/other")), into: "~/other", on: link)
        #expect(link.cloning?.name == "trail")
        model.handle(.cloneProgress(folder: "~/trail", line: "Receiving objects:  42%"), from: link)
        model.handle(.cloneProgress(folder: "~/other", line: "Not this one"), from: link)
        #expect(link.cloning?.line == "Receiving objects:  42%")
        model.handle(.cloned(re: "1", projectId: "p9"), from: link)
        #expect(link.cloning?.project == link.qualified("p9") && link.cloning?.running == false)
    }

    @Test func aCloneThatFailsSaysWhatGitSaid() throws {
        let (model, link) = setUp()
        let source = try #require(CloneSource("octo/trail"))
        model.clone(source, into: source.folder, on: link)
        model.handle(.error(re: "1", code: .cloneFailed, message: "Repository not found."), from: link)
        #expect(link.cloning?.error == "Repository not found.")
        // Tried again, and the connection went: the computer goes on, so it isn't called a failure.
        model.clone(source, into: source.folder, on: link)
        model.handle(.error(re: "2", code: .dropped, message: "Studio's connection dropped."), from: link)
        #expect(link.cloning?.error?.contains("turns up among its projects") == true)
    }
}
