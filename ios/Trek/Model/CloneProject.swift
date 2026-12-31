import Foundation

/// What to clone, read from what was typed: `owner/repo` on GitHub, or a repository's URL. The
/// computer checks it again (`CloneProjectRequest::check`).
nonisolated struct CloneSource: Equatable, Sendable {
    /// As git takes it.
    var url: String
    /// The repository's own name, for the project and its folder.
    var name: String

    init?(_ typed: String) {
        let typed = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !typed.isEmpty, typed.utf8.count <= 2_048, !typed.hasPrefix("-"),
              !typed.unicodeScalars.contains(where: { $0.properties.isWhitespace || $0.value < 32 || $0.value == 127 }) else { return nil }
        if let scheme = typed.range(of: "://") {
            let rest = typed[scheme.upperBound...]
            guard ["https", "http", "ssh", "git"].contains(typed[..<scheme.lowerBound].lowercased()),
                  !rest.isEmpty, !rest.hasPrefix("-") else { return nil }
            url = Self.repository(typed, after: scheme.upperBound)
        } else if let colon = typed.firstIndex(of: ":") {
            // `user@host:path`: not a path on the computer, nor git's own helpers (`ext::…`).
            let host = typed[..<colon], path = typed[typed.index(after: colon)...]
            guard host.count > 1, !host.contains("/"), !path.isEmpty, !path.hasPrefix(":") else { return nil }
            url = typed
        } else {
            var parts = typed.split(separator: "/", omittingEmptySubsequences: false)
            if parts.last == "" { parts.removeLast() }
            // A page's address pasted without its `https://`.
            if parts.count >= 3, parts[0].contains(".") {
                let full = "https://" + typed
                url = Self.repository(full, after: full.index(full.startIndex, offsetBy: 8))
            } else {
                guard parts.count == 2, parts.allSatisfy({ part in
                    !part.isEmpty && part != "." && part != ".." && part.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || "-_.".contains($0)) }
                }) else { return nil }
                url = "https://github.com/\(parts[0])/\(Self.unsuffixed(parts[1])).git"
            }
        }
        var last = url
        while last.hasSuffix("/") { last.removeLast() }
        name = Self.unsuffixed(last.split(whereSeparator: { $0 == "/" || $0 == ":" }).last ?? "")
        guard !name.isEmpty, name != ".", name != ".." else { return nil }
    }

    /// A page inside a repository on GitHub (its issues, a file) is the repository's.
    private static func repository(_ url: String, after start: String.Index) -> String {
        let parts = url[start...].prefix { $0 != "?" && $0 != "#" }.split(separator: "/")
        guard parts.count >= 3, ["github.com", "www.github.com"].contains(parts[0].lowercased()) else { return url }
        return "https://github.com/\(parts[1])/\(unsuffixed(parts[2])).git"
    }

    private static func unsuffixed(_ s: Substring) -> String { String(s.hasSuffix(".git") ? s.dropLast(4) : s) }

    /// The folder it goes in unless another is typed: its own, in the home folder there. Without the
    /// dots a name starts with (`.github`): the computer takes no hidden folder.
    var folder: String {
        let shown = name.drop { $0 == "." }
        return "~/\(shown.isEmpty ? "repo" : shown)"
    }

    /// `typed` as the computer takes a folder: under the home folder when it isn't said where.
    static func folder(_ typed: String) -> String {
        let typed = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        let absolute = typed.hasPrefix("/") || typed.hasPrefix("~") || typed.dropFirst().hasPrefix(":")
        return typed.isEmpty || absolute ? typed : "~/\(typed)"
    }
}

/// What a clone's messages carry: a line git said, and the project it became.
nonisolated struct CloneWire: Decodable {
    var folder: String?
    var line: String?
    var projectId: String?
}

/// A clone running on a computer, or how the last one ended. Kept by its link, so closing the
/// sheet doesn't lose it: the computer goes on either way.
nonisolated struct CloneRun: Equatable {
    var name: String
    var folder: String
    /// The last thing git said.
    var line = ""
    /// The project it became (its qualified id).
    var project: String?
    /// Why it didn't.
    var error: String?

    var running: Bool { project == nil && error == nil }

    /// How far the part git is at has come, where it says ("Receiving objects:  42% (…)").
    var fraction: Double? {
        guard let percent = line.firstIndex(of: "%") else { return nil }
        let digits = line[..<percent].reversed().prefix { $0.isASCII && $0.isNumber }
        return Int(String(digits.reversed())).map { min(1, Double($0) / 100) }
    }
}

extension AppModel {
    /// Clone `source` into `folder` on `link`'s computer, which adds it as a project. One at a
    /// time on each. With its sheet closed (`cloneShown`), how it ended is said in a toast.
    func clone(_ source: CloneSource, into folder: String, on link: HostLink) {
        guard link.cloning?.running != true else { return }
        let machine = link.name
        link.cloning = CloneRun(name: source.name, folder: folder)
        link.request(.cloneProject(url: source.url, folder: folder, name: source.name)) { [weak self, weak link] reply in
            guard let self, let link else { return }
            switch reply {
            case .cloned(_, let id):
                link.cloning?.project = link.qualified(id)
                if !link.cloneShown { show("Cloned \(source.name) on \(machine)") }
            case .error(_, let code, let text):
                // The computer goes on by itself: its project turns up in the list if it worked.
                link.cloning?.error = code.unsure
                    ? "\(machine) didn't say how it ended. If it worked, \(source.name) turns up among its projects." : text
                if !link.cloneShown { show("Couldn't clone \(source.name): \(link.cloning?.error ?? text)", error: true) }
            default:
                let why = "\(machine) didn't say how it ended."
                link.cloning?.error = why
                if !link.cloneShown { show("Couldn't clone \(source.name): \(why)", error: true) }
            }
        }
    }
}
