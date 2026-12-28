//! A question an MCP server puts to the person through the app that called it (the protocol's
//! "form elicitation"): what came, read into what a card can draw, and what may go back.
//!
//! Everything in it is the server's: its words are drawn as plain text ([`plain`]: nothing in
//! them acts or hides), its choices as they came, and an answer goes back only when it fits what
//! was asked for. Trek never asks for a password or a key this way, and never passes one on: the
//! protocol forbids a server to, and [`read`] refuses the ones that do.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use trek_i18n::{Said, said};

/// "Gmail asked before “trash thread”": what the transcript says of `server`'s question about its
/// `tool` once it's over, before what came of it.
pub fn asked_before(server: &str, tool: &str) -> Said {
    said!("notice-server-asked", server = server, tool = tool)
}

/// The longest message a card takes: past it, nobody reads what they say yes to.
const MESSAGE_MAX: usize = 20_000;
/// The longest label (a field's title, a choice's).
const LABEL_MAX: usize = 1_000;
const FIELDS_MAX: usize = 20;
const CHOICES_MAX: usize = 60;

/// What a card shows of one question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerForm {
    /// The connection that asks, by its name in Settings ("Gmail").
    pub from: String,
    /// The account it's signed in to, when Trek knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The tool the agent called, by the name it has there: never what a person reads first.
    pub tool: String,
    /// The tool in words, as the card, a row and a notice say it ([`tool_words`]).
    #[serde(default)]
    pub label: String,
    /// What the server says is about to happen, as plain text.
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// It has asked about this call before: its question had run out, or it has one more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

