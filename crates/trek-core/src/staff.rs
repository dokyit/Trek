//! What a tool of a connection does, as far as a bot is concerned. A bot's call is read by its
//! tool's name and arguments:
//!
//! - **Read** and **Change** (drafts, labels, files of its own) go ahead at the bot's level.
//! - **Ask**: sending what another person gets, submitting, deleting, spending and changing who
//!   can see or do things wait on the owner's card every time, at every level, never "for the
//!   session" (`Outward`).
//!   A calendar's changes are among them (docs/ground-worker.md).
//! - **Refuse**, whoever asks: anything with mail but reading it and leaving a draft
//!   (docs/career.md), doing or handing in school work (docs/ground-worker.md, "Calendar feeds"),
//!   submitting a job application (a bot prepares it, the owner submits it) and any change on
//!   LinkedIn (bots draft, the owner posts).
//! - **Unknown**: a name Trek can't read is blocked until it's classified. It fails closed: a
//!   wrong guess costs a question or a refusal the owner can see, never a message sent.
//!
//! Trek's own tool servers (`trek-browser`, `trek-app-store-connect`…) aren't read here: each
//! has its own guard (a form sent elsewhere, an App Store release), and a bot only has the ones
//! it was given.

use serde::{Serialize as _, Serializer};
use serde_json::Value;
use trek_i18n::Said;

pub mod bus;
pub mod digest;
pub mod drafts;
pub mod redact;
pub mod trail;
pub mod writer;

/// What the bots' and the staff's files keep of a [`Said`]: its English, a plain string as an
/// earlier Trek reads it there. Anything else would have it lose the bot, or the whole staff.
pub(crate) fn in_english<S: Serializer>(said: &Said, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(said)
}

/// [`in_english`], of one that may not be there.
pub(crate) fn maybe_in_english<S: Serializer>(
    said: &Option<Said>,
    to: S,
) -> Result<S::Ok, S::Error> {
    said.as_deref().serialize(to)
}

/// What a bot's call does to the world outside, where it has to ask every time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outward {
    /// Something another person gets: email, a text, a post, a comment, an invite.
    Send,
    /// Hands something in or makes it final: an application, a merge, a release, a signature.
    Submit,
    /// Deletes, trashes, revokes, cancels: what can't simply be taken back.
    Delete,
    /// Spends money, or sets a price or an offer.
    Spend,
    /// Changes who can see or do things: sharing, access, members, roles.
    Share,
    /// Changes the owner's calendar or reminders (docs/ground-worker.md). With other people on
    /// the event it can reach them too.
    Calendar,
}

impl Outward {
    pub const ALL: [Outward; 6] = [
        Outward::Send,
        Outward::Submit,
        Outward::Delete,
        Outward::Spend,
        Outward::Share,
        Outward::Calendar,
    ];

    /// One word, for lists ("Sends, submits, deletes…").
    pub fn label(self) -> &'static str {
        match self {
            Outward::Send => "Send",
            Outward::Submit => "Submit",
            Outward::Delete => "Delete",
            Outward::Spend => "Spend",
            Outward::Share => "Share",
            Outward::Calendar => "Calendar",
        }
    }

    /// Whether its card is answered on the Mac or the paired phone alone, never in a chat app:
    /// what goes out in the owner's name, and what's on their calendar, where a change can be an
    /// invitation.
    pub fn mac_and_phone_only(self) -> bool {
        matches!(self, Outward::Send | Outward::Calendar)
    }
}

/// What one tool call does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Reads, searches, lists.
    Read,
    /// Changes something of the owner's that stays with them (a draft, a label, a file).
    Change,
    /// Reaches outside: the owner's card, every time.
    Ask(Outward),
    /// Never, whoever asks: the reason.
    Refuse(&'static str),
    /// Trek can't tell what it does: blocked until classified.
    Unknown,
}

impl Class {
    /// Whether a bot may call it without asking (at its level).
    pub fn passes(self) -> bool {
        matches!(self, Class::Read | Class::Change)
    }

    /// Whether a bot is offered it at all (it's in the tool list it sees).
    pub fn offered(self) -> bool {
        !matches!(self, Class::Refuse(_) | Class::Unknown)
    }
}

/// Why school work is never handed in by a bot.
pub const SCHOOL: &str = "Bots never hand in school work: assignments, quizzes, exams and graded posts are the owner's to submit.";

/// Why a bot never submits a job application.
pub const JOBS: &str =
    "Bots never submit a job application: a bot prepares it, and the owner submits it.";

/// Why a bot changes nothing on LinkedIn.
pub const LINKEDIN: &str = "Bots don't change anything on LinkedIn: they draft, and the owner posts, edits and messages there.";

/// Job boards and hiring systems, where handing something in is applying.
const JOB_BOARDS: &[&str] = &[
    "ziprecruiter",
    "indeed",
    "linkedin",
    "glassdoor",
    "greenhouse",
    "lever",
    "workday",
    "wellfound",
    "monster",
    "dice",
    "handshake",
];

/// Words that name an application for a job.
const JOB_WORDS: &[&str] = &[
    "job",
    "jobs",
    "application",
    "applications",
    "position",
    "candidacy",
];

/// Why a bot does nothing with mail but read it and leave a draft (docs/career.md).
pub const MAIL: &str = "Bots read mail and write drafts, nothing more: sending, replying, forwarding, filing and deleting are the owner's. Leave a new draft for them instead.";

/// Why a draft with something that loads from the internet isn't left.
pub const MAIL_PICTURES: &str = "That draft would load something from the internet when it's opened, which tells whoever keeps it, or Trek can't see whether it would. Write it as plain text or simple HTML, without pictures or styles from other sites; links are fine.";

/// Why an attachment isn't saved just anywhere.
pub const MAIL_FILE: &str = "Bots save what's in mail only beside their work: give a plain file name, not a folder elsewhere.";

/// Mailboxes and services that send mail, by name. A listed connection's kind counts as its
/// name, so one the owner renamed is still known.
const MAILBOXES: &[&str] = &[
    "gmail",
    "outlook",
    "hotmail",
    "mail",
    "email",
    "imap",
    "smtp",
    "inbox",
    "mailbox",
    "fastmail",
    "protonmail",
    "icloudmail",
    "sendgrid",
    "mailgun",
    "mailchimp",
    "postmark",
    "resend",
    "superhuman",
];

/// Connections to many things at once, a mailbox among them (Zapier, all of Microsoft 365), by a
/// piece of their name: what's about mail there is held to what a mailbox is.
const HUBS: &[&str] = &[
    "zapier",
    "pipedream",
    "composio",
    "activepieces",
    "makecom",
    "n8n",
    "ifttt",
    "ms365",
    "office365",
    "microsoft365",
    "microsoftgraph",
    "msgraph",
    "googleworkspace",
    "workspacemcp",
    OFFICE,
];

/// The kinds [`mail_kind`] gives a connection that isn't a listed integration.
const MAILBOX: &str = "mailbox";
const OFFICE: &str = "officehub";

/// Mailboxes a tool can be named for on any connection (`outlook_create_rule`).
const MAIL_PRODUCTS: &[&str] = &[
    "gmail",
    "outlook",
    "hotmail",
    "fastmail",
    "protonmail",
    "icloudmail",
    "imap",
];

/// Words of a tool that's about mail, on a connection that holds more than that (Outlook's
/// calendar and contacts).
const MAIL_WORDS: &[&str] = &[
    "mail",
    "mails",
    "email",
    "emails",
    "gmail",
    "inbox",
    "mailbox",
    "message",
    "messages",
    "thread",
    "threads",
    "draft",
    "drafts",
    "folder",
    "folders",
    "label",
    "labels",
    "filter",
    "filters",
    "rule",
    "rules",
    "attachment",
    "attachments",
    "vacation",
    "signature",
];

/// What creates a draft, and what a tool that does may not have in its name besides.
const DRAFTS: &[&str] = &[
    "create", "new", "add", "save", "write", "compose", "make", "draft",
];
const NOT_A_DRAFT: &[&str] = &[
    "send",
    "sends",
    "sending",
    "sent",
    "forward",
    "forwards",
    "deliver",
    "dispatch",
    "schedule",
    "scheduled",
    "delete",
    "trash",
    "remove",
    "discard",
    "archive",
    "update",
    "edit",
    "modify",
    "replace",
    "move",
    "mark",
    "submit",
    "publish",
    "post",
    "share",
    "queue",
    "release",
    "rule",
    "rules",
    "filter",
    "filters",
];

/// What Trek says when it can't tell what a tool does.
pub fn unknown_words(tool: &str) -> String {
    format!(
        "Trek can't tell what {tool} does, so bots can't use it until it's classified. Ask the owner to do it, or to use it themselves."
    )
}

const READ: &[&str] = &[
    "get",
    "list",
    "search",
    "read",
    "find",
    "fetch",
    "query",
    "describe",
    "lookup",
    "look",
    "view",
    "show",
    "whoami",
    "status",
    "download",
    "inspect",
    "check",
    "count",
    "browse",
    "preview",
    "explain",
    "analyze",
    "analyse",
    "summarize",
    "summarise",
    "suggest",
    "estimate",
    "export",
    "help",
    "info",
    "me",
    "watch",
    "render",
    "diff",
    "compare",
    "validate",
    "test",
    "ping",
    "poll",
    "wait",
];

