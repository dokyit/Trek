//! Why Trek can't read some of a command line.

use trek_i18n::{Said, said};

/// What reading a line ([`super::shell`]) couldn't follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opaque {
    OpenBracket,
    OpenQuote,
    OpenBacktick,
    LoneBackslash,
    OpenHeredoc,
    /// A here-document in a substitution or arithmetic, its end outside it.
    HeredocLeavesBrackets,
    /// A here-document whose text holds the end of the brackets it's in.
    HeredocPastBrackets,
    /// `<<` in arithmetic, a shift or a here-document.
    HeredocInArithmetic,
    TooManyHeredocs,
    TooDeep,
    TooManyReadings,
    TooMuchArithmetic,
    TooManyPreprocessors,
    NoRedirectTarget,
    GlobQualifier,
    HashInTest,
    QuoteInArithmetic,
    /// Where a `${…}` ends isn't the same in bash and zsh.
    UnsureBrace,
    /// It may expand a variable's value as a pattern, and a glob qualifier in one runs code
    /// (`q='*(e:…:)'; print $~q`).
    HeldPattern,
    /// Something evaluates a value that may hold a quoted `$`.
    HeldValue,
    KnownAtRun,
    Encoded,
    UnseenSource,
    RenamedProgram,
    History,
    /// More work to read than one decision has (see [`super::work`]).
    TooLong,
}

impl Opaque {
    /// Whether Trek stopped reading at a limit of its own: what the line holds past it isn't known.
    pub(super) fn is_limit(self) -> bool {
        matches!(
            self,
            Opaque::TooManyHeredocs
                | Opaque::TooDeep
                | Opaque::TooManyReadings
                | Opaque::TooMuchArithmetic
                | Opaque::TooManyPreprocessors
                | Opaque::TooLong
        )
    }

    /// It in words, for the user and for the agents.
    pub fn said(self) -> Said {
        match self {
            Opaque::OpenBracket => said!("shell-unread-bracket"),
            Opaque::OpenQuote => said!("shell-unread-quote"),
            Opaque::OpenBacktick => said!("shell-unread-backtick"),
            Opaque::LoneBackslash => said!("shell-unread-backslash"),
            Opaque::OpenHeredoc => said!("shell-unread-heredoc"),
            Opaque::HeredocLeavesBrackets => said!("shell-unread-heredoc-inside"),
            Opaque::HeredocPastBrackets => said!("shell-unread-heredoc-past"),
            Opaque::HeredocInArithmetic => said!("shell-unread-heredoc-shift"),
            Opaque::TooManyHeredocs => said!("shell-unread-heredocs"),
            Opaque::TooDeep => said!("shell-unread-depth"),
            Opaque::TooManyReadings => said!("shell-unread-readings"),
            Opaque::TooMuchArithmetic => said!("shell-unread-arithmetic"),
            Opaque::TooManyPreprocessors => said!("shell-unread-preprocessors"),
            Opaque::NoRedirectTarget => said!("shell-unread-redirect"),
            Opaque::GlobQualifier => said!("shell-unread-glob"),
            Opaque::HashInTest => said!("shell-unread-hash"),
            Opaque::QuoteInArithmetic => said!("shell-unread-quote-inside"),
            Opaque::UnsureBrace => said!("shell-unread-brace"),
            Opaque::HeldPattern => said!("shell-unread-pattern"),
            Opaque::HeldValue => said!("shell-unread-value"),
            Opaque::KnownAtRun => said!("shell-unread-at-run"),
            Opaque::Encoded => said!("shell-unread-encoded"),
            Opaque::UnseenSource => said!("shell-unread-source"),
            Opaque::RenamedProgram => said!("shell-unread-renamed"),
            Opaque::History => said!("shell-unread-history"),
            Opaque::TooLong => said!("shell-unread-length"),
        }
    }
}
