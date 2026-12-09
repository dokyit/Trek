//! Bots and Connections from the phone (features `bots` and `connections`): the Mac's sidebar ›
//! Bots and Settings › Connections, as a phone's Settings shows them. Each bot and each MCP server
//! with how it stands, on and off, adding one (a bot from its platform or one of Trek's own; a
//! server from the integrations catalog, its search and categories, with the same logos through
//! `icon`) and removing one; and the sign-ins: a code to enter (Microsoft's) shown on the phone,
//! a browser sign-in finished in the Mac's browser, MausBot's Allow pressed in MausBot.
//!
//! What the phone types for a key, a token or a client's secret is a [`Secret`]: it crosses the
//! encrypted link once and is kept in the Mac's keychain only. The phone keeps none of it, and
//! nothing here prints one (`Debug` says `‹secret›`). A bot's credential is checked first
//! (`bot_check`) and kept by the Mac, in memory, under the check's id until the bot is added
//! (`bot_add`) or a few minutes pass: it isn't sent twice, and a MausBot session never leaves the
//! Mac at all.
//!
//! A Mac without the features doesn't list them, and the phone shows neither section.

use serde::{Deserialize, Serialize};

/// Something secret the phone typed: an API key, a bot token, an OAuth client's secret, a field a
/// catalog server marks secret. Serialized as the plain string (the link is encrypted); never
/// shown by `Debug`.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("‹secret›")
    }
}

// ---------------------------------------------------------------------------------------------
// Bots
// ---------------------------------------------------------------------------------------------

/// How a bot stands, as its row says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotState {
    /// On and reachable, nothing under way.
    Connected,
    /// At work (a Trek bot's turn, a Manus agent running).
    Working,
    /// Something waits on the user: an answer, an approval, a failed run.
    NeedsYou,
    /// The user paused it.
    Paused,
    /// Its credential isn't in the keychain any more: `set_key` gives it one.
    NeedsKey,
    /// Its sign-in ended (MausBot's session): connected again from Add.
    SignedOut,
    /// The last thing Trek asked of it went wrong; `words` says what.
    Error,
}

/// One bot, as Bots lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRow {
    /// Trek's id for it.
    pub id: String,
    pub name: String,
    /// Its platform's key ([`BotPlatform::key`]).
    pub platform: String,
    /// A line about it: a Trek bot's role, an imported bot's username or model.
    #[serde(default)]
    pub detail: String,
    pub state: BotState,
    /// The state in the Mac's words ("Working", "Paused", what went wrong).
    pub words: String,
    /// Not paused.
    pub on: bool,
    /// Its platform can be paused and resumed (when not, the switch isn't shown).
    #[serde(default)]
    pub can_pause: bool,
    /// Something else reads it (Telegram's webhook): `take_over` makes Trek the reader.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_take_over: bool,
    /// A request to its platform is under way (a pause, a take-over): asked again shortly, the
    /// row says how it went.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub busy: bool,
    /// Its picture's hash, for `icon {bot}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// A Grok Bot routine's latest verified answer, plain text, for the paired phone's details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
}

/// A platform Add offers (Trek's own first).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotPlatform {
    pub key: String,
    pub name: String,
    pub blurb: String,
    /// What its credential is called; none for Trek's own and for one that signs in instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    /// The page that gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_page: Option<String>,
    /// The credential may be left empty (a custom endpoint without a token).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub credential_optional: bool,
    /// What its address is called, for one reached at an address the user gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// It signs in on the Mac instead of taking a credential (MausBot's Allow).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signs_in: bool,
    /// A bot made by hand (its account lists none to import) picks its model.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picks_model: bool,
    /// A bot made by hand is also asked for its id there, under this label (Grok Bot's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// A bot made by hand is named here (MausBot's are made in MausBot: none to name).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub names_bot: bool,
}

/// A role New bot offers for one of Trek's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRole {
    pub key: String,
    pub title: String,
    pub blurb: String,
    /// The name it's offered with.
    pub name: String,
    /// Its character (1 to 8; `icon {pal}` draws it).
    pub pal: u8,
    /// Instructions to start from (empty: the user writes them, or the Mac does, for a Study
    /// partner).
    #[serde(default)]
    pub instructions: String,
}

/// An agent one of Trek's bots can run on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAgent {
    pub key: String,
    pub name: String,
}