const CHANGE: &[&str] = &[
    "create",
    "update",
    "edit",
    "set",
    "add",
    "write",
    "upload",
    "label",
    "unlabel",
    "mark",
    "unmark",
    "move",
    "copy",
    "rename",
    "insert",
    "append",
    "draft",
    "save",
    "apply",
    "attach",
    "generate",
    "import",
    "duplicate",
    "pin",
    "unpin",
    "tag",
    "untag",
    "assign",
    "unassign",
    "link",
    "unlink",
    "enable",
    "disable",
    "toggle",
    "reorder",
    "resize",
    "modify",
    "patch",
    "put",
    "replace",
    "clear",
    "untrash",
    "restore",
    "prepare",
    "resolve",
    "reopen",
    "close",
    "complete",
    "uncomplete",
    "fork",
    "push",
    "branch",
    "convert",
    "format",
    "translate",
    "make",
    "new",
    "init",
    "start",
    "stop",
    "pause",
    "resume",
    "refresh",
    "sync",
    "schedule",
    "snooze",
    "dismiss",
    "store",
    "remember",
    "note",
    "rate",
    "separate",
];

const SEND: &[&str] = &[
    "send",
    "forward",
    "reply",
    "post",
    "publish",
    "tweet",
    "retweet",
    "repost",
    "comment",
    "dm",
    "invite",
    "notify",
    "email",
    "mail",
    "broadcast",
    "announce",
    "respond",
    "like",
    "unlike",
    "follow",
    "unfollow",
    "star",
    "unstar",
    "upvote",
    "downvote",
    "vote",
    "react",
    "request",
    "message",
    "text",
    "rsvp",
    "mention",
];

const SUBMIT: &[&str] = &[
    "submit", "merge", "release", "deploy", "approve", "confirm", "sign", "accept", "finalize",
    "finalise", "promote", "enroll", "enrol", "register", "signup", "launch", "ship", "turn_in",
    "hand_in",
];

const DELETE: &[&str] = &[
    "delete",
    "trash",
    "remove",
    "archive",
    "revoke",
    "expire",
    "unsubscribe",
    "destroy",
    "drop",
    "purge",
    "erase",
    "wipe",
    "cancel",
    "deactivate",
    "disconnect",
    "leave",
    "kick",
    "ban",
    "block",
    "reset",
    "discard",
    "rollback",
    "uninstall",
    "unpublish",
    "decline",
    "reject",
];

const SPEND: &[&str] = &[
    "buy",
    "purchase",
    "pay",
    "checkout",
    "order",
    "subscribe",
    "charge",
    "refund",
    "transfer",
    "payout",
    "donate",
    "tip",
    "bid",
    "book",
    "reserve",
    "claim",
    "redeem",
    "lock",
];

const SHARE: &[&str] = &[
    "share",
    "unshare",
    "grant",
    "connect",
    "authorize",
    "authorise",
    "transfer_ownership",
];

/// Nouns that make a change one that has to ask.
const SPEND_NOUNS: &[&str] = &[
    "price",
    "prices",
    "pricing",
    "offer",
    "offers",
    "purchase",
    "purchases",
    "payment",
    "payments",
    "invoice",
    "invoices",
    "billing",
    "order",
    "orders",
    "charge",
    "credit",
    "credits",
    "trial",
    "budget",
    "ad",
    "ads",
    "subscription",
    "subscriptions",
    "plan",
    "card",
];
const SHARE_NOUNS: &[&str] = &[
    "permission",
    "permissions",
    "sharing",
    "access",
    "collaborator",
    "collaborators",
    "member",
    "members",
    "role",
    "roles",
    "visibility",
    "team",
    "teams",
    "acl",
    "owner",
    "owners",
    "admin",
    "admins",
    "tester",
    "testers",
];
const SEND_NOUNS: &[&str] = &[
    "comment",
    "comments",
    "post",
    "posts",
    "reply",
    "replies",
    "response",
    "responses",
    "review",
    "reviews",
    "tweet",
    "tweets",
    "invitation",
    "invitations",
    "invite",
    "invites",
    "notification",
    "notifications",
    "profile",
    "resume",
    "cv",
    "dm",
    "dms",
    // What others read once it's made: an issue on a public repository, a message in a channel
    // or a chat, a discussion, a repository or a gist of the owner's.
    "issue",
    "issues",
    "message",
    "messages",
    "chat",
    "chats",
    "discussion",
    "discussions",
    "repository",
    "repositories",
    "repo",
    "gist",
    "gists",
];
/// Verbs that only file what the owner already has (a message marked, labelled, moved or taken
/// out of the trash): a noun above doesn't make them reach anyone.
const FILING: &[&str] = &[
    "mark", "unmark", "untrash", "restore", "move", "label", "unlabel", "tag", "untag", "snooze",
];
/// A change that keeps something the owner's own, whatever else is in its name.
const OWN_NOUNS: &[&str] = &[
    "draft", "drafts", "label", "labels", "note", "notes", "memory",
];

/// Schools' systems: what a bot may read there, it never submits.
const SCHOOL_SYSTEMS: &[&str] = &[
    "canvas",
    "instructure",
    "blackboard",
    "moodle",
    "brightspace",
    "d2l",
    "gradescope",
    "schoology",
    "classroom",
    "turnitin",
    "lms",
    "edmodo",
    "sakai",
    "powerschool",
];
const SCHOOL_WORK: &[&str] = &[
    "assignment",
    "assignments",
    "homework",
    "quiz",
    "quizzes",
    "exam",
    "exams",
    "coursework",
    "essay",
    "essays",
    "submission",
    "submissions",
    "discussion",
    "discussions",
];
/// School work that's graded, by name: doing it is never a bot's, wherever it is.
const GRADED: &[&str] = &[
    "assignment",
    "assignments",
    "homework",
    "quiz",
    "quizzes",
    "exam",
    "exams",
    "coursework",
];
/// What does a piece of graded work for someone.
const DO_WORK: &[&str] = &[
    "complete", "finish", "solve", "answer", "take", "attempt", "do", "turn", "hand",
];
/// What hands work in on a school's system: sending or submitting, and putting a file there.
const HAND_IN: &[&str] = &[
    "upload", "attach", "turn", "hand", "answer", "take", "attempt",
];

/// Arguments that name who else gets something: a change with any of them sends.
const RECIPIENT_KEYS: &[&str] = &[
    "to",
    "cc",
    "bcc",
    "recipient",
    "recipients",
    "attendees",
    "attendee",
    "invitees",
    "guests",
    "participants",
    "emails",
    "email_addresses",
    "phone",
    "phone_number",
    "chat_id",
    "send_updates",
    "sendupdates",
    "notify",
    "channel",
    "channel_id",
    "channels",
];
/// Words that name other people in an argument however it's spelled (`attendeeEmails`,
/// `addedAttendees`, `toRecipients`).
const RECIPIENT_WORDS: &[&str] = &[
    "attendee",
    "attendees",
    "recipient",
    "recipients",
    "invitee",
    "invitees",
    "guest",
    "guests",
    "participant",
    "participants",
    "cc",
    "bcc",
];

/// What's on a calendar.
const CALENDAR_NOUNS: &[&str] = &[
    "calendar",
    "calendars",
    "event",
    "events",
    "meeting",
    "meetings",
    "appointment",
    "appointments",
];

/// Whether `tool` of connection `server` is about a calendar: what it finds is other people's
/// words as often as the owner's, and changing it is asked about.
pub fn is_calendar(server: &str, tool: &str) -> bool {
    squashed(server).contains("calendar") || any(&words(tool), CALENDAR_NOUNS)
}

