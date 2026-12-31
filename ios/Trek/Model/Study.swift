import Foundation

/// A study session's kind, as the Mac's Study screen offers them (`trek_core::study::Kind`): the
/// ones whose tutor asks on question cards the phone can answer. Sent as `new_thread.study`.
nonisolated enum StudyKind: String, CaseIterable, Identifiable, Hashable {
    case learn, practice, quiz, solve

    var id: String { rawValue }

    var label: String {
        switch self {
        case .learn: "Learn"
        case .practice: "Practice"
        case .quiz: "Quiz"
        case .solve: "Solve"
        }
    }

    var symbol: String { StudySessions.symbol(of: label) }

    /// What it does, in a line (the Mac's `Kind::blurb`).
    var blurb: String {
        switch self {
        case .learn: "Finds what you already know and teaches the rest step by step"
        case .practice: "Problems that adapt to your working, with hints when you're stuck"
        case .quiz: "A set of questions on a topic, or like a past paper you attach"
        case .solve: "Work through a problem with checked steps and sources"
        }
    }

    /// What the composer asks for (the Mac's `Kind::placeholder`, shortened for a phone).
    var placeholder: String {
        switch self {
        case .learn: "What do you want to learn?"
        case .practice: "What do you want to practise?"
        case .quiz: "What should the quiz cover?"
        case .solve: "What problem do you want to work through?"
        }
    }
}

/// Study sessions among the threads: a session is a thread in no project titled as the Mac titles
/// one (`trek_core::study::title`: "Learn · Ratios"), for every kind the Mac has, not only the
/// four started here. Rows don't say more (the Mac knows one by its study folder).
nonisolated enum StudySessions {
    static let title = "Study"
    static let symbol = TrekSymbol.study
    static let summary = "Learn, practise, take a quiz or solve a problem, with a tutor"
    static let about = "A tutor teaches, quizzes and checks your working on cards you answer here."

    /// The Mac's kinds' labels (`study::Kind::label`).
    static let kinds = ["Learn", "Practice", "Quiz", "Solve", "Research", "Read", "Book", "Lesson"]

    struct Session: Equatable {
        var kind: String
        var topic: String
        var symbol: String { StudySessions.symbol(of: kind) }
    }

    /// What the Mac draws for a kind of session, by its label (its `kind_icon`).
    static func symbol(of kind: String) -> String {
        switch kind {
        case "Practice": TrekSymbol.practice
        case "Quiz": TrekSymbol.quiz
        case "Solve": TrekSymbol.solve
        case "Research": TrekSymbol.research
        case "Read": TrekSymbol.studyRead
        case "Book": TrekSymbol.book
        case "Lesson": TrekSymbol.lesson
        default: TrekSymbol.study
        }
    }

    /// The session `t` is, or nil for any other thread (one in a project, a sub-agent's).
    static func session(_ t: ThreadSummary) -> Session? {
        guard t.parentId == nil, t.project.map({ $0.id.isEmpty || $0.id.hasSuffix(":") }) ?? true else { return nil }
        for kind in kinds where t.title.hasPrefix("\(kind) · ") {
            let topic = String(t.title.dropFirst(kind.count + 3)).trimmingCharacters(in: .whitespaces)
            return Session(kind: kind, topic: topic.isEmpty ? kind : topic)
        }
        return nil
    }

    /// The sessions among `threads`, the latest first.
    static func of(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        threads.filter { session($0) != nil }.sorted { $0.updatedAt > $1.updatedAt }
    }
}