/// The reply to `bots`, `bot_action`, `bot_add` and `bot_hire`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotsList {
    #[serde(default)]
    pub bots: Vec<BotRow>,
    #[serde(default)]
    pub platforms: Vec<BotPlatform>,
    #[serde(default)]
    pub roles: Vec<BotRole>,
    #[serde(default)]
    pub agents: Vec<BotAgent>,
    /// A character's hash for `icon {pal}`, by number (1 to 8).
    #[serde(default)]
    pub pals: Vec<String>,
}

/// `bot_action`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BotActionRequest {
    Pause {
        bot_id: String,
    },
    Resume {
        bot_id: String,
    },
    /// Forget it, its log and its credential (a Trek bot's threads stay).
    Remove {
        bot_id: String,
    },
    /// Give it its credential again (`needs_key`), kept in the keychain.
    SetKey {
        bot_id: String,
        secret: Secret,
    },
    /// Make Trek the one that reads it, after something else did.
    TakeOver {
        bot_id: String,
    },
}

/// `bot_check`: check a credential and list what it can import, or (with `check_id` alone) how
/// a check that waits stands. MausBot takes no credential: the Mac asks MausBot to let Trek in,
/// and the reply says the code MausBot shows beside Allow.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotCheckRequest {
    #[serde(default)]
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<Secret>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_id: Option<String>,
}

/// A bot an account has, to import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRemote {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub detail: String,
    /// Already in Trek.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
}

/// Whose credential it is and what it has.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotAccount {
    pub name: String,
    #[serde(default)]
    pub bots: Vec<BotRemote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The models it can use, where the platform lists them (a new bot picks one).
    #[serde(default)]
    pub models: Vec<String>,
}

/// The reply to `bot_check`: one of waiting (MausBot's code), the account, or why it failed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotCheck {
    /// What `bot_add` and a later `bot_check` name it by.
    pub check_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<BotAccount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `bot_add`: the bots `remote_ids` names from a check's account, or, where it lists none, a new
/// one called `name` (on `model`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAddRequest {
    pub check_id: String,
    #[serde(default)]
    pub remote_ids: Vec<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Its id there, for one made by hand ([`BotPlatform::remote_id`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
}

/// `bot_hire`: one of Trek's own, as New bot makes it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotHireRequest {
    /// The role picked ([`BotRole::key`]); a Study partner gets its guide and study folder.
    #[serde(default)]
    pub role_key: String,
    pub name: String,
    /// The role as it shows under its name.
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// "daily 09:00", "weekdays 8:30", "every 4h", or empty.
    #[serde(default)]
    pub schedule: String,
    /// What it does when the schedule runs it.
    #[serde(default)]
    pub routine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pal: Option<u8>,
}

// ---------------------------------------------------------------------------------------------
// Connections
// ---------------------------------------------------------------------------------------------

/// How a server stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Connected,
    Off,
    Checking,
    /// A sign-in under way ([`ConnectionRow::sign_in`] says where).
    SigningIn,
    NeedsSignIn,
    /// A token or key it needs isn't there.
    NeedsKey,
    Error,
}

/// What a server's row offers next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConnectionStep {
    None,
    SignIn,
    Cancel,
    SignOut,
    /// Give it a token (`set_values`); `from` makes one.
    AddKey {
        from: String,
    },
}

/// A sign-in under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInStep {
    /// The page: where the code goes, or the one open in the Mac's browser.
    pub url: String,
    /// The code to enter there (a device-code sign-in, done on the phone too); none: the
    /// browser on the Mac has the sign-in, to finish there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// One of the user's MCP servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionRow {
    /// Its name in Trek (what actions name).
    pub name: String,
    /// The catalog entry it is, if it's one (its logo is `icon {integration}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// Its vendor's name for a listed one, else its own.
    pub title: String,
    /// Its address, or the command that starts it.
    #[serde(default)]
    pub summary: String,
    /// Reached at an address (else it runs on the Mac).
    #[serde(default)]
    pub remote: bool,
    pub on: bool,
    pub state: ConnectionState,
    /// As the Mac's row says it: Connected, Needs sign-in, Enter the code …, what went wrong.
    pub words: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub next: ConnectionStep,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<SignInStep>,
    /// Its logo's hash, for a listed one Trek has a logo of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
}

/// The reply to `connections` and `connection_action`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ConnectionsList {
    #[serde(default)]
    pub servers: Vec<ConnectionRow>,
}