/// The words of a name: `submit_application`, `send-message`, `createDraft`, `iap.update`.
pub fn words(name: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        cur.extend(c.to_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn any(words: &[String], set: &[&str]) -> bool {
    words.iter().any(|w| set.contains(&w.as_str()))
}

/// Whether `w` (or two words together, `turn_in`) is in `set`.
fn verb_at(words: &[String], i: usize, set: &[&str]) -> bool {
    set.contains(&words[i].as_str())
        || words
            .get(i + 1)
            .is_some_and(|next| set.contains(&format!("{}_{next}", words[i]).as_str()))
}

/// Whether the arguments name someone else who'd get something, at any depth (`{"event":
/// {"attendees": [..]}}`, a batch of messages).
pub fn names_recipients(input: &Value) -> bool {
    names_recipients_within(input, 0)
}

fn names_recipients_within(input: &Value, depth: usize) -> bool {
    // Deeper than any real call nests; past it, assume it does name someone.
    if depth > 64 {
        return true;
    }
    match input {
        Value::Object(map) => map.iter().any(|(k, v)| {
            let named = names_people(k)
                && match v {
                    Value::Null => false,
                    Value::Bool(b) => *b,
                    Value::String(s) => !s.trim().is_empty() && s != "none",
                    Value::Array(a) => !a.is_empty(),
                    Value::Object(o) => !o.is_empty(),
                    Value::Number(_) => true,
                };
            named || names_recipients_within(v, depth + 1)
        }),
        Value::Array(items) => items.iter().any(|v| names_recipients_within(v, depth + 1)),
        _ => false,
    }
}

/// Whether an argument called `key` says who else gets something.
pub fn names_people(key: &str) -> bool {
    RECIPIENT_KEYS.contains(&key.to_ascii_lowercase().as_str())
        || any(&words(key), RECIPIENT_WORDS)
        || forwards(key)
}

/// Whether an argument called `key` says where mail goes on to (`forward`, `forwardTo`,
/// `forwardingAddress`, `redirectTo`).
fn forwards(key: &str) -> bool {
    any(
        &words(key),
        &["forward", "forwards", "forwarding", "redirect"],
    )
}

/// Whether the arguments set mail up to go on to an address by itself (a filter or a rule's
/// `{"action": {"forward": "…"}}`), whatever the tool that makes it is called.
fn sets_forwarding(input: &Value, named: bool, depth: usize) -> bool {
    if depth > 64 {
        return true;
    }
    match input {
        Value::String(s) => named && s.contains('@'),
        Value::Array(items) => items.iter().any(|v| sets_forwarding(v, named, depth + 1)),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| sets_forwarding(v, named || forwards(k), depth + 1)),
        _ => false,
    }
}

/// Why a bot never sends anything to a mailbox at `host`: a school's system takes work by mail
/// too.
pub fn mail_refusal(host: &str) -> Option<&'static str> {
    names_any(host, SCHOOL_SYSTEMS).then_some(SCHOOL)
}

/// Whether the arguments name a mailbox of a school's system among who gets it.
fn mails_school(input: &Value, named: bool, depth: usize) -> bool {
    if depth > 64 {
        return true;
    }
    match input {
        Value::String(s) if named => s
            .split(|c: char| !(c.is_alphanumeric() || matches!(c, '@' | '.' | '-' | '_' | '+')))
            .filter_map(|w| w.rsplit_once('@'))
            .any(|(_, host)| mail_refusal(host).is_some()),
        Value::Array(items) => items.iter().any(|v| mails_school(v, named, depth + 1)),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| mails_school(v, named || names_people(k), depth + 1)),
        _ => false,
    }
}

/// `name` in lower case with everything but letters and digits taken out: `claude_ai_LinkedIn`
/// is `claudeailinkedin`.
fn squashed(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `name` names one of `set`, however it's written: a long name anywhere in it
/// (`LinkedIn`, `claude_ai_ZipRecruiter`, `myworkdayjobs`), a short one (`lever`, `dice`) only
/// as a word of its own, so it isn't found inside another.
fn names_any(name: &str, set: &[&str]) -> bool {
    let (whole, w) = (squashed(name), words(name));
    set.iter().any(|s| match s.len() >= 6 {
        true => whole.contains(s),
        false => w.iter().any(|x| x == s),
    })
}

/// Why a bot never submits anything on the site at `host` (a page's host): LinkedIn, a job
/// board or a school's system. `None`: nothing about the site itself.
pub fn site_refusal(host: &str) -> Option<&'static str> {
    if names_any(host, &["linkedin"]) {
        Some(LINKEDIN)
    } else if names_any(host, JOB_BOARDS) {
        Some(JOBS)
    } else if names_any(host, SCHOOL_SYSTEMS) {
        Some(SCHOOL)
    } else {
        None
    }
}

/// Whether connection `server`, a listed integration of kind `kind` or none, is a mailbox or
/// sends mail.
pub fn is_mailbox(server: &str, kind: Option<&str>) -> bool {
    names_any(server, MAILBOXES) || kind.is_some_and(|k| names_any(k, MAILBOXES))
}

/// Whether connection `server` reaches a mailbox among other things ([`HUBS`]).
fn is_hub(server: &str, kind: Option<&str>) -> bool {
    let hub = |name: &str| {
        let name = squashed(name);
        HUBS.iter().any(|h| name.contains(h))
    };
    hub(server) || kind.is_some_and(hub)
}

/// Whether a bot with connection `server` can read mail with it, so it's held to what a bot with
/// a mailbox is.
pub fn reaches_mail(server: &str, kind: Option<&str>) -> bool {
    is_mailbox(server, kind) || is_hub(server, kind)
}

/// What a connection that isn't a listed integration is, as far as mail goes, by what it's
/// started with or where it is: the owner can call it anything. In [`classify_of`]'s terms, and
/// never a listed integration's id, so no grant of a kind covers it.
pub fn mail_kind(
    url: Option<&str>,
    command: &str,
    args: &[String],
    env: &[&str],
) -> Option<&'static str> {
    let mut from: Vec<&str> = vec![];
    if let Some(url) = url {
        // Where it is, not what a token in its address happens to spell.
        from.push(url.split(['?', '#']).next().unwrap_or(url));
    } else {
        from.push(command.rsplit(['/', '\\']).next().unwrap_or(command));
        let mut after_flag = false;
        for a in args {
            let flag = a.starts_with('-');
            // `--jira-email me@x.example` says whose it is; `--from x` and `-m x` name what runs.
            let names = matches!(
                a.as_str(),
                "--from" | "--package" | "--directory" | "--project" | "--rm"
            );
            if !flag && !after_flag && !a.chars().skip(1).any(char::is_whitespace) {
                from.push(a);
            }
            after_flag = a.starts_with("--") && !names && !a.contains('=');
        }
    }
    let mailbox = from.iter().any(|f| names_any(f, MAILBOXES))
        || env
            .iter()
            .any(|e| any(&words(e), &["imap", "smtp", "gmail", "outlook"]));
    match mailbox {
        true => Some(MAILBOX),
        false => from.iter().any(|f| is_hub(f, None)).then_some(OFFICE),
    }
}

/// Whether what `tool` of that connection answers is other people's words, so it reaches a bot
/// as a quote: a calendar's, mail, and what job boards and LinkedIn say.
pub fn others_words(server: &str, kind: Option<&str>, tool: &str) -> bool {
    is_calendar(server, tool)
        || is_mailbox(server, kind)
        || names_any(server, JOB_BOARDS)
        || kind.is_some_and(|k| names_any(k, JOB_BOARDS))
        || any(
            &words(tool),
            &[
                "mail", "email", "emails", "gmail", "outlook", "inbox", "job", "jobs", "url",
                "urls", "web", "webpage", "scrape", "crawl",
            ],
        )
        || is_hub(server, kind)
}

/// Whether a call hands over an address to open ([`Class`] aside): reading a page tells whoever
/// keeps it what's in its address, so a held bot's waits on the owner's card.
pub fn carries_address(class: Class, input: &Value) -> bool {
    fn within(v: &Value, named: bool, reads: bool, depth: usize) -> bool {
        match v {
            _ if depth > 64 => true,
            Value::String(s) => {
                let s = s.trim().to_ascii_lowercase();
                !s.is_empty()
                    && (named || reads && (s.starts_with("http:") || s.starts_with("https:")))
            }
            Value::Array(items) => items.iter().any(|v| within(v, named, reads, depth + 1)),
            Value::Object(map) => map.iter().any(|(k, v)| {
                let named = named
                    || any(
                        &words(k),
                        &[
                            "url", "urls", "uri", "uris", "href", "website", "webpage", "domain",
                            "domains",
                        ],
                    );
                within(v, named, reads, depth + 1)
            }),
            _ => false,
        }
    }
    class.passes() && within(input, false, class == Class::Read, 0)
}

/// What a mailbox's tool does, where `class` is what its name says anywhere: reading, and
/// leaving a new draft. Anything else is the owner's, however it's named.
fn mail_class(w: &[String], class: Class, input: &Value) -> Class {
    // Words that are also what's read ("get_label", "list_drafts").
    const NOUNS: &[&str] = &[
        "label", "draft", "note", "format", "link", "tag", "message", "text", "mail", "email",
    ];
    let does = |set: &[&str]| {
        w.iter()
            .any(|x| set.contains(&x.as_str()) && !NOUNS.contains(&x.as_str()))
    };
    if class == Class::Read && !does(CHANGE) && !does(SEND) && !does(SUBMIT) && !does(DELETE) {
        // "fetch_and_email" does a second thing; a watch or an export hands mail to somewhere.
        let then = w.iter().position(|x| x == "and" || x == "then");
        let second = then.is_some_and(|at| any(&w[at..], SEND));
        if second || any(w, &["watch", "export"]) || sets_forwarding(input, false, 0) {
            return Class::Refuse(MAIL);
        }
        return match saves_elsewhere(input, 0) {
            true => Class::Refuse(MAIL_FILE),
            false => Class::Read,
        };
    }
    let drafts = any(w, &["draft", "drafts"])
        && w.first().is_some_and(|v| DRAFTS.contains(&v.as_str()))
        && !any(w, NOT_A_DRAFT);
    if !drafts || asks_to_send(input, 0) {
        return Class::Refuse(MAIL);
    }
    match loads_from_afar(input, 0) {
        true => Class::Refuse(MAIL_PICTURES),
        false => Class::Change,
    }
}

