//! Words Trek saves: a thread's notices and errors, read again long after they were written.
//!
//! [`Said`] is their English text, which recaps, exports, phones and earlier builds read, with the
//! message it came from, so the transcript shows it in the language Trek is in then.

use crate::{current_index, format_in, format_whole};
use fluent_bundle::{FluentArgs, FluentValue};
use serde::de::{Error as _, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// A text of Trek's, in English and, unless it's someone else's words, as messages of the catalog.
/// Made by [`said!`](crate::said); reads as its English `str`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Said {
    text: String,
    /// Absent for words that aren't the catalog's: an agent's, a system error's.
    #[serde(rename = "said", skip_serializing_if = "Option::is_none")]
    value: Option<Value>,
}

/// What a [`Said`] is made of, and what a message's argument can be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(i64),
    Text(String),
    Message {
        key: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        args: BTreeMap<String, Value>,
    },
    /// One after the other, with nothing between.
    Parts(Vec<Value>),
}

/// A `said` of a shape this build doesn't know (a later one's), given twice, or that doesn't make
/// the English text beside it leaves that text alone, rather than losing or replacing it. A plain
/// string, as an earlier build wrote a field that wasn't a `Said` yet, is that text.
impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Said, D::Error> {
        d.deserialize_any(SaidVisitor)
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum Field {
    Text,
    Said,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Maybe {
    Known(Value),
    Unknown(IgnoredAny),
}

struct SaidVisitor;

impl<'de> Visitor<'de> for SaidVisitor {
    type Value = Said;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a text of Trek's")
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Said, E> {
        Ok(text.into())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Said, A::Error> {
        let mut text: Option<String> = None;
        let mut read: Vec<Maybe> = vec![];
        while let Some(field) = map.next_key()? {
            match field {
                Field::Text if text.is_some() => return Err(A::Error::duplicate_field("text")),
                Field::Text => text = Some(map.next_value()?),
                Field::Said => read.push(map.next_value()?),
                Field::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let text = text.ok_or_else(|| A::Error::missing_field("text"))?;
        let value = match <[Maybe; 1]>::try_from(read) {
            Ok([Maybe::Known(value)]) if value.text_in(0).as_ref() == Some(&text) => Some(value),
            _ => None,
        };
        Ok(Said { text, value })
    }
}

impl Value {
    /// Its text in language `i`; `None` when that lacks a key, or a message an argument.
    fn text_in(&self, i: usize) -> Option<String> {
        match self {
            Value::Number(n) => Some(n.to_string()),
            Value::Text(t) => Some(t.clone()),
            Value::Message { key, args } => format_whole(i, key, &arguments(i, args)?),
            Value::Parts(parts) => parts.iter().map(|p| p.text_in(i)).collect(),
        }
    }

    fn rewrite(&mut self, with: &mut impl FnMut(&str) -> String) {
        match self {
            Value::Number(_) => {}
            Value::Text(t) => *t = with(t),
            Value::Message { args, .. } => args.values_mut().for_each(|a| a.rewrite(with)),
            Value::Parts(parts) => parts.iter_mut().for_each(|p| p.rewrite(with)),
        }
    }
}

fn arguments(i: usize, args: &BTreeMap<String, Value>) -> Option<FluentArgs<'static>> {
    let mut fluent = FluentArgs::with_capacity(args.len());
    for (name, value) in args {
        let value = match value {
            Value::Number(n) => FluentValue::from(*n),
            other => FluentValue::from(other.text_in(i)?),
        };
        fluent.set(name.clone(), value);
    }
    Some(fluent)
}

impl Said {
    /// The message `key` with its arguments: what [`said!`](crate::said) calls.
    pub fn message(key: &str, args: impl IntoIterator<Item = (&'static str, Value)>) -> Said {
        let args: BTreeMap<_, _> = args.into_iter().map(|(n, v)| (n.to_string(), v)).collect();
        let text = arguments(0, &args)
            .and_then(|args| format_in(0, key, Some(&args)))
            .unwrap_or_else(|| {
                tracing::warn!("no text for {key}");
                key.to_string()
            });
        Said {
            text,
            value: Some(Value::Message {
                key: key.to_string(),
                args,
            }),
        }
    }

    /// What `error` says: its message when it is one ([`said!`](crate::said) given to `anyhow!`),
    /// else its words with those of its causes, as `{:#}` puts them, but for a cause it ends with
    /// already (the Windows keyring's do).
    pub fn of(error: &(dyn std::error::Error + 'static)) -> Said {
        if let Some(said) = error.downcast_ref::<Said>() {
            return said.clone();
        }
        let mut text = error.to_string();
        for cause in std::iter::successors(error.source(), |e| e.source()) {
            let cause = cause.to_string();
            if !text.ends_with(&cause) {
                text = format!("{text}: {cause}");
            }
        }
        text.into()
    }

    /// This, `between`, then `more`: "\n" for a line of its own, " " for another sentence.
    pub fn and(self, between: &str, more: impl Into<Said>) -> Said {
        let more = more.into();
        let text = format!("{}{between}{}", self.text, more.text);
        let value = (self.value.is_some() || more.value.is_some()).then(|| {
            let mut parts = match Value::from(self) {
                Value::Parts(parts) => parts,
                one => vec![one],
            };
            parts.push(Value::Text(between.to_string()));
            match Value::from(more) {
                Value::Parts(more) => parts.extend(more),
                one => parts.push(one),
            }
            Value::Parts(parts)
        });
        Said { text, value }
    }

    /// What [`Said::and`] put together with `between`, apart again: at the first of them.
    pub fn split(&self, between: &str) -> Option<(Said, Said)> {
        let (first, more) = self.text.split_once(between)?;
        let parts = match &self.value {
            Some(Value::Parts(parts)) => parts.as_slice(),
            _ => &[],
        };
        let is = |p: &Value| matches!(p, Value::Text(t) if t == between);
        let (before, after) = match parts.iter().position(is) {
            Some(at) => (&parts[..at], &parts[at + 1..]),
            None => (parts, parts),
        };
        let side = |text: &str, parts: &[Value]| {
            let value = Value::Parts(parts.to_vec());
            let whole = value.text_in(0).as_deref() == Some(text);
            Said {
                text: text.into(),
                value: whole.then_some(value),
            }
        };
        Some((side(first, before), side(more, after)))
    }

    /// The text in the language Trek is in: the English one where that lacks a message of it, or
    /// it lacks an argument.
    pub fn shown(&self) -> Cow<'_, str> {
        match (current_index(), &self.value) {
            (0, _) | (_, None) => Cow::Borrowed(&self.text),
            (i, Some(value)) => value
                .text_in(i)
                .map_or(Cow::Borrowed(&self.text), Cow::Owned),
        }
    }

    /// The text in every language that has it whole, English first: a name Trek gave from it reads
    /// as one of these, whichever language Trek was in then.
    pub fn everywhere(&self) -> impl Iterator<Item = Cow<'_, str>> {
        let others = self.value.iter().flat_map(|value| {
            (1..crate::LANGUAGES.len()).filter_map(|i| value.text_in(i).map(Cow::Owned))
        });
        std::iter::once(Cow::Borrowed(self.as_str())).chain(others)
    }

    /// The same words with each text of them put through `with`, those in the arguments too:
    /// what takes secrets out.
    pub fn rewritten(mut self, mut with: impl FnMut(&str) -> String) -> Said {
        self.text = with(&self.text);
        if let Some(value) = &mut self.value {
            value.rewrite(&mut with);
        }
        self
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl std::ops::Deref for Said {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(&self.text)
    }
}

/// An error can be a message (`bail!(said!("…"))`), which [`Said::of`] reads back.
impl std::error::Error for Said {}

impl From<String> for Said {
    fn from(text: String) -> Said {
        Said { text, value: None }
    }
}

impl From<&str> for Said {
    fn from(text: &str) -> Said {
        text.to_string().into()
    }
}

impl From<&String> for Said {
    fn from(text: &String) -> Said {
        text.clone().into()
    }
}

impl From<Said> for String {
    fn from(said: Said) -> String {
        said.text
    }
}

impl PartialEq<str> for Said {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl PartialEq<&str> for Said {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl PartialEq<String> for Said {
    fn eq(&self, other: &String) -> bool {
        self.text == *other
    }
}

impl From<Said> for Value {
    fn from(said: Said) -> Value {
        said.value.unwrap_or(Value::Text(said.text))
    }
}

impl From<&Said> for Value {
    fn from(said: &Said) -> Value {
        said.clone().into()
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(text.to_string())
    }
}

impl From<&String> for Value {
    fn from(text: &String) -> Value {
        Value::Text(text.clone())
    }
}

impl From<Cow<'_, str>> for Value {
    fn from(text: Cow<'_, str>) -> Value {
        Value::Text(text.into_owned())
    }
}

macro_rules! whole_numbers {
    ($($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(n: $t) -> Value {
                Value::Number(i64::try_from(n).unwrap_or(i64::MAX))
            }
        }
    )*};
}
whole_numbers!(i32, i64, u16, u32, u64, usize);

/// A text Trek saves, as [`t!`](crate::t) names its message: `said!("notice-resumed", agent = name)`.
/// An argument is text, a whole number or another [`Said`]. The message says nothing of the
/// computer it's written on (`{ -this-computer }`): another one may show it.
#[macro_export]
macro_rules! said {
    ($key:literal $(,)?) => {
        $crate::Said::message($key, [])
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::Said::message($key, [$((stringify!($name), $crate::SaidValue::from($value))),+])
    };
}