/// How a listed server lets a client in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CatalogAccess {
    /// A sign-in in the browser, finished on the Mac.
    SignIn,
    Open,
    /// A token from the user's account (an ask carries it); `from` makes one.
    Token {
        from: String,
    },
    /// A sign-in as an OAuth client the user makes with the vendor: its ID and secret first
    /// (`set_client`), unless the Mac has one (`has_client`).
    OwnClient {
        vendor: String,
        vendor_name: String,
        console: String,
        steps: Vec<String>,
        otherwise: String,
        has_client: bool,
    },
    /// It runs on the Mac and signs in with a code entered at the vendor's page (on the phone).
    DeviceCode,
    /// It runs as the user its vendor's command line signed in, on the Mac (`login`, once).
    Cli {
        login: String,
    },
}

/// Something a listed server needs before it's added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogAsk {
    pub label: String,
    #[serde(default)]
    pub hint: String,
    /// Kept in the Mac's keychain, typed as dots.
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub optional: bool,
}

/// One listed server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub about: String,
    /// Its category's key.
    pub category: String,
    /// Its address, or the command that starts it.
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub docs: String,
    pub access: CatalogAccess,
    #[serde(default)]
    pub asks: Vec<CatalogAsk>,
    /// The user has it already.
    #[serde(default)]
    pub added: bool,
    /// What its command needs on the Mac (Node.js, uv, Docker), for one that runs there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogCategory {
    pub key: String,
    pub name: String,
}

/// The reply to `connection_catalog`: every listed server, its categories in the sheet's order,
/// and the few shown first. Search is the phone's own, over the same words as the Mac's.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ConnectionCatalog {
    #[serde(default)]
    pub categories: Vec<CatalogCategory>,
    #[serde(default)]
    pub entries: Vec<CatalogEntry>,
    #[serde(default)]
    pub featured: Vec<String>,
}