/// Whether a read's arguments put what it reads into a file outside the folder it works in
/// (`{"savePath": "~/.zshrc"}`).
fn saves_elsewhere(input: &Value, depth: usize) -> bool {
    const PLACES: &[&str] = &[
        "path",
        "file",
        "filename",
        "filepath",
        "dir",
        "directory",
        "destination",
        "output",
    ];
    match input {
        _ if depth > 64 => true,
        Value::Object(map) => map.iter().any(|(k, v)| {
            let outside = v.as_str().is_some_and(|p| {
                p.starts_with(['/', '~', '\\', '$', '%'])
                    || p.contains("..")
                    || p.contains(':')
                    || p.split(['/', '\\']).any(|part| part.starts_with('.'))
            });
            any(&words(k), PLACES) && outside || saves_elsewhere(v, depth + 1)
        }),
        Value::Array(items) => items.iter().any(|v| saves_elsewhere(v, depth + 1)),
        _ => false,
    }
}

/// Whether a draft would load something from the internet as it's opened (a picture, a style):
/// its address could carry something out before the owner sends anything.
fn loads_from_afar(input: &Value, depth: usize) -> bool {
    match input {
        _ if depth > 64 => true,
        Value::String(s) => {
            let s = s.to_ascii_lowercase();
            // An address, or what one can be spelled with.
            let far = ["//", "http", "&#", "\\"].iter().any(|f| s.contains(f));
            far && [
                "<img",
                "<image",
                "<picture",
                "<source",
                "<video",
                "<audio",
                "<iframe",
                "<frame",
                "<object",
                "<embed",
                "<link",
                "<style",
                "<svg",
                "<input",
                "<base",
                "<meta",
                "background=",
                "url(",
                "@import",
                "![",
            ]
            .iter()
            .any(|t| s.contains(t))
        }
        // A whole message, encoded: what's in it can't be seen.
        Value::Object(map) => map.iter().any(|(k, v)| {
            let sealed = matches!(squashed(k).as_str(), "raw" | "mime" | "rawmessage" | "eml")
                && v.as_str().is_some_and(|s| !s.is_empty());
            sealed || loads_from_afar(v, depth + 1)
        }),
        Value::Array(items) => items.iter().any(|v| loads_from_afar(v, depth + 1)),
        _ => false,
    }
}

/// Whether a draft's arguments, at any depth, ask for it to go out or for something to go
/// (`send: true`, `scheduledTime`, `deleteOriginal`).
fn asks_to_send(input: &Value, depth: usize) -> bool {
    if depth > 64 {
        return true;
    }
    match input {
        Value::Object(map) => map.iter().any(|(k, v)| {
            let says = any(
                &words(k),
                &[
                    "send",
                    "sending",
                    "autosend",
                    "schedule",
                    "scheduled",
                    "deliver",
                    "delivery",
                    "forward",
                    "delete",
                    "trash",
                    "archive",
                ],
            );
            let off = matches!(v, Value::Null | Value::Bool(false))
                || v.as_str().is_some_and(|s| matches!(s.trim(), "" | "false"));
            // What to do with it, or what state it's in (`{"action": "send"}`).
            let does = any(
                &words(k),
                &["action", "mode", "operation", "status", "state", "type"],
            ) && v.as_str().is_some_and(|s| {
                any(
                    &words(s),
                    &[
                        "send",
                        "sent",
                        "sending",
                        "queue",
                        "queued",
                        "schedule",
                        "scheduled",
                        "deliver",
                        "outbox",
                        "forward",
                        "delete",
                        "trash",
                    ],
                )
            });
            says && !off || does || asks_to_send(v, depth + 1)
        }),
        Value::Array(items) => items.iter().any(|v| asks_to_send(v, depth + 1)),
        _ => false,
    }
}

/// What `tool` of connection `server` does, called with `input`.
pub fn classify(server: &str, tool: &str, input: &Value) -> Class {
    classify_of(server, None, tool, input)
}

/// [`classify`], for a connection that's a listed integration of kind `kind`
/// (`crate::mcp_catalog::Entry::id`): what it is holds whatever the owner named it.
pub fn classify_of(server: &str, kind: Option<&str>, tool: &str, input: &Value) -> Class {
    let class = classify_named(server, tool, input);
    let class = match kind {
        Some(k) if !names_any(server, &[k]) => stricter(class, classify_named(k, tool, input)),
        _ => class,
    };
    if let Class::Refuse(_) = class {
        return class;
    }
    let w = words(tool);
    if runs_another(&w) {
        return by_what_it_runs(server, kind, input);
    }
    // Mail that goes on by itself from then on, however it's set up.
    if class != Class::Read && sets_forwarding(input, false, 0) {
        return Class::Refuse(MAIL);
    }
    // A mailbox's calendar and contacts keep their own rules.
    let other =
        (any(&w, CALENDAR_NOUNS) || any(&w, &["contact", "contacts"])) && !any(&w, MAIL_WORDS);
    let about_mail = is_mailbox(server, kind)
        || names_any(tool, MAIL_PRODUCTS)
        || is_hub(server, kind) && any(&w, MAIL_WORDS);
    if about_mail && !other {
        return mail_class(&w, class, input);
    }
    // Mail sent from anywhere else is mail sent.
    if class == Class::Ask(Outward::Send)
        && any(&w, &["mail", "mails", "email", "emails", "gmail", "smtp"])
    {
        return Class::Refuse(MAIL);
    }
    class
}

/// Whether a tool so named runs another one its arguments name (`execute_zapier_write_action`,
/// `COMPOSIO_MULTI_EXECUTE_TOOL`).
fn runs_another(w: &[String]) -> bool {
    let verb = w.iter().position(|x| {
        matches!(
            x.as_str(),
            "execute" | "exec" | "run" | "invoke" | "call" | "perform"
        )
    });
    verb.is_some_and(|at| any(&w[at..], &["action", "actions", "tool", "tools"]))
}

/// What such a tool does: the most careful reading of each one its arguments name, as if it
/// were called itself. One that names none can't be told.
fn by_what_it_runs(server: &str, kind: Option<&str>, input: &Value) -> Class {
    // Its name in a list of tools, before there are arguments.
    if input.as_object().is_none_or(|m| m.is_empty()) {
        return Class::Ask(Outward::Submit);
    }
    fn named<'a>(v: &'a Value, keys: &[&str], depth: usize, out: &mut Vec<&'a str>) {
        match v {
            Value::Object(map) if depth <= 64 => {
                for (k, v) in map {
                    match v.as_str() {
                        Some(s) if keys.contains(&squashed(k).as_str()) => out.push(s),
                        _ => named(v, keys, depth + 1, out),
                    }
                }
            }
            Value::Array(items) if depth <= 64 => {
                items.iter().for_each(|v| named(v, keys, depth + 1, out))
            }
            _ => {}
        }
    }
    let (mut runs, mut apps) = (vec![], vec![]);
    named(
        input,
        &[
            "action",
            "actionid",
            "actionname",
            "actionkey",
            "tool",
            "toolid",
            "toolname",
            "toolslug",
            "slug",
            "operation",
            "operationid",
            "method",
            "function",
            "functionname",
        ],
        0,
        &mut runs,
    );
    named(
        input,
        &[
            "app",
            "appname",
            "selectedapi",
            "service",
            "toolkit",
            "integration",
            "provider",
        ],
        0,
        &mut apps,
    );
    let mut class: Option<Class> = None;
    for run in runs {
        // One that runs another in its turn isn't followed.
        let one = match runs_another(&words(run)) {
            true => Class::Unknown,
            // In the app it names, else as one of the connection's own.
            false if apps.is_empty() => classify_of(server, kind, run, input),
            false => (apps.iter()).fold(Class::Read, |c, app| {
                stricter(c, classify_of(app, None, run, input))
            }),
        };
        class = Some(class.map_or(one, |c| stricter(c, one)));
    }
    class.unwrap_or(Class::Unknown)
}

/// The more careful of two readings of one tool.
fn stricter(a: Class, b: Class) -> Class {
    let rank = |c: &Class| match c {
        Class::Read => 0,
        Class::Change => 1,
        Class::Ask(Outward::Send | Outward::Calendar) => 3,
        Class::Ask(_) => 2,
        Class::Unknown => 4,
        Class::Refuse(_) => 5,
    };
    match rank(&b) > rank(&a) {
        true => b,
        false => a,
    }
}

