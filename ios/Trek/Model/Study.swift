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

    var symbol: String {
        switch self {
        case .learn: "graduationcap"
        case .practice: "pencil.and.list.clipboard"
        case .quiz: "checklist.checked"
        case .solve: "function"
        }
    }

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