/// `connection_action`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ConnectionActionRequest {
    /// Add listed server `entry_id` with what it asks for, in order (its secrets to the
    /// keychain); one that signs in starts its sign-in.
    Add {
        entry_id: String,
        #[serde(default)]
        values: Vec<Secret>,
    },
    Remove {
        name: String,
    },
    SetOn {
        name: String,
        on: bool,
    },
    SignIn {
        name: String,
    },
    CancelSignIn {
        name: String,
    },
    SignOut {
        name: String,
    },
    Check {
        name: String,
    },
    /// Keep the OAuth client the user made with `vendor`, then add `entry_id` and sign in.
    SetClient {
        vendor: String,
        entry_id: String,
        client_id: String,
        #[serde(default)]
        client_secret: Secret,
    },
    /// Fill in a listed server's asks again (a token that's missing or wrong), as Add takes them.
    SetValues {
        name: String,
        #[serde(default)]
        values: Vec<Secret>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClientEnvelope, ClientMessage, ServerEnvelope, ServerMessage};

    #[test]
    fn secrets_never_show_in_debug() {
        let msg = ClientMessage::BotCheck(BotCheckRequest {
            platform: "openai".into(),
            secret: Some(Secret::new("plain-text-that-must-not-print")),
            ..Default::default()
        });
        assert!(!format!("{msg:?}").contains("plain-text"));
        let msg = ClientMessage::ConnectionAction(ConnectionActionRequest::SetClient {
            vendor: "google".into(),
            entry_id: "gmail".into(),
            client_id: "id".into(),
            client_secret: Secret::new("client-secret-value"),
        });
        assert!(!format!("{msg:?}").contains("client-secret-value"));
        // On the wire it's the string itself.
        let json = serde_json::to_string(&ClientEnvelope { id: None, msg }).unwrap();
        assert!(
            json.contains("\"client_secret\":\"client-secret-value\""),
            "{json}"
        );
    }

    #[test]
    fn requests_parse_as_the_phone_sends_them() {
        for text in [
            r#"{"type":"bots","id":"1"}"#,
            r#"{"type":"bot_action","action":"pause","bot_id":"b1"}"#,
            r#"{"type":"bot_action","action":"set_key","bot_id":"b1","secret":"k"}"#,
            r#"{"type":"bot_check","platform":"telegram","secret":"k"}"#,
            r#"{"type":"bot_check","check_id":"c1"}"#,
            r#"{"type":"bot_add","check_id":"c1","remote_ids":["7"]}"#,
            r#"{"type":"bot_hire","role_key":"docs","name":"Quill","agent":"claude"}"#,
            r#"{"type":"connections"}"#,
            r#"{"type":"connection_catalog"}"#,
            r#"{"type":"connection_action","action":"add","entry_id":"linear"}"#,
            r#"{"type":"connection_action","action":"add","entry_id":"x","values":["a",""]}"#,
            r#"{"type":"connection_action","action":"set_on","name":"linear","on":false}"#,
            r#"{"type":"connection_action","action":"sign_in","name":"outlook"}"#,
            r#"{"type":"connection_action","action":"set_client","vendor":"google","entry_id":"gmail","client_id":"i","client_secret":"s"}"#,
        ] {
            let env: Result<ClientEnvelope, _> = serde_json::from_str(text);
            assert!(env.is_ok(), "{text}: {:?}", env.err());
        }
    }

    #[test]
    fn replies_round_trip() {
        let list = ServerMessage::Connections(ConnectionsList {
            servers: vec![ConnectionRow {
                name: "outlook".into(),
                entry: Some("outlook".into()),
                title: "Outlook".into(),
                summary: "npx -y @softeria/ms-365-mcp-server".into(),
                remote: false,
                on: true,
                state: ConnectionState::SigningIn,
                words: "Enter the code ABC".into(),
                detail: None,
                next: ConnectionStep::Cancel,
                sign_in: Some(SignInStep {
                    url: "https://microsoft.com/devicelogin".into(),
                    code: Some("ABC".into()),
                }),
                logo: None,
            }],
        });
        let text = ServerEnvelope::reply(Some("9".into()), list.clone()).to_json();
        assert!(text.contains(r#""type":"connections""#), "{text}");
        assert!(text.contains(r#""next":{"kind":"cancel"}"#), "{text}");
        let back: ServerEnvelope = serde_json::from_str(&text).unwrap();
        assert_eq!(back.msg, list);
        let check = ServerMessage::BotCheck(BotCheck {
            check_id: "c".into(),
            code: Some("1234".into()),
            ..Default::default()
        });
        let text = ServerEnvelope::push(check.clone()).to_json();
        assert!(text.contains(r#""type":"bot_check""#), "{text}");
        assert_eq!(
            serde_json::from_str::<ServerEnvelope>(&text).unwrap().msg,
            check
        );
    }

    /// What the Mac sends, as `ios/TrekTests/Fixtures/integrations-wire.jsonl` has it: the
    /// iPhone's tests decode that same file, so the two can't drift apart. After a change here,
    /// run with `TREK_WRITE_FIXTURES=1` to write it again.
    #[test]
    fn replies_match_the_phones_fixture() {
        let bots = ServerMessage::Bots(BotsList {
            bots: vec![
                BotRow {
                    id: "b1".into(),
                    name: "Lead".into(),
                    platform: "trek".into(),
                    detail: "Plans the week".into(),
                    state: BotState::Working,
                    words: "Working".into(),
                    on: true,
                    can_pause: true,
                    can_take_over: false,
                    busy: true,
                    avatar: Some("a1b2".into()),
                    answer: None,
                },
                BotRow {
                    id: "b2".into(),
                    name: "Research".into(),
                    platform: "manus".into(),
                    detail: String::new(),
                    state: BotState::NeedsKey,
                    words: "Needs its key again".into(),
                    on: true,
                    can_pause: false,
                    can_take_over: true,
                    busy: false,
                    avatar: None,
                    answer: None,
                },
            ],
            platforms: vec![
                BotPlatform {
                    key: "telegram".into(),
                    name: "Telegram".into(),
                    blurb: "Message your agents from Telegram.".into(),
                    credential: Some("Bot token".into()),
                    credential_page: Some("https://t.me/BotFather".into()),
                    credential_optional: false,
                    endpoint: None,
                    signs_in: false,
                    picks_model: false,
                    remote_id: None,
                    names_bot: false,
                },
                BotPlatform {
                    key: "openai-compatible".into(),
                    name: "An API".into(),
                    blurb: "Any OpenAI-compatible API.".into(),
                    credential: Some("API key".into()),
                    credential_page: None,
                    credential_optional: true,
                    endpoint: Some("Address".into()),
                    signs_in: false,
                    picks_model: true,
                    remote_id: Some("Assistant ID".into()),
                    names_bot: true,
                },
            ],
            roles: vec![BotRole {
                key: "study".into(),
                title: "Study partner".into(),
                blurb: "Quizzes you".into(),
                name: "Sage".into(),
                pal: 3,
                instructions: String::new(),
            }],
            agents: vec![BotAgent {
                key: "claude".into(),
                name: "Claude Code".into(),
            }],
            pals: vec!["p1".into(), "p2".into(), "p3".into()],
        });
        let check = ServerMessage::BotCheck(BotCheck {
            check_id: "c1".into(),
            code: None,
            account: Some(BotAccount {
                name: "@trek_bot".into(),
                bots: vec![BotRemote {
                    id: "7".into(),
                    name: "Trek bot".into(),
                    detail: "@trek_bot".into(),
                    added: true,
                }],
                note: Some("One bot per token.".into()),
                models: vec!["m1".into()],
            }),
            error: None,
        });
        let connections = ServerMessage::Connections(ConnectionsList {
            servers: vec![
                ConnectionRow {
                    name: "outlook".into(),
                    entry: Some("microsoft-365".into()),
                    title: "Microsoft 365".into(),
                    summary: "Outlook, Teams".into(),
                    remote: true,
                    on: true,
                    state: ConnectionState::SigningIn,
                    words: "Enter the code".into(),
                    detail: None,
                    next: ConnectionStep::Cancel,
                    sign_in: Some(SignInStep {
                        url: "https://microsoft.com/devicelogin".into(),
                        code: Some("K7QF2XMB".into()),
                    }),
                    logo: Some("l1".into()),
                },
                ConnectionRow {
                    name: "brave".into(),
                    entry: None,
                    title: "Brave Search".into(),
                    summary: String::new(),
                    remote: false,
                    on: false,
                    state: ConnectionState::NeedsKey,
                    words: "Needs its key".into(),
                    detail: Some("401 from brave.com".into()),
                    next: ConnectionStep::AddKey {
                        from: "brave.com".into(),
                    },
                    sign_in: None,
                    logo: None,
                },
            ],
        });
        let entry = |id: &str, access: CatalogAccess| CatalogEntry {
            id: id.into(),
            name: id.into(),
            about: "About".into(),
            category: "work".into(),
            url: format!("https://example.com/{id}"),
            note: None,
            docs: "https://example.com/docs".into(),
            access,
            asks: vec![],
            added: false,
            runtime: None,
            logo: None,
        };
        let mut token = entry(
            "brave",
            CatalogAccess::Token {
                from: "brave.com".into(),
            },
        );
        token.asks = vec![CatalogAsk {
            label: "API key".into(),
            hint: "From the dashboard".into(),
            secret: true,
            optional: false,
        }];
        token.added = true;
        token.runtime = Some("node".into());
        token.logo = Some("l2".into());
        token.note = Some("Free tier".into());
        let catalog = ServerMessage::ConnectionCatalog(ConnectionCatalog {
            categories: vec![CatalogCategory {
                key: "work".into(),
                name: "Work".into(),
            }],
            entries: vec![
                entry("linear", CatalogAccess::SignIn),
                entry("fetch", CatalogAccess::Open),
                token,
                entry(
                    "gmail",
                    CatalogAccess::OwnClient {
                        vendor: "google".into(),
                        vendor_name: "Google".into(),
                        console: "https://console.cloud.google.com".into(),
                        steps: vec!["Make a client".into()],
                        otherwise: "Or use the CLI".into(),
                        has_client: false,
                    },
                ),
                entry("outlook", CatalogAccess::DeviceCode),
                entry(
                    "gh",
                    CatalogAccess::Cli {
                        login: "gh auth login".into(),
                    },
                ),
            ],
            featured: vec!["linear".into()],
        });
        let lines: Vec<String> = [bots, check, connections, catalog]
            .into_iter()
            .map(|m| ServerEnvelope::reply(Some("1".into()), m).to_json())
            .collect();
        let text = lines.join("\n") + "\n";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ios/TrekTests/Fixtures/integrations-wire.jsonl");
        if std::env::var_os("TREK_WRITE_FIXTURES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        // A Windows checkout may have turned its line ends into CRLF.
        let kept = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert_eq!(
            kept, text,
            "the phone's fixture is out of date: run with TREK_WRITE_FIXTURES=1"
        );
    }
}