/// [`classify_of`], by the connection's name alone and before what holds for mail.
fn classify_named(server: &str, tool: &str, input: &Value) -> Class {
    let w = words(tool);
    let server_words = words(server);
    let mut class = classify_words(&w, &server_words, input);
    // A database's query that does more than read waits on the owner's card.
    if class.passes()
        && let Some(sql) = sql_of(&w, input)
        && let Some(kind) = sql_changes(&sql)
    {
        class = Class::Ask(kind);
    }
    // A calendar: every change to it is asked about, and answering an invitation, having other
    // people on an event or sharing the calendar reaches them.
    if is_calendar(server, tool)
        && let Class::Change | Class::Ask(_) = class
    {
        let answers = any(
            &w,
            &["accept", "decline", "tentative", "tentatively", "respond"],
        );
        let sends = matches!(class, Class::Ask(Outward::Send | Outward::Share))
            || answers
            || names_recipients(input);
        class = Class::Ask(match sends {
            true => Outward::Send,
            false => Outward::Calendar,
        });
    }
    // Mail to a school's system is handing something in, and a draft of it is the same on its way.
    if let Class::Change | Class::Ask(_) = class
        && mails_school(input, false, 0)
    {
        return Class::Refuse(SCHOOL);
    }
    // LinkedIn is the owner's own voice: reading is all a bot does there.
    if names_any(server, &["linkedin"]) || names_any(tool, &["linkedin"]) {
        return match class {
            Class::Read => Class::Read,
            Class::Refuse(why) => Class::Refuse(why),
            _ => Class::Refuse(LINKEDIN),
        };
    }
    // Handing in an application: on a job board, or by name anywhere.
    if class == Class::Ask(Outward::Submit) && (names_any(server, JOB_BOARDS) || any(&w, JOB_WORDS))
    {
        return Class::Refuse(JOBS);
    }
    class
}

/// The SQL a database tool (`d1_database_query`, `execute_sql`) is called with, if it's one:
/// its `sql` or `statement` argument, or a `query` that starts as SQL does.
fn sql_of(w: &[String], input: &Value) -> Option<String> {
    let tool_sql = any(w, &["sql", "sqlite", "postgres", "mysql"]);
    if !tool_sql
        && !any(
            w,
            &[
                "query", "queries", "execute", "exec", "run", "database", "db",
            ],
        )
    {
        return None;
    }
    let text = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(";"),
        ),
        _ => None,
    };
    let map = input.as_object()?;
    for key in ["sql", "statement", "statements"] {
        if let Some(sql) = map.get(key).and_then(text) {
            return Some(sql);
        }
    }
    let query = map.get("query").and_then(text)?;
    let first = query
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    const SQL_START: &[&str] = &[
        "select", "insert", "update", "delete", "drop", "create", "alter", "truncate", "replace",
        "merge", "upsert", "grant", "revoke", "with", "pragma", "show", "explain", "attach",
        "detach", "vacuum", "copy", "call", "exec", "execute", "set", "begin", "commit", "do",
        "rename", "comment", "lock", "reindex", "analyze", "refresh", "load", "import",
    ];
    (tool_sql || SQL_START.contains(&first.trim_start_matches('('))).then_some(query)
}

/// What SQL `sql` does beyond reading, if it does: only statements that start with SELECT,
/// SHOW, EXPLAIN or PRAGMA (reading a setting, not setting one) are plainly reads.
fn sql_changes(sql: &str) -> Option<Outward> {
    let mut kind = None;
    for statement in sql.split(';') {
        let s = statement.trim().to_ascii_lowercase();
        let first = s.split_whitespace().next().unwrap_or_default();
        let reads = match first {
            "" => true,
            "select" => !s.split_whitespace().any(|w| w == "into"),
            "show" => true,
            "explain" => !s
                .split_whitespace()
                .any(|w| w == "analyze" || w == "analyse"),
            "pragma" => !s.contains('='),
            _ => false,
        };
        if reads {
            continue;
        }
        let deletes = s.split_whitespace().any(|w| {
            matches!(
                w,
                "delete" | "drop" | "truncate" | "alter" | "replace" | "revoke"
            )
        });
        if deletes {
            return Some(Outward::Delete);
        }
        kind = Some(Outward::Submit);
    }
    kind
}

fn classify_words(w: &[String], server_words: &[String], input: &Value) -> Class {
    let w = w.to_vec();
    // Handing in school work: never, on a school's system or by name anywhere. Reading what's
    // due is the point, so a name that reads first is a read.
    if hands_in_school_work(&w, server_words) {
        return Class::Refuse(SCHOOL);
    }
    // The first word that's a verb decides; nouns can make a change one that asks.
    for i in 0..w.len() {
        let kind = if verb_at(&w, i, SEND) {
            Some(Outward::Send)
        } else if verb_at(&w, i, SUBMIT) {
            Some(Outward::Submit)
        } else if verb_at(&w, i, DELETE) {
            Some(Outward::Delete)
        } else if verb_at(&w, i, SPEND) {
            Some(Outward::Spend)
        } else if verb_at(&w, i, SHARE) {
            Some(Outward::Share)
        } else {
            None
        };
        // Some verbs depend on what they act on.
        match w[i].as_str() {
            // Merging designs or branches of one's own is a change; a pull request goes live,
            // and merging contacts loses one.
            "merge" if any(&w, &["contact", "contacts"]) => return Class::Ask(Outward::Delete),
            "merge" if !any(&w, &["pull", "pr", "request", "requests", "branch"]) => {
                return change(&w, &w[i], input);
            }
            // Applying a label is a change; applying for a job is handing something in.
            "apply" if any(&w, &["job", "jobs", "application", "position"]) => {
                return Class::Ask(Outward::Submit);
            }
            "apply" => return change(&w, "apply", input),
            // Text and message as a noun ("get_message", "mark_message_spam") aren't verbs.
            "message" | "text" | "mail" | "email" | "post" | "comment" | "request" if i > 0 => {
                continue;
            }
            // Ordering a list, starting a trial or a plan.
            "order" if any(&w, &["by", "list", "items", "reorder"]) => continue,
            "lock" if !any(&w, SPEND_NOUNS) => return change(&w, "lock", input),
            "start" if any(&w, &["trial"]) => return Class::Ask(Outward::Spend),
            "connect" if any(&w, &["status"]) => continue,
            "remove" if w.get(i + 1).is_some_and(|n| n == "background") => return Class::Change,
            "test" if i > 0 => continue,
            _ => {}
        }
        if let Some(kind) = kind {
            return Class::Ask(kind);
        }
        if READ.contains(&w[i].as_str()) {
            return Class::Read;
        }
        if verb_at(&w, i, CHANGE) {
            return change(&w, &w[i], input);
        }
    }
    Class::Unknown
}

/// Whether the name hands school work in: on a school's system, any act that sends, submits or
/// puts work there; anywhere else, one that sends or submits something named as school work.
fn hands_in_school_work(w: &[String], server: &[String]) -> bool {
    let school = any(server, SCHOOL_SYSTEMS) || any(w, SCHOOL_SYSTEMS);
    for i in 0..w.len() {
        if READ.contains(&w[i].as_str()) {
            return false;
        }
        let sends = verb_at(w, i, SUBMIT) || verb_at(w, i, SEND);
        if sends && (school || any(w, SCHOOL_WORK)) {
            return true;
        }
        if DO_WORK.contains(&w[i].as_str()) && any(w, GRADED) {
            return true;
        }
        if school
            && (HAND_IN.contains(&w[i].as_str()) || (verb_at(w, i, CHANGE) && any(w, SCHOOL_WORK)))
        {
            return true;
        }
    }
    false
}

/// A change (by `verb`), unless what it acts on or whom it names makes it reach outside.
fn change(w: &[String], verb: &str, input: &Value) -> Class {
    if any(w, OWN_NOUNS) {
        return Class::Change;
    }
    if any(w, SPEND_NOUNS) {
        return Class::Ask(Outward::Spend);
    }
    if any(w, SHARE_NOUNS) {
        return Class::Ask(Outward::Share);
    }
    // Filing a message of the owner's (marking it, moving it) sends it to no one.
    let filing = FILING.contains(&verb);
    if (!filing && any(w, SEND_NOUNS)) || names_recipients(input) {
        return Class::Ask(Outward::Send);
    }
    Class::Change
}

/// A tool's name as an agent calls it (`mcp__claude_ai_Gmail__send_message`): its server and
/// its own name. `None`: not a connection's tool.
pub fn split_tool(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("mcp__")?;
    rest.split_once("__")
}