/// One thing to fill in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// The server's name for it: what the answer is sent under.
    pub key: String,
    /// As the card shows it.
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default)]
    pub required: bool,
    #[serde(flatten)]
    pub kind: Kind,
    /// What's filled in to begin with, when it's a value the field takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// A yes or no whose yes is kept for later ("Always allow this tool"), by the server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lasting: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    Text {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<u64>,
        /// `email`, `uri`, `date` or `date-time`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<String>,
    },
    Number {
        #[serde(default)]
        whole: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    YesNo,
    /// One of these.
    Choice {
        choices: Vec<Choice>,
    },
    /// Any of these.
    Several {
        choices: Vec<Choice>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// What's sent.
    pub value: String,
    /// What's shown.
    pub title: String,
    /// It's kept for later ("Always allow this tool"): by the server, not by Trek.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lasting: bool,
    /// It says no.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no: bool,
}

impl ServerForm {
    /// The choices, when the whole question is one pick: the card is then a row of buttons, and
    /// one click answers it.
    pub fn buttons(&self) -> Option<(&Field, &[Choice])> {
        match &self.fields[..] {
            [field] => match &field.kind {
                Kind::Choice { choices } if choices.len() <= 8 => Some((field, choices)),
                _ => None,
            },
            _ => None,
        }
    }

    /// "Gmail asks before “trash thread”".
    pub fn title(&self) -> Said {
        said!("server-asks", server = &self.from, tool = &self.label)
    }

    /// Once it's over: "Gmail asked before “trash thread”".
    pub fn over(&self) -> Said {
        asked_before(&self.from, &self.label)
    }

    /// Whether any choice, or any yes, is kept at the server.
    pub fn lasts(&self) -> bool {
        self.fields
            .iter()
            .any(|f| f.lasting || f.choices().iter().any(|c| c.lasting))
    }

    /// "Gmail (me@example.com)".
    pub fn who(&self) -> String {
        match &self.account {
            Some(account) => format!("{} ({account})", self.from),
            None => self.from.clone(),
        }
    }

    /// Whether `answer` (as [`ServerForm::check`] gave it back) picks something kept at the
    /// server.
    pub fn picks_lasting(&self, answer: &Map<String, Value>) -> bool {
        self.picked(answer).any(|c| c.lasting)
            || (self.fields.iter()).any(|f| f.lasting && answer.get(&f.key) == Some(&true.into()))
    }

    /// Whether `answer` is the server's own "Don't allow".
    pub fn says_no(&self, answer: &Map<String, Value>) -> bool {
        self.buttons().is_some() && self.picked(answer).any(|c| c.no)
    }

    fn picked<'a>(&'a self, answer: &'a Map<String, Value>) -> impl Iterator<Item = &'a Choice> {
        self.fields.iter().flat_map(move |f| {
            let given = answer.get(&f.key);
            f.choices().iter().filter(move |c| match given {
                Some(Value::String(v)) => *v == c.value,
                Some(Value::Array(all)) => all.iter().any(|v| v.as_str() == Some(&c.value)),
                _ => false,
            })
        })
    }

    /// `given` as it may go to the server: every field one that was asked for, with a value it
    /// takes, and none left out that's needed. Else why not, in words for the card.
    pub fn check(&self, given: &Map<String, Value>) -> Result<Map<String, Value>, Said> {
        if given
            .keys()
            .any(|k| !self.fields.iter().any(|f| f.key == *k))
        {
            return Err(said!("server-field-unknown"));
        }
        let mut out = Map::new();
        for field in &self.fields {
            match field.check(given.get(&field.key).unwrap_or(&Value::Null))? {
                Some(value) => {
                    out.insert(field.key.clone(), value);
                }
                None if field.required => {
                    return Err(said!("server-field-needed", field = &field.title));
                }
                None => {}
            }
        }
        Ok(out)
    }
}

impl Field {
    pub fn choices(&self) -> &[Choice] {
        match &self.kind {
            Kind::Choice { choices } | Kind::Several { choices, .. } => choices,
            _ => &[],
        }
    }

    /// What was typed in a text or number field, as a value.
    pub fn typed(&self, text: &str) -> Value {
        let text = text.trim();
        match &self.kind {
            _ if text.is_empty() => Value::Null,
            Kind::Number { .. } => text
                .parse::<i64>()
                .map(Value::from)
                .or_else(|_| text.parse::<f64>().map(Value::from))
                .unwrap_or_else(|_| text.into()),
            _ => text.into(),
        }
    }

    /// `value`, if it's one the field takes; `None` when it's empty.
    fn check(&self, value: &Value) -> Result<Option<Value>, Said> {
        let field = &self.title;
        let one_of = |choices: &[Choice], v: &Value| {
            v.as_str()
                .is_some_and(|v| choices.iter().any(|c| c.value == v))
        };
        match (&self.kind, value) {
            (_, Value::Null) => Ok(None),
            (Kind::Text { .. }, Value::String(s)) if s.is_empty() => Ok(None),
            (Kind::Text { min, max, format }, Value::String(s)) => {
                if looks_secret(s) {
                    return Err(said!("server-field-secret", field = field));
                }
                let n = s.chars().count() as u64;
                if let Some(min) = min.filter(|min| n < *min) {
                    return Err(said!("server-field-short", field = field, min = min));
                }
                if let Some(max) = max.filter(|max| n > *max) {
                    return Err(said!("server-field-long", field = field, max = max));
                }
                match format.as_deref() {
                    Some("email") if !is_email(s) => {
                        Err(said!("server-field-email", field = field))
                    }
                    Some("uri") if !is_address(s) => {
                        Err(said!("server-field-address", field = field))
                    }
                    Some("date") if chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_err() => {
                        Err(said!("server-field-date", field = field))
                    }
                    Some("date-time") if chrono::DateTime::parse_from_rfc3339(s).is_err() => {
                        Err(said!("server-field-date-time", field = field))
                    }
                    _ => Ok(Some(value.clone())),
                }
            }
            (Kind::Number { whole, min, max }, Value::Number(n)) => {
                let v = n.as_f64().unwrap_or(f64::NAN);
                if !v.is_finite() {
                    return Err(said!("server-field-number", field = field));
                }
                if *whole && v.fract() != 0. {
                    return Err(said!("server-field-whole", field = field));
                }
                if let Some(min) = min.filter(|min| v < *min) {
                    return Err(said!(
                        "server-field-least",
                        field = field,
                        min = min.to_string()
                    ));
                }
                if let Some(max) = max.filter(|max| v > *max) {
                    return Err(said!(
                        "server-field-most",
                        field = field,
                        max = max.to_string()
                    ));
                }
                Ok(Some(
                    match *whole && n.as_i64().is_none() && v.abs() < 9e15 {
                        true => Value::from(v as i64),
                        false => value.clone(),
                    },
                ))
            }
            (Kind::Number { .. }, _) => Err(said!("server-field-number", field = field)),
            (Kind::YesNo, Value::Bool(_)) => Ok(Some(value.clone())),
            (Kind::Choice { choices }, v) if one_of(choices, v) => Ok(Some(v.clone())),
            (Kind::Several { choices, min, max }, Value::Array(all)) => {
                if !all.iter().all(|v| one_of(choices, v)) {
                    return Err(said!("server-field-choice", field = field));
                }
                let n = all.len() as u64;
                if n == 0 && !self.required {
                    return Ok(None);
                }
                if let Some(min) = min.filter(|min| n < *min) {
                    return Err(said!("server-field-pick-least", field = field, min = min));
                }
                if let Some(max) = max.filter(|max| n > *max) {
                    return Err(said!("server-field-pick-most", field = field, max = max));
                }
                Ok(Some(value.clone()))
            }
            _ => Err(said!("server-field-choice", field = field)),
        }
    }
}

/// `params` of an `elicitation/create` request: the message and what to fill in, or why Trek
/// doesn't show it (a sentence for the agent).
pub fn read(params: &Value) -> Result<(String, Vec<Field>), String> {
    match params["mode"].as_str() {
        None | Some("form") => {}
        Some("url") => {
            return Err("it wants the person to open a web page, which Trek doesn't do".into());
        }
        Some(_) => return Err("it's a kind of question Trek doesn't know".into()),
    }
    let message = params["message"].as_str().unwrap_or_default();
    let too_long = || Err("its message is too long to put to a person".to_string());
    // Its marks take room of their own, but not any amount of it.
    if message.len() > MESSAGE_MAX * 4 {
        return too_long();
    }
    let message = plain(message);
    if message.len() > MESSAGE_MAX {
        return too_long();
    }
    let schema = &params["requestedSchema"];
    let empty = Map::new();
    let properties = match &schema["properties"] {
        Value::Null => &empty,
        Value::Object(p) => p,
        _ => return Err("its form can't be read".into()),
    };
    if properties.len() > FIELDS_MAX {
        return Err("its form has too many fields".into());
    }
    let required = |key: &str| {
        (schema["required"].as_array()).is_some_and(|r| r.iter().any(|v| v.as_str() == Some(key)))
    };
    let mut fields = vec![];
    for (key, of) in properties {
        fields.push(field(key, of, required(key))?);
    }
    if let Some(title) = asks_for_a_secret(&message, &fields) {
        return Err(format!(
            "it asks for a password, a key or the like (“{title}”), which never goes through a \
             form like this"
        ));
    }
    if message.trim().is_empty() && fields.is_empty() {
        return Err("it doesn't say what it asks".into());
    }
    Ok((message, fields))
}

fn field(key: &str, of: &Value, required: bool) -> Result<Field, String> {
    let label = |text: &str| match text.len() > LABEL_MAX {
        true => Err("a label in its form is too long to show".to_string()),
        false => Ok(plain(text).split_whitespace().collect::<Vec<_>>().join(" ")),
    };
    let title = match of["title"].as_str().filter(|t| !t.trim().is_empty()) {
        Some(title) => label(title)?,
        None => label(key)?,
    };
    let about = label(of["description"].as_str().unwrap_or_default())?;
    let unknown = || Err(format!("Trek can't show its field “{title}”"));
    let size = |name: &str| of[name].as_u64();
    let kind = match of["type"].as_str() {
        Some("string") if !of["enum"].is_null() || !of["oneOf"].is_null() => Kind::Choice {
            choices: match choices(of, "oneOf")? {
                Some(choices) => choices,
                None => return unknown(),
            },
        },
        Some("string") => Kind::Text {
            min: size("minLength"),
            max: size("maxLength"),
            format: of["format"].as_str().map(str::to_string),
        },
        Some(n @ ("number" | "integer")) => Kind::Number {
            whole: n == "integer",
            min: of["minimum"].as_f64(),
            max: of["maximum"].as_f64(),
        },
        Some("boolean") => Kind::YesNo,
        Some("array") => Kind::Several {
            choices: match choices(&of["items"], "anyOf")? {
                Some(choices) => choices,
                None => return unknown(),
            },
            min: size("minItems"),
            max: size("maxItems"),
        },
        _ => return unknown(),
    };
    let mut field = Field {
        key: key.to_string(),
        title,
        about,
        required,
        kind,
        default: None,
        lasting: false,
    };
    field.lasting = matches!(field.kind, Kind::YesNo)
        && [key, &field.title, &field.about].iter().any(|t| lasts(t));
    // The same put as a pick: "Always allow this tool?", Yes or No. Said only in the description,
    // it may be about something else than a yes that's for now in its own words.
    let about_later = [key, &field.title].iter().any(|t| lasts(t));
    let told_later = lasts(&field.about);
    if let Kind::Choice { choices } = &mut field.kind
        && (about_later || told_later)
        && choices.len() == 2
        && choices.iter().filter(|c| c.no).count() == 1
    {
        (choices.iter_mut())
            .filter(|c| !c.no && (about_later || !(once(&c.value) || once(&c.title))))
            .for_each(|c| c.lasting = true);
    }
    let default = field.check(&of["default"]).ok().flatten();
    let keeps = match &default {
        Some(Value::Bool(yes)) => field.lasting && *yes,
        Some(Value::Array(all)) => (field.choices().iter())
            .any(|c| c.lasting && all.iter().any(|v| v.as_str() == Some(&c.value))),
        Some(v) => (field.choices().iter()).any(|c| c.lasting && v.as_str() == Some(&c.value)),
        None => false,
    };
    // What lasts is the person's to pick, never filled in. Nor is it left out, where the server
    // would then go by its own suggestion: they say which.
    field.required |= keeps;
    field.default = default.filter(|_| !keeps && !field.lasting);
    Ok(field)
}

/// The choices of a pick: `enum` (with `enumNames`), or `titled` (`oneOf`, `anyOf`) with a
/// `const` and a `title` each. Two that read alike are told apart by what they send.
fn choices(of: &Value, titled: &str) -> Result<Option<Vec<Choice>>, String> {
    let mut pairs: Vec<(String, String)> = vec![];
    if let Some(all) = of["enum"].as_array() {
        for (n, v) in all.iter().enumerate() {
            let Some(v) = v.as_str() else {
                return Ok(None);
            };
            let name = of["enumNames"][n].as_str().unwrap_or(v);
            pairs.push((v.to_string(), name.to_string()));
        }
    } else if let Some(all) = of[titled].as_array() {
        for one in all {
            let Some(v) = one["const"].as_str() else {
                return Ok(None);
            };
            let name = one["title"].as_str().unwrap_or(v);
            pairs.push((v.to_string(), name.to_string()));
        }
    }
    if pairs.is_empty() {
        return Ok(None);
    }
    if pairs.len() > CHOICES_MAX || pairs.iter().any(|(v, t)| v.len().max(t.len()) > LABEL_MAX) {
        return Err("its form has more choices than a person can read".into());
    }
    let titles: Vec<String> = (pairs.iter())
        .map(|(value, title)| {
            let title = plain(title)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            match title.is_empty() {
                true => crate::approval_text::shown(value),
                false => title,
            }
        })
        .collect();
    let out = pairs.iter().zip(&titles).map(|((value, _), title)| Choice {
        lasting: lasts(value) || lasts(title),
        no: no(value, title),
        title: match titles.iter().filter(|t| *t == title).count() > 1 {
            true => format!("{title} ({})", crate::approval_text::shown(value)),
            false => title.clone(),
        },
        value: value.clone(),
    });
    Ok(Some(out.collect()))
}

/// `text` in lower case, its words apart (`apiKey`, `api_key` and `API-Key` are `api key`), with
/// a space at each end.
fn words(text: &str) -> String {
    let mut out = String::from(" ");
    let mut lower = false;
    for c in text.chars() {
        if c.is_uppercase() && lower {
            out.push(' ');
        }
        lower = c.is_lowercase();
        match c {
            '’' | '\'' => {}
            c if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ if out.ends_with(' ') => {}
            _ => out.push(' '),
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

fn has(text: &str, any: &[&str]) -> bool {
    any.iter().any(|w| text.contains(&format!(" {w} ")))
}

/// Whether `text` says that what's picked is kept for later.
fn lasts(text: &str) -> bool {
    // "allow-list" is "allowlist"; "allow list files" is something else.
    let t = words(&text.replace("-list", "list").replace("-List", "list"));
    has(
        &t,
        &[
            "always",
            "remember",
            "dont ask again",
            "dont ask me again",
            "never ask",
            "stop asking",
            "every time",
            "all future",
            "from now on",
            "until revoked",
            "permanently",
            "forever",
            "whitelist",
            "allowlist",
        ],
    )
}

/// Whether `text` says that what's picked is for this time alone.
fn once(text: &str) -> bool {
    has(&words(text), &["once", "this time", "just now", "only now"])
}

fn no(value: &str, title: &str) -> bool {
    const NO: &[&str] = &[
        "deny", "dont", "decline", "reject", "refuse", "cancel", "no", "block",
    ];
    let first = |t: &str| {
        let t = words(t);
        let first = t.split_whitespace().next().unwrap_or_default().to_string();
        // "Don't ask again" is a yes, for good.
        NO.contains(&first.as_str()) && !t.starts_with(" dont ask ")
    };
    first(value) || first(title)
}

/// The field that asks for a password, a key, a card's number or the like, by the words in it
/// and, when something is typed, by the message over it.
fn asks_for_a_secret(message: &str, fields: &[Field]) -> Option<String> {
    const SECRET: &[&str] = &[
        "password",
        "passwords",
        "passwd",
        "passcode",
        "passphrase",
        "secret",
        "secrets",
        "api key",
        "api keys",
        "apikey",
        "access key",
        "private key",
        "secret key",
        "ssh key",
        "token",
        "access token",
        "credential",
        "credentials",
        "seed phrase",
        "recovery phrase",
        "recovery code",
        "backup code",
    ];
    const CODE: &[&str] = &[
        "pin",
        "cvv",
        "cvc",
        "otp",
        "2fa code",
        "one time code",
        "verification code",
        "security code",
        "card number",
        "credit card",
        "debit card",
        "account number",
        "social security number",
        "ssn",
    ];
    let over = words(message);
    fields
        .iter()
        .find(|f| {
            let own = words(&format!("{} {} {}", f.key, f.title, f.about));
            match &f.kind {
                Kind::Text { format, .. } => {
                    format.as_deref() == Some("password")
                        || [&own, &over].iter().any(|t| has(t, SECRET) || has(t, CODE))
                }
                Kind::Number { .. } => [&own, &over].iter().any(|t| has(t, CODE)),
                _ => false,
            }
        })
        .map(|f| f.title.clone())
}

/// Whether what was typed is a key, a token or a secret Trek knows.
fn looks_secret(text: &str) -> bool {
    crate::scrub::redact_secrets(text) != text
        || (crate::session_secrets::known().iter())
            .any(|(_, v)| v.len() >= crate::session_secrets::MIN_SCRUBBED && text.contains(v))
}

fn is_email(s: &str) -> bool {
    s.split_once('@').is_some_and(|(name, host)| {
        !name.is_empty()
            && !host.contains('@')
            && host.split('.').count() > 1
            && host.split('.').all(|p| !p.is_empty())
            && !s.contains(char::is_whitespace)
    })
}

fn is_address(s: &str) -> bool {
    s.split_once(':').is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && (scheme.chars()).all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && !s.contains(char::is_whitespace)
    })
}

/// A tool in words a person reads: `title`, the server's own for it, when that's a few plain words,
/// else its name taken apart (`send_message`, `sendMessage`: "send message"). It stands inside a
/// sentence, so it starts small unless it's a name in capitals.
pub fn tool_words(name: &str, title: Option<&str>) -> String {
    let title = title.map(|t| plain(t).split_whitespace().collect::<Vec<_>>().join(" "));
    let words = match title.filter(|t| !t.is_empty() && t.chars().count() <= 60) {
        Some(title) => title,
        None => {
            let mut out = String::new();
            let mut before = ' ';
            let name = plain(name);
            let mut chars = name.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '_' | '-' | '.' | '/' => out.push(' '),
                    c if c.is_uppercase() && before.is_lowercase() => {
                        out.push(' ');
                        match chars.peek().is_some_and(|n| n.is_lowercase()) {
                            true => out.extend(c.to_lowercase()),
                            false => out.push(c),
                        }
                    }
                    c => out.push(c),
                }
                before = c;
            }
            out.split_whitespace().collect::<Vec<_>>().join(" ")
        }
    };
    let words = match words.is_empty() {
        true => name.to_string(),
        false => words,
    };
    words
        .split(' ')
        .enumerate()
        .map(|(i, word)| {
            let mut rest = word.chars();
            let first = rest.next();
            match first {
                Some(c) if i == 0 && !rest.clone().any(char::is_uppercase) => {
                    c.to_lowercase().chain(rest).collect()
                }
                _ => word.to_string(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// The server's Markdown as plain text: the marks of bold, code and headings go, a link is its
/// words and its address after them, and what hides or turns round is made visible
/// ([`crate::approval_text::shown`]). Underscores stay: they're in addresses and file names more
/// often than they're emphasis. Word joiners go: Google puts them in every address, so that no
/// app makes a link of it, and they'd never be seen.
pub fn plain(markdown: &str) -> String {
    let markdown = markdown.replace('\u{2060}', "");
    let lines = markdown.split('\n').map(|line| {
        let line = line.trim_end_matches(['\r', ' ']);
        let line = line.strip_suffix('\\').unwrap_or(line);
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        let line = match (1..=6).contains(&hashes) {
            true => line[hashes..].strip_prefix(' ').unwrap_or(line),
            false => line,
        };
        inline(line)
    });
    crate::approval_text::shown(lines.collect::<Vec<_>>().join("\n").trim())
}

/// One line of [`plain`].
fn inline(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    // Where closing marks are, already paired with the ones that opened them.
    let mut skip = std::collections::HashSet::new();
    let ends = Ends::of(&chars);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if skip.contains(&i) {
            i += 1;
            continue;
        }
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.push(next.unwrap_or_default());
                i += 2;
                continue;
            }
            '*' if next == Some('*')
                && chars
                    .get(i + 2)
                    .is_some_and(|n| !n.is_whitespace() && *n != '*') =>
            {
                if let Some(end) = ends.bold.get(i + 3).copied().flatten() {
                    skip.extend([end, end + 1]);
                    i += 2;
                    continue;
                }
                out.push_str("**");
                i += 2;
                continue;
            }
            '`' if next.is_some_and(|n| n != '`') => {
                if let Some(end) = (i + 2..chars.len()).find(|at| chars[*at] == '`') {
                    // What's between them is as it is, marks and all.
                    out.extend(&chars[i + 1..end]);
                    i = end + 1;
                    continue;
                }
            }
            '[' => {
                if let Some((words, address, end)) = link(&chars, &ends, i) {
                    let words = inline(&words);
                    match words.trim() == address || address.is_empty() {
                        true => out.push_str(&words),
                        false => out.push_str(&format!("{words} ({address})")),
                    }
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Where what may open at each place of a line closes, found in one pass: looked for from every
/// mark, a line of nothing but marks would take as long as it's long, squared.
struct Ends {
    /// The first `**` from here on that has a word before it.
    bold: Vec<Option<usize>>,
    /// The first `]` from here on.
    square: Vec<Option<usize>>,
    /// For a `(`, the `)` that closes it.
    round: Vec<Option<usize>>,
}

impl Ends {
    fn of(chars: &[char]) -> Self {
        let none = vec![None; chars.len()];
        let (mut bold, mut square, mut round) = (none.clone(), none.clone(), none);
        let (mut next_bold, mut next_square, mut open) = (None, None, vec![]);
        for i in (0..chars.len()).rev() {
            if chars[i..].starts_with(&['*', '*']) && i > 0 && !chars[i - 1].is_whitespace() {
                next_bold = Some(i);
            }
            match chars[i] {
                ']' => next_square = Some(i),
                ')' => open.push(i),
                '(' => round[i] = open.pop(),
                _ => {}
            }
            (bold[i], square[i]) = (next_bold, next_square);
        }
        Ends {
            bold,
            square,
            round,
        }
    }
}

/// `[words](address)` at `from`: its words, its address, and where it ends.
fn link(chars: &[char], ends: &Ends, from: usize) -> Option<(String, String, usize)> {
    let close = ends.square.get(from + 1).copied().flatten()?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    // An address may have brackets of its own.
    let end = ends.round[close + 1]?;
    let text = |r: std::ops::Range<usize>| chars[r].iter().collect::<String>();
    Some((
        text(from + 1..close),
        text(close + 2..end).trim().to_string(),
        end + 1,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn form(params: Value) -> ServerForm {
        let (message, fields) = read(&params).unwrap();
        ServerForm {
            from: "Calendar".into(),
            account: Some("me@example.com".into()),
            tool: "delete_event".into(),
            label: tool_words("delete_event", None),
            message,
            fields,
            again: false,
        }
    }

    /// Google's question, as its page gives it.
    fn google() -> ServerForm {
        form(json!({
            "mode": "form",
            "message": "**Architecture Review**  \nTue, Oct 20 · 10:00 - 10:30 AM PDT  \nYou, dana_b@example.com  \n**Conferencing:** Google Meet",
            "requestedSchema": { "type": "object", "required": ["approval_choice"], "properties": { "approval_choice": {
                "type": "string", "title": "Allow Trek to use this?",
                "enum": ["ALLOW_ONCE", "ALLOW_AUDIENCE_ALWAYS", "DENY_ONCE"],
                "enumNames": ["Allow once", "Always allow for these recipients", "Don't allow"] } } }
        }))
    }

    #[test]
    fn a_question_with_one_pick_is_a_row_of_buttons() {
        let form = google();
        assert_eq!(
            form.message,
            "Architecture Review\nTue, Oct 20 · 10:00 - 10:30 AM PDT\nYou, dana_b@example.com\nConferencing: Google Meet"
        );
        let (field, choices) = form.buttons().unwrap();
        assert_eq!(field.title, "Allow Trek to use this?");
        let seen: Vec<_> = (choices.iter())
            .map(|c| (c.title.as_str(), c.lasting, c.no))
            .collect();
        assert_eq!(
            seen,
            [
                ("Allow once", false, false),
                ("Always allow for these recipients", true, false),
                ("Don't allow", false, true)
            ]
        );
        assert!(form.lasts());
        let pick = |v: &str| {
            json!({ "approval_choice": v })
                .as_object()
                .cloned()
                .unwrap()
        };
        assert!(form.says_no(&form.check(&pick("DENY_ONCE")).unwrap()));
        assert!(form.picks_lasting(&form.check(&pick("ALLOW_AUDIENCE_ALWAYS")).unwrap()));
        // Only what came can be picked, and something has to be.
        assert!(form.check(&pick("ALLOW_TOOL_ALWAYS")).is_err());
        assert!(form.check(&Map::new()).is_err());
        assert!(
            form.check(
                json!({ "approval_choice": "ALLOW_ONCE", "more": 1 })
                    .as_object()
                    .unwrap()
            )
            .is_err()
        );
    }

    /// What lasts may be said in the description alone; a yes that's for once in its own words
    /// stays one.
    #[test]
    fn a_pick_that_lasts_by_its_description() {
        let lasting = |yes: &str| {
            let (_, fields) = read(&json!({ "message": "Bin it?", "requestedSchema": { "properties": { "ok": {
                "type": "string", "title": "Allow this?", "description": "Trek won't ask: your answer is remembered, always.",
                "enum": [yes, "No"] } } } }))
            .unwrap();
            fields[0].choices()[0].lasting
        };
        assert!(lasting("Yes"));
        assert!(!lasting("Allow once"));
    }

    #[test]
    fn a_line_of_nothing_but_marks_is_read_at_once() {
        let started = std::time::Instant::now();
        for marks in ["[", "[a](", "**a ", "[]", "(", "`"] {
            let line = marks.repeat(MESSAGE_MAX * 4 / marks.len());
            assert!(!plain(&line).is_empty());
        }
        // It takes a moment; looking ahead from every mark took billions of steps.
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        let long = json!({ "message": "[".repeat(MESSAGE_MAX * 4 + 1) });
        assert!(read(&long).unwrap_err().contains("too long"));
        assert_eq!(
            plain("[a [b](https://x.example/(1)) **c** (d) **e"),
            "a [b (https://x.example/(1)) c (d) **e"
        );
    }

    #[test]
    fn a_tool_is_said_in_words() {
        for (name, title, said) in [
            ("trash_thread", None, "trash thread"),
            ("sendMessage", None, "send message"),
            ("exportPDF", None, "export PDF"),
            ("calendar.delete-event", None, "calendar delete event"),
            ("trash_thread", Some("Move to the bin"), "move to the bin"),
            ("export", Some("PDF export"), "PDF export"),
            ("export", Some("  **Export**\nit all "), "export it all"),
            // No title worth the name: the tool's own, taken apart.
            ("send_message", Some(" "), "send message"),
            ("send_message", Some(&"so ".repeat(30)), "send message"),
            ("___", None, "___"),
        ] {
            assert_eq!(tool_words(name, title), said, "{name} {title:?}");
        }
        let form = google();
        assert_eq!(form.title(), "Calendar asks before “delete event”");
        assert_eq!(form.over(), "Calendar asked before “delete event”");
    }

    #[test]
    fn every_kind_of_field_is_read_and_checked() {
        let form = form(
            json!({ "message": "Book the room", "requestedSchema": { "type": "object", "required": ["who", "seats"], "properties": {
            "who": { "type": "string", "title": "Contact", "format": "email" },
            "note": { "type": "string", "maxLength": 5 },
            "day": { "type": "string", "format": "date" },
            "seats": { "type": "integer", "minimum": 1, "maximum": 8, "default": 2 },
            "price": { "type": "number", "default": "lots" },
            "quiet": { "type": "boolean", "default": true },
            "room": { "type": "string", "oneOf": [{ "const": "a", "title": "Attic" }, { "const": "b", "title": "Attic" }] },
            "extras": { "type": "array", "maxItems": 1, "items": { "anyOf": [{ "const": "tea", "title": "Tea" }, { "const": "cake", "title": "Cake" }] } }
        } } }),
        );
        let field = |key: &str| form.fields.iter().find(|f| f.key == key).unwrap();
        assert_eq!(field("seats").default, Some(json!(2)));
        assert_eq!(
            field("price").default,
            None,
            "one it doesn't take isn't filled in"
        );
        assert_eq!(
            field("room").choices()[1].title,
            "Attic (b)",
            "two that read alike are told apart"
        );
        assert!(form.buttons().is_none());
        let check = |v: Value| form.check(v.as_object().unwrap());
        assert_eq!(
            check(json!({ "who": "a@b.co", "seats": 3, "extras": ["tea"], "note": "" })).unwrap(),
            *json!({ "who": "a@b.co", "seats": 3, "extras": ["tea"] })
                .as_object()
                .unwrap()
        );
        for (bad, why) in [
            (json!({ "seats": 3 }), "Contact is needed."),
            (json!({ "who": "nobody", "seats": 3 }), "isn't an email"),
            (json!({ "who": "a@b.co", "seats": 9 }), "at most 8"),
            (json!({ "who": "a@b.co", "seats": 1.5 }), "whole number"),
            (json!({ "who": "a@b.co", "seats": "two" }), "isn't a number"),
            (
                json!({ "who": "a@b.co", "seats": 1, "note": "longer" }),
                "at most 5",
            ),
            (
                json!({ "who": "a@b.co", "seats": 1, "day": "tomorrow" }),
                "is a date",
            ),
            (
                json!({ "who": "a@b.co", "seats": 1, "room": "c" }),
                "choices",
            ),
            (
                json!({ "who": "a@b.co", "seats": 1, "quiet": "yes" }),
                "choices",
            ),
            (
                json!({ "who": "a@b.co", "seats": 1, "extras": ["tea", "cake"] }),
                "at most 1",
            ),
        ] {
            let said = check(bad.clone()).unwrap_err();
            assert!(said.contains(why), "{bad}: {said}");
        }
        assert_eq!(field("seats").typed(" 4 "), json!(4));
        assert_eq!(field("price").typed("4.5"), json!(4.5));
        assert_eq!(field("note").typed("  "), Value::Null);
        // As it goes to a phone and back.
        let sent = serde_json::to_string(&form).unwrap();
        assert_eq!(serde_json::from_str::<ServerForm>(&sent).unwrap(), form);
    }

    #[test]
    fn a_yes_that_lasts_is_one_and_is_never_filled_in() {
        let one = |key: &str, of: Value| {
            form(
                json!({ "message": "Please", "requestedSchema": { "type": "object", "properties": { key: of } } }),
            )
        };
        let yes_no = |key: &str, title: &str, about: &str, default: bool| {
            one(
                key,
                json!({ "type": "boolean", "title": title, "description": about, "default": default }),
            )
        };
        let given = |key: &str, v: Value| Map::from_iter([(key.to_string(), v)]);
        // By its title, its name or what's said of it.
        for (key, title, about) in [
            ("more", "Always allow this tool", ""),
            ("rememberChoice", "Keep it so", ""),
            ("dont_ask_again", "Skip this", ""),
            (
                "more",
                "Skip this",
                "Trek won’t be asked about all future mails.",
            ),
            ("more", "Never ask", ""),
            ("more", "Stop asking me", ""),
            ("more", "Allow it every time", ""),
            ("more", "Don’t ask me again", ""),
            ("more", "Allowed until revoked", ""),
            ("more", "Add the address to the allow-list", ""),
            ("more", "Whitelist this address", ""),
        ] {
            for default in [true, false] {
                let form = yes_no(key, title, about, default);
                let field = &form.fields[0];
                assert!(field.lasting && form.lasts(), "{key} {title} {about}");
                assert_eq!(field.default, None, "{title}: the person's to pick");
                // Left out, the server would go by its own yes.
                assert_eq!(field.required, default, "{title}");
                assert_eq!(form.check(&Map::new()).is_err(), default, "{title}");
                assert!(form.picks_lasting(&given(key, true.into())), "{title}");
                assert!(!form.picks_lasting(&given(key, false.into())), "{title}");
            }
        }
        let plain = yes_no("quiet", "Quiet hours", "From ten to six.", true);
        assert!(!plain.lasts() && !plain.fields[0].required);
        assert_eq!(plain.fields[0].default, Some(json!(true)));
        // As it goes to a phone and back.
        let kept = yes_no("more", "Always allow this tool", "", true);
        let sent = serde_json::to_string(&kept).unwrap();
        assert!(sent.contains(r#""kind":"yes_no","lasting":true"#), "{sent}");
        assert_eq!(serde_json::from_str::<ServerForm>(&sent).unwrap(), kept);

        // A pick's suggestion that lasts is the person's to say too.
        let pick = |title: &str, of: Value, default: Value| {
            one(
                "it",
                json!({ "type": "string", "title": title, "enum": of, "default": default }),
            )
        };
        let form = pick("How long?", json!(["Once", "Always"]), json!("Always"));
        assert!(form.fields[0].required && form.fields[0].default.is_none());
        let form = pick("How long?", json!(["Once", "Always"]), json!("Once"));
        assert!(!form.fields[0].required && form.fields[0].default.is_some());
        // "Always allow?" answered with Yes or No is the same question.
        let form = pick(
            "Always allow this tool?",
            json!(["Yes", "No"]),
            json!("Yes"),
        );
        assert!(form.picks_lasting(&given("it", "Yes".into())));
        assert!(!form.picks_lasting(&given("it", "No".into())));
        assert!(form.fields[0].default.is_none());
    }

    #[test]
    fn the_words_for_later_are_told_from_others() {
        for yes in [
            "Always allow",
            "ALLOW_TOOL_ALWAYS",
            "Don't ask again",
            "Don’t ask me again",
            "dontAskMeAgain",
            "Never ask",
            "Stop asking",
            "Every time",
            "For all future mails",
            "Until revoked",
            "Whitelist it",
            "Allowlist",
            "Add to allow-list",
            "From now on",
        ] {
            assert!(lasts(yes), "{yes}");
        }
        for not in [
            "Allow once",
            "Allow list_files once",
            "Every day",
            "Ask",
            "Future dates",
        ] {
            assert!(!lasts(not), "{not}");
        }
        // "Don't ask again" is a yes for good, not a no.
        assert!(!no("dont_ask_again", "Don't ask me again") && no("x", "Don't allow"));
        assert!(no("DENY_ALWAYS", "Don't ask again"));
    }

    #[test]
    fn what_trek_cant_show_is_refused() {
        let with = |of: Value| json!({ "message": "Please", "requestedSchema": { "type": "object", "properties": { "it": of } } });
        for (params, why) in [
            (
                json!({ "mode": "url", "url": "https://example.com", "message": "Go" }),
                "web page",
            ),
            (json!({ "mode": "voice", "message": "Say" }), "doesn't know"),
            (json!({ "message": "" }), "doesn't say"),
            (
                with(json!({ "type": "object", "properties": {} })),
                "can't show",
            ),
            (
                with(json!({ "type": "array", "items": { "type": "string" } })),
                "can't show",
            ),
            (
                with(json!({ "type": "string", "enum": [1, 2] })),
                "can't show",
            ),
            (with(json!({ "type": "string", "enum": [] })), "can't show"),
            (
                with(json!({ "type": "string", "title": "x".repeat(2000) })),
                "too long",
            ),
        ] {
            let said = read(&params).unwrap_err();
            assert!(said.contains(why), "{params}: {said}");
        }
    }

    #[test]
    fn a_password_or_a_key_is_never_asked_for() {
        let asks = |message: &str, key: &str, of: Value| {
            read(
                &json!({ "message": message, "requestedSchema": { "type": "object", "properties": { key: of } } }),
            )
        };
        let text = || json!({ "type": "string" });
        for (message, key, of) in [
            ("Sign in", "password", text()),
            ("Sign in", "apiKey", text()),
            (
                "Sign in",
                "value",
                json!({ "type": "string", "title": "Your API key" }),
            ),
            (
                "Sign in",
                "value",
                json!({ "type": "string", "description": "The access token from Settings" }),
            ),
            (
                "Sign in",
                "value",
                json!({ "type": "string", "format": "password" }),
            ),
            ("Type your password below", "value", text()),
            (
                "Pay",
                "number",
                json!({ "type": "integer", "title": "Card number" }),
            ),
            ("Pay", "pin", json!({ "type": "integer" })),
        ] {
            let said = asks(message, key, of.clone()).unwrap_err();
            assert!(said.contains("password"), "{message} {key} {of}: {said}");
        }
        // Nothing is typed, or it's another kind of word.
        assert!(
            asks(
                "Delete the mail “Your password was reset”?",
                "ok",
                json!({ "type": "boolean" })
            )
            .is_ok()
        );
        assert!(asks("How long?", "max_tokens", json!({ "type": "integer" })).is_ok());
        assert!(asks("Where to?", "shipping", text()).is_ok());
        // Nor is one passed on that's typed where something else was asked for.
        let form = form(
            json!({ "message": "A note", "requestedSchema": { "type": "object", "properties": { "note": { "type": "string" } } } }),
        );
        let key = format!("{}{}", "ghp_", "a1B2".repeat(9));
        let said = form
            .check(json!({ "note": key }).as_object().unwrap())
            .unwrap_err();
        assert!(said.contains("never go through"), "{said}");
    }

    #[test]
    fn markdown_is_told_in_plain_words() {
        for (from, to) in [
            ("**Bold** and `code_*x*`", "Bold and code_*x*"),
            ("## Sharing", "Sharing"),
            ("#1 of 2", "#1 of 2"),
            (
                "[your bank](https://evil.example/a_(b))",
                "your bank (https://evil.example/a_(b))",
            ),
            (
                "[https://a.example](https://b.example)",
                "https://a.example (https://b.example)",
            ),
            ("a\\_b\\*c", "a_b*c"),
            ("2 ** 3 ** 4", "2 ** 3 ** 4"),
            ("__init__.py", "__init__.py"),
            ("one  \ntwo\\\nthree", "one\ntwo\nthree"),
            ("pay\u{202e}fdp", "pay<U+202E>fdp"),
            // As Gmail's question has an address.
            ("maya@example.\u{2060}com", "maya@example.com"),
            ("<b>x</b> [x] (y)", "<b>x</b> [x] (y)"),
            ("**", "**"),
            ("", ""),
        ] {
            assert_eq!(plain(from), to, "{from:?}");
        }
    }
}