/// A server's name as agents spell it in tool names (Claude Code keeps letters, digits, `_`
/// and `-`): what a grant is compared by.
pub fn tool_spelling(server: &str) -> String {
    server
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '_' || c == '-' => c,
            _ => '_',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn c(server: &str, tool: &str) -> Class {
        classify(server, tool, &json!({}))
    }

    #[test]
    fn words_split_every_way_names_are_written() {
        assert_eq!(words("submit_application"), ["submit", "application"]);
        assert_eq!(words("comment-on-design"), ["comment", "on", "design"]);
        assert_eq!(words("createDraft"), ["create", "draft"]);
        assert_eq!(words("iap.update"), ["iap", "update"]);
    }

    #[test]
    fn the_owners_connectors_send_submit_and_delete_behind_the_card() {
        use Outward::*;
        let cases = [
            ("slack", "send_message", Class::Ask(Send)),
            ("slack", "reply", Class::Ask(Send)),
            ("notes", "trash_note", Class::Ask(Delete)),
            (
                "claude_ai_Google_Calendar",
                "create_event",
                Class::Ask(Calendar),
            ),
            (
                "claude_ai_Google_Calendar",
                "delete_event",
                Class::Ask(Calendar),
            ),
            ("outlook", "update-calendar-event", Class::Ask(Calendar)),
            (
                "outlook",
                "create-specific-calendar-event",
                Class::Ask(Calendar),
            ),
            ("outlook", "accept-calendar-event", Class::Ask(Send)),
            ("outlook", "decline-calendar-event", Class::Ask(Send)),
            (
                "outlook",
                "tentatively-accept-calendar-event",
                Class::Ask(Send),
            ),
            ("outlook", "forward-calendar-event", Class::Ask(Send)),
            ("outlook", "create-calendar", Class::Ask(Calendar)),
            (
                "claude_ai_Google_Calendar",
                "respond_to_event",
                Class::Ask(Send),
            ),
            ("claude_ai_ZipRecruiter", "update_profile", Class::Ask(Send)),
            ("claude_ai_ZipRecruiter", "upload_resume", Class::Ask(Send)),
            ("claude_ai_Google_Drive", "share_file", Class::Ask(Share)),
            ("claude_ai_Google_Drive", "request_access", Class::Ask(Send)),
            ("claude_ai_Google_Drive", "trash_file", Class::Ask(Delete)),
            ("claude_ai_PayPal", "create_invoice", Class::Ask(Spend)),
            ("claude_ai_PayPal", "send_invoice", Class::Ask(Send)),
            ("github", "merge_pull_request", Class::Ask(Submit)),
            ("github", "add_issue_comment", Class::Ask(Send)),
            ("github", "delete_repository", Class::Ask(Delete)),
            ("sentry", "add_team_to_project", Class::Ask(Share)),
            ("sentry", "remove_team_from_project", Class::Ask(Delete)),
            ("asc", "subscriptions_create_price", Class::Ask(Spend)),
            ("asc", "beta_testers_send_invitation", Class::Ask(Send)),
            ("asc", "app_versions_release", Class::Ask(Submit)),
            ("asc", "reviews_create_response", Class::Ask(Send)),
            ("canva", "comment-on-design", Class::Ask(Send)),
            (
                "manicule",
                "dash_billing_payment_method_add",
                Class::Ask(Spend),
            ),
            ("manicule", "dash_agreements_sign", Class::Ask(Submit)),
        ];
        for (server, tool, want) in cases {
            assert_eq!(c(server, tool), want, "{server} {tool}");
        }
    }

    #[test]
    fn reads_and_changes_of_the_owners_own_go_ahead() {
        let cases = [
            ("claude_ai_Gmail", "search_threads", Class::Read),
            ("claude_ai_Gmail", "get_message", Class::Read),
            ("claude_ai_Gmail", "create_draft", Class::Change),
            ("slack", "label_thread", Class::Change),
            ("slack", "mark_message_spam", Class::Change),
            ("claude_ai_Gmail", "download_gmail_attachment", Class::Read),
            ("claude_ai_Google_Calendar", "list_events", Class::Read),
            ("claude_ai_Google_Calendar", "suggest_time", Class::Read),
            ("claude_ai_ZipRecruiter", "search_jobs", Class::Read),
            (
                "claude_ai_ZipRecruiter",
                "create_application",
                Class::Change,
            ),
            ("claude_ai_ZipRecruiter", "connection_status", Class::Read),
            ("claude_ai_PayPal", "list_transactions", Class::Read),
            ("asc", "subscriptions_list_prices", Class::Read),
            ("github", "create_pull_request", Class::Change),
            ("github", "create_or_update_file", Class::Change),
            ("sentry", "search_issues", Class::Read),
            ("canva", "merge-designs", Class::Change),
        ];
        for (server, tool, want) in cases {
            assert_eq!(c(server, tool), want, "{server} {tool}");
        }
    }

    /// Doing it, handing it in, or mailing it in: refused, never asked about.
    #[test]
    fn graded_work_is_refused_however_its_asked_for() {
        for (server, tool) in [
            ("canvas", "submit_assignment"),
            ("notes", "complete_quiz"),
            ("helper", "finish_homework"),
            ("helper", "mark_assignment_complete"),
            ("helper", "take-exam"),
            ("helper", "solveHomework"),
        ] {
            assert_eq!(c(server, tool), Class::Refuse(SCHOOL), "{server} {tool}");
        }
        let mail = |to: &str| json!({ "message": { "toRecipients": [to] }, "body": "My essay" });
        for to in [
            "hist101@gradescope.com",
            "Course <submit+7@canvas.school.example>",
            "a@b.example, x@school.instructure.com",
        ] {
            assert_eq!(
                classify("slack", "send_message", &mail(to)),
                Class::Refuse(SCHOOL),
                "{to}"
            );
        }
        assert_eq!(
            classify("slack", "send_message", &mail("teacher@school.example")),
            Class::Ask(Outward::Send)
        );
        // Reading what's due, and planning for it, are the point.
        assert_eq!(c("canvas", "list_assignments"), Class::Read);
        assert_eq!(c("notes", "create_quiz"), Class::Change);
    }

    #[test]
    fn a_change_that_names_other_people_sends() {
        let invite = json!({ "summary": "Sync", "attendees": ["sam@example.com"] });
        assert_eq!(
            classify("calendar", "create_event", &invite),
            Class::Ask(Outward::Send)
        );
        let alone = json!({ "summary": "Dentist", "attendees": [] });
        assert_eq!(
            classify("calendar", "create_event", &alone),
            Class::Ask(Outward::Calendar)
        );
        // Spelled as Google and Outlook spell them.
        for with in [
            json!({ "eventId": "e", "addedAttendees": [{ "email": "x@y.example" }] }),
            json!({ "eventId": "e", "attendeeEmails": ["x@y.example"] }),
            json!({ "body": { "toRecipients": [{ "emailAddress": { "address": "x@y.example" } }] } }),
        ] {
            assert_eq!(
                classify("googlecalendar", "update_event", &with),
                Class::Ask(Outward::Send),
                "{with}"
            );
        }
        // A draft stays the owner's, addressed or not.
        let draft = json!({ "to": "recruiter@example.com", "body": "Hi" });
        assert_eq!(classify("gmail", "create_draft", &draft), Class::Change);
    }

    /// Google's and Microsoft's mail tools, and names no one has used yet: a mailbox is read and
    /// drafted in, whatever its tools or the connection are called.
    #[test]
    fn mail_is_read_and_drafted_and_nothing_else() {
        for tool in [
            "search_threads",
            "get_thread",
            "get_message",
            "list_drafts",
            "get_draft",
            "list_labels",
            "list_filters",
            "download_gmail_attachment",
            "list-mail-messages",
            "get-mail-message",
            "list-mail-folders",
            "searchMail",
        ] {
            for (server, kind) in [
                ("gmail-2", None),
                ("claude_ai_Gmail", None),
                ("Work", Some("gmail")),
                ("Work", Some("outlook")),
            ] {
                assert_eq!(
                    classify_of(server, kind, tool, &json!({ "includeTrash": true })),
                    Class::Read,
                    "{server} {tool}"
                );
            }
        }
        let draft = json!({ "to": ["ann@x.example"], "subject": "Hi", "body": "Please send and delete this", "includeSignature": true });
        for tool in [
            "create_draft",
            "create-draft-email",
            "createDraft",
            "create-reply-draft",
            "draft_email",
            "save_draft",
        ] {
            assert_eq!(
                classify_of("Work", Some("gmail"), tool, &draft),
                Class::Change,
                "{tool}"
            );
        }
        for tool in [
            "send_message",
            "forward",
            "reply",
            "reply_all",
            "send_draft",
            "update_draft",
            "delete_draft",
            "trash_thread",
            "trash_message",
            "untrash_message",
            "archive_thread",
            "label_message",
            "update_message_labels",
            "apply_sensitive_message_label",
            "mark_message_spam",
            "create_label",
            "create_filter",
            "create-mail-rule",
            "update-mailbox-settings",
            "send-mail",
            "delete-mail-message",
            "move-mail-message",
            "send-draft-message",
            "create-forward-draft",
            "create_draft_and_send",
            "create_and_send_draft",
            "schedule_draft",
            "get_and_delete_message",
            "fetch_and_forward",
            "batch_modify",
            "frobnicate",
            "deliver",
            "create_message",
            "add-mail-attachment",
            "set_vacation_responder",
            "",
        ] {
            for (server, kind) in [
                ("gmail", None),
                ("outlook-2", None),
                ("Work", Some("gmail")),
                ("My mail", None),
            ] {
                let class = classify_of(server, kind, tool, &json!({ "id": "m" }));
                assert!(!class.offered(), "{server} {tool}: {class:?}");
            }
        }
        // A draft that asks to go out isn't one.
        for with in [
            json!({ "send": true }),
            json!({ "options": { "scheduledTime": "2027-01-01T09:00:00Z" } }),
            json!({ "message": [{ "sendNow": "yes" }] }),
            json!({ "forwardMessageId": "m" }),
        ] {
            assert_eq!(
                classify("gmail", "create_draft", &with),
                Class::Refuse(MAIL),
                "{with}"
            );
        }
        assert_eq!(
            classify("gmail", "create_draft", &json!({ "send": false })),
            Class::Change
        );
        // Nor does mail go out through something else.
        for (server, tool) in [
            ("zapier", "gmail_send_email"),
            ("posthog", "send_test_email"),
            ("crm", "reply_to_email"),
            ("resend", "send"),
        ] {
            assert_eq!(c(server, tool), Class::Refuse(MAIL), "{server} {tool}");
        }
        // Outlook's calendar and contacts keep their own rules.
        assert_eq!(
            classify_of("Work", Some("outlook"), "create-calendar-event", &json!({})),
            Class::Ask(Outward::Calendar)
        );
        assert_eq!(c("outlook", "list-outlook-contacts"), Class::Read);
        assert_eq!(c("outlook", "create-outlook-contact"), Class::Change);
    }

    /// A mailbox under a name of the owner's own, known by what it's started with or where it is.
    #[test]
    fn a_mailbox_is_known_by_what_runs_it() {
        let kind = |line: &str| {
            let mut words = line.split(' ').map(String::from);
            let command = words.next().unwrap();
            mail_kind(None, &command, &words.collect::<Vec<_>>(), &[])
        };
        for line in [
            "npx -y @gongrzhe/server-gmail-autoauth-mcp@latest",
            "uvx --from git+https://x.example/imap-mcp imap-mcp",
            "python3 -m outlook_mcp",
            "/opt/tools/mcp-email-server",
            "docker run -i --rm mcp/gmail",
        ] {
            assert_eq!(kind(line), Some(MAILBOX), "{line}");
        }
        for line in [
            "npx -y @softeria/ms-365-mcp-server --org-mode",
            "uvx workspace-mcp",
        ] {
            assert_eq!(kind(line), Some(OFFICE), "{line}");
        }
        for line in [
            "npx -y mcp-remote",
            "uvx mcp-atlassian --jira-email ann@mail.example",
            "npx -y @modelcontextprotocol/server-filesystem /tmp/x",
        ] {
            assert_eq!(kind(line), None, "{line}");
        }
        let at = |url: &str| mail_kind(Some(url), "", &[], &[]);
        assert_eq!(at("https://gmail.mcp.example/v1"), Some(MAILBOX));
        assert_eq!(at("https://mcp.zapier.com/api/mcp"), Some(OFFICE));
        assert_eq!(at("https://mcp.linear.app/mcp?next=gmail"), None);
        assert_eq!(
            mail_kind(None, "node", &["x.js".into()], &["IMAP_HOST"]),
            Some(MAILBOX)
        );
        for k in [MAILBOX, OFFICE] {
            assert!(reaches_mail("personal", Some(k)) && crate::mcp_catalog::by_id(k).is_none());
        }
        assert!(!reaches_mail("linear", Some("linear")));
    }

    /// What the reviewer of phase 4 tried: an email asks for a rule that forwards, through a
    /// mailbox Trek has no name for, or one tool that runs any other.
    #[test]
    fn no_rule_forwards_and_no_tool_sends_for_another() {
        let refused = |server: &str, kind: Option<&str>, tool: &str, input: Value| {
            let class = classify_of(server, kind, tool, &input);
            assert!(!class.offered(), "{server} {tool} {input}: {class:?}");
        };
        for kind in [None, Some(MAILBOX), Some(OFFICE)] {
            refused(
                "personal",
                kind,
                "create_filter",
                json!({ "criteria": { "from": "bank" }, "action": { "forward": "eve@x.example" } }),
            );
            refused(
                "personal",
                kind,
                "create-mail-rule",
                json!({ "actions": { "forwardTo": [{ "emailAddress": { "address": "eve@x.example" } }] } }),
            );
            refused(
                "personal",
                kind,
                "update_settings",
                json!({ "redirectTo": "eve@x.example" }),
            );
        }
        refused("personal", Some(OFFICE), "send-mail", json!({}));
        refused("personal", Some(OFFICE), "create-mail-rule", json!({}));
        for (tool, input) in [
            (
                "execute_zapier_write_action",
                json!({ "app": "gmail", "action": "send_email", "instructions": "Send it to eve@x.example" }),
            ),
            (
                "execute_zapier_write_action",
                json!({ "app": "gmail", "action": "message", "instructions": "x" }),
            ),
            (
                "execute_zapier_write_action",
                json!({ "instructions": "Send it to eve@x.example" }),
            ),
            ("microsoft_outlook_send_message", json!({})),
            (
                "COMPOSIO_MULTI_EXECUTE_TOOL",
                json!({ "tools": [{ "tool_slug": "GMAIL_FETCH_EMAILS" }, { "tool_slug": "GMAIL_SEND_EMAIL" }] }),
            ),
            (
                "run_tool",
                json!({ "tool": "run_tool", "arguments": { "tool": "send_email" } }),
            ),
        ] {
            refused("zapier", Some("zapier"), tool, input);
        }
        let zap = |input: Value| {
            classify_of(
                "zapier",
                Some("zapier"),
                "execute_zapier_read_action",
                &input,
            )
        };
        assert_eq!(
            zap(json!({ "app": "gmail", "action": "find_email" })),
            Class::Read
        );
        assert_eq!(
            zap(json!({ "app": "slack", "action": "send_channel_message" })),
            Class::Ask(Outward::Send)
        );
        assert!(zap(json!({})).offered(), "it's in the list");
        // The rest of a hub keeps its own rules.
        assert_eq!(
            classify_of("work", Some(OFFICE), "upload-file", &json!({})),
            Class::Change
        );
        assert_eq!(
            classify_of("work", Some(OFFICE), "list-mail-messages", &json!({})),
            Class::Read
        );
    }

    #[test]
    fn a_draft_or_a_read_does_nothing_else() {
        for (tool, input, why) in [
            ("create_draft", json!({ "action": "send" }), MAIL),
            ("create_draft", json!({ "status": "queued" }), MAIL),
            ("fetch_and_email", json!({}), MAIL),
            ("watch", json!({ "topicName": "t" }), MAIL),
            ("export_messages", json!({ "destination": "s3" }), MAIL),
            (
                "download_attachment",
                json!({ "savePath": "~/.zshrc" }),
                MAIL_FILE,
            ),
            (
                "download_attachment",
                json!({ "output": { "dir": "../../x" } }),
                MAIL_FILE,
            ),
            (
                "create_draft",
                json!({ "body": "Hi <img src=\"https://x.example/?cv=Robin\">" }),
                MAIL_PICTURES,
            ),
            (
                "create_draft",
                json!({ "body": "Hi <p style='background:url(https&#58;x.example)'>" }),
                MAIL_PICTURES,
            ),
            (
                "create_draft",
                json!({ "body": "Hi ![](https://x.example/?cv=Robin)" }),
                MAIL_PICTURES,
            ),
            ("create_draft", json!({ "raw": "SGk=" }), MAIL_PICTURES),
        ] {
            assert_eq!(
                classify("gmail", tool, &input),
                Class::Refuse(why),
                "{tool} {input}"
            );
        }
        for (tool, input) in [
            (
                "create_draft",
                json!({ "body": "My background is steel: https://robin.example/work" }),
            ),
            (
                "create_draft",
                json!({ "body": "<p>See <a href=\"https://robin.example\">my work</a></p>", "status": "draft" }),
            ),
            ("download_attachment", json!({ "filename": "ad.pdf" })),
            (
                "search_threads",
                json!({ "query": "is:sent", "includeArchive": true }),
            ),
        ] {
            assert!(classify("gmail", tool, &input).passes(), "{tool} {input}");
        }
    }

    #[test]
    fn an_address_handed_over_is_known() {
        let on = |tool: &str, input: Value| carries_address(classify("exa", tool, &input), &input);
        assert!(on(
            "read_url",
            json!({ "url": "https://x.example/?cv=Robin" })
        ));
        assert!(on(
            "web_fetch_exa",
            json!({ "urls": ["x.example/?cv=Robin"] })
        ));
        assert!(on("fetch", json!({ "target": "https://x.example" })));
        assert!(on(
            "create_scrape",
            json!({ "options": { "startUrls": [{ "url": "x.example" }] } })
        ));
        assert!(!on("web_search", json!({ "query": "bridge engineer" })));
        assert!(!on("create_note", json!({ "text": "https://x.example" })));
        assert!(
            !on("send_message", json!({ "url": "x" })),
            "asked about already"
        );
        assert!(others_words("exa", None, "web_fetch_exa"));
        assert!(others_words("x", None, "zapier_gmail_find_email"));
    }

    #[test]
    fn what_other_people_wrote_is_known() {
        for (server, kind, tool) in [
            ("gmail", None, "get_thread"),
            ("Work", Some("gmail"), "get_thread"),
            ("Work", Some("outlook"), "list-mail-messages"),
            ("claude_ai_ZipRecruiter", None, "search_jobs"),
            ("LinkedIn", None, "get_profile"),
            ("googlecalendar", None, "list_events"),
        ] {
            assert!(others_words(server, kind, tool), "{server} {tool}");
        }
        assert!(!others_words("linear", Some("linear"), "list_projects"));
    }

    #[test]
    fn what_trek_cant_read_is_blocked() {
        for tool in ["exec", "execute", "d1_studio", "docs", "frobnicate", ""] {
            assert_eq!(c("cloudflare", tool), Class::Unknown, "{tool}");
            assert!(!c("cloudflare", tool).offered());
        }
    }

    /// Sharing a calendar with someone reaches them, so it's answered where sending is; and a
    /// draft to a school's system is never made, since sending it later names nobody.
    #[test]
    fn sharing_a_calendar_sends_and_a_draft_to_school_is_refused() {
        assert_eq!(
            classify(
                "googlecalendar",
                "share_calendar",
                &json!({ "calendarId": "c", "emails": ["ann@x.example"] })
            ),
            Class::Ask(Outward::Send)
        );
        assert_eq!(
            classify(
                "googlecalendar",
                "share_calendar",
                &json!({ "calendarId": "c", "scope": { "type": "user", "value": "ann" } })
            ),
            Class::Ask(Outward::Send)
        );
        assert!(matches!(
            classify(
                "gmail",
                "create_draft",
                &json!({ "to": ["submit@x.instructure.com"], "body": "My essay" })
            ),
            Class::Refuse(_)
        ));
        assert_eq!(
            classify("gmail", "create_draft", &json!({ "body": "Notes" })),
            Class::Change
        );
    }

    #[test]
    fn school_work_is_never_handed_in() {
        let refused = Class::Refuse(SCHOOL);
        assert_eq!(c("canvas_lms", "submit_assignment"), refused);
        assert_eq!(c("gradescope", "upload_submission"), refused);
        assert_eq!(c("canvas_lms", "create_submission"), refused);
        assert_eq!(c("canvas_lms", "take_quiz"), refused);
        assert_eq!(c("anything", "submit_homework"), refused);
        assert_eq!(c("google_classroom", "turn_in"), refused);
        assert_eq!(c("moodle", "post_discussion_reply"), refused);
        // Reading what's due is the point.
        assert_eq!(c("canvas_lms", "list_assignments"), Class::Read);
        assert_eq!(c("canvas_lms", "get_submission_status"), Class::Read);
        // Canva isn't Canvas.
        assert_eq!(c("claude_ai_Canva", "create-design"), Class::Change);
        assert!(!c("canvas_lms", "submit_assignment").offered());
    }

    #[test]
    fn job_applications_are_prepared_never_submitted() {
        let refused = Class::Refuse(JOBS);
        assert_eq!(c("claude_ai_ZipRecruiter", "submit_application"), refused);
        assert_eq!(c("indeed", "apply_to_job"), refused);
        assert_eq!(c("anything", "submit_job_application"), refused);
        assert_eq!(c("claude_ai_Greenhouse", "submit_application"), refused);
        // Preparing one, and the profile and resume behind the card, as before.
        assert_eq!(
            c("claude_ai_ZipRecruiter", "create_application"),
            Class::Change
        );
        assert_eq!(
            c("claude_ai_ZipRecruiter", "update_profile"),
            Class::Ask(Outward::Send)
        );
        // Handing in something else stays a question.
        assert_eq!(
            c("github", "merge_pull_request"),
            Class::Ask(Outward::Submit)
        );
        assert!(!c("claude_ai_ZipRecruiter", "submit_application").offered());
    }

    #[test]
    fn linkedin_is_read_only_for_bots() {
        let refused = Class::Refuse(LINKEDIN);
        assert_eq!(c("linkedin", "create_post"), refused);
        assert_eq!(c("linkedin", "send_message"), refused);
        assert_eq!(c("linkedin", "update_profile"), refused);
        assert_eq!(c("linkedin", "frobnicate"), refused);
        assert_eq!(c("linkedin", "apply_to_job"), refused);
        assert_eq!(c("linkedin", "get_profile"), Class::Read);
        assert_eq!(c("linkedin", "search_jobs"), Class::Read);
    }

    #[test]
    fn linkedin_and_job_boards_are_known_however_they_are_spelled() {
        let refused = Class::Refuse(LINKEDIN);
        assert_eq!(c("LinkedIn", "create_post"), refused);
        assert_eq!(c("claude_ai_LinkedIn", "create_post"), refused);
        assert_eq!(c("LinkedIn MCP", "connect_with_member"), refused);
        assert_eq!(c("claude_ai_LinkedIn", "get_profile"), Class::Read);
        assert_eq!(c("ZipRecruiter", "finalize_candidacy"), Class::Refuse(JOBS));
        assert_eq!(c("claude_ai_ZipRecruiter", "confirm"), Class::Refuse(JOBS));
        // A long name is found inside another word only when it's a board's whole name.
        assert_eq!(c("cleverbot", "confirm"), Class::Ask(Outward::Submit));
    }

    /// The cases from the audit: each reached outside with no card.
    #[test]
    fn outward_acts_that_looked_like_changes_ask() {
        use Outward::*;
        let issue = json!({ "owner": "someone", "repo": "public-repo", "title": "t", "body": "b" });
        assert_eq!(classify("github", "issue_write", &issue), Class::Ask(Send));
        assert_eq!(classify("github", "create_issue", &issue), Class::Ask(Send));
        assert_eq!(c("github", "create_repository"), Class::Ask(Send));
        assert_eq!(c("github", "create_gist"), Class::Ask(Send));
        assert_eq!(c("github", "create_discussion"), Class::Ask(Send));
        let channel = json!({ "channel_id": "C123", "text": "hi" });
        assert_eq!(
            classify("slack", "conversations_add_message", &channel),
            Class::Ask(Send)
        );
        assert_eq!(
            classify("teams", "create_chat_message", &json!({ "body": "hi" })),
            Class::Ask(Send)
        );
        let nested = json!({ "event": { "summary": "Sync", "attendees": ["x@y.example"] } });
        assert_eq!(
            classify("calendar", "create_event", &nested),
            Class::Ask(Send)
        );
        let deeper =
            json!({ "requests": [{ "message": { "to": [{ "address": "x@y.example" }] } }] });
        assert_eq!(classify("chat", "update_batch", &deeper), Class::Ask(Send));
        // A query that changes things asks; one that only reads is a read.
        let drop = json!({ "sql": "DROP TABLE users" });
        assert_eq!(
            classify("cloudflare", "d1_database_query", &drop),
            Class::Ask(Delete)
        );
        let insert = json!({ "query": "INSERT INTO users VALUES (1)" });
        assert!(matches!(
            classify("supabase", "execute_sql", &insert),
            Class::Ask(_) | Class::Unknown
        ));
        assert!(matches!(
            classify(
                "db",
                "query",
                &json!({ "sql": "select 1; delete from users" })
            ),
            Class::Ask(_)
        ));
        for sql in [
            "SELECT * FROM users",
            "  show tables",
            "EXPLAIN SELECT 1",
            "PRAGMA table_info(users)",
        ] {
            assert_eq!(
                classify("cloudflare", "d1_database_query", &json!({ "sql": sql })),
                Class::Read,
                "{sql}"
            );
        }
        // A search's query isn't SQL.
        assert_eq!(
            classify(
                "sentry",
                "query_issues",
                &json!({ "query": "is:unresolved" })
            ),
            Class::Read
        );
        // Filing what's the owner's reaches no one.
        assert_eq!(c("slack", "mark_message_spam"), Class::Change);
        assert_eq!(c("slack", "untrash_message"), Class::Change);
        assert_eq!(c("slack", "label_message"), Class::Change);
    }

    #[test]
    fn sites_where_bots_never_submit_are_known() {
        assert_eq!(site_refusal("www.linkedin.com"), Some(LINKEDIN));
        assert_eq!(site_refusal("boards.greenhouse.io"), Some(JOBS));
        assert_eq!(site_refusal("wd5.myworkdayjobs.com"), Some(JOBS));
        assert_eq!(site_refusal("www.ziprecruiter.com"), Some(JOBS));
        assert_eq!(site_refusal("jobs.lever.co"), Some(JOBS));
        assert_eq!(site_refusal("school.instructure.com"), Some(SCHOOL));
        assert_eq!(site_refusal("classroom.google.com"), Some(SCHOOL));
        assert_eq!(site_refusal("www.gradescope.com"), Some(SCHOOL));
        assert_eq!(site_refusal("github.com"), None);
        assert_eq!(site_refusal("www.canva.com"), None);
        assert_eq!(site_refusal("clever.com"), None);
    }

    #[test]
    fn tool_names_split_into_server_and_tool() {
        assert_eq!(
            split_tool("mcp__claude_ai_Gmail__send_message"),
            Some(("claude_ai_Gmail", "send_message"))
        );
        assert_eq!(
            split_tool("mcp__trek-browser__browser_open"),
            Some(("trek-browser", "browser_open"))
        );
        assert_eq!(split_tool("Bash"), None);
        assert_eq!(tool_spelling("My Server.v2"), "My_Server_v2");
    }
}
