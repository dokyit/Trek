//! What Trek says about a custom OpenAI-compatible endpoint (`trek_core::custom_endpoint`): asking
//! it for its models, and putting what goes wrong at its address into one line that says what to
//! do. The endpoint is the user's, so it can be anything: a gateway that wants a key, a server
//! that has no model list, one that answers a web page where the API should be.

use super::{AccumulatedToolCall, content_text, openai_usage, reasoning_text};
use serde_json::Value;
use std::time::Duration;
use trek_core::TokenUsage;
use trek_core::catalog::{DirectProvider, ModelInfo};
use trek_core::custom_endpoint::{is_private_host, place};
use trek_i18n::{Said, said};

/// What asking an endpoint for its models found.
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    /// It answers, and lists these models.
    Works(Vec<ModelInfo>),
    /// It answers, but has no list of models (or an empty one): their ids are typed by hand.
    NoList,
    /// It can't be used as it is, and why, in a line.
    Failed(Said),
}

/// A client for a custom endpoint: it never follows a redirect, so a key goes to the address the
/// user typed and to no other.
pub fn client(timeout: Option<Duration>) -> reqwest::Client {
    let mut client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    if let Some(t) = timeout {
        client = client.timeout(t);
    }
    client.build().unwrap_or_default()
}

/// Ask `base_url` (as `custom_endpoint::normalize` gives it) for its models with `key`, if there
/// is one. Nothing is spent.
pub async fn check(base_url: &str, key: Option<&str>) -> Check {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let mut req = client(Some(Duration::from_secs(12)))
        .get(&url)
        .header("Accept", "application/json");
    let key = key.map(str::trim).filter(|k| !k.is_empty());
    if let Some(key) = key {
        req = req.bearer_auth(key);
    }
    let place = place(base_url);
    let response = match req.send().await {
        Ok(r) => r,
        Err(e) => return Check::Failed(unreachable_words(&e, base_url)),
    };
    let status = response.status().as_u16();
    match status {
        200 => {
            let Ok(v) = response.json::<Value>().await else {
                return Check::Failed(said!("endpoint-web-page", place = place));
            };
            let models = super::parse_direct_models(&v);
            if models.is_empty() {
                Check::NoList
            } else {
                Check::Works(models)
            }
        }
        401 | 403 => Check::Failed(if key.is_none() {
            said!("endpoint-wants-key", place = place)
        } else {
            said!("endpoint-key-refused", place = place)
        }),
        404 | 405 | 501 => Check::NoList,
        300..=399 => Check::Failed(said!(
            "error-endpoint-moved",
            name = place,
            place = redirected_to(
                base_url,
                response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
            )
        )),
        500.. => Check::Failed(said!(
            "endpoint-own-error",
            place = place,
            status = status.to_string()
        )),
        _ => Check::Failed(said!(
            "endpoint-odd-answer",
            place = place,
            status = status.to_string()
        )),
    }
}

/// Why a request to `base_url` never got an answer, as a sentence.
pub fn unreachable_words(e: &reqwest::Error, base_url: &str) -> Said {
    let place = place(base_url);
    let own = reqwest::Url::parse(base_url)
        .ok()
        .and_then(|u| u.host_str().map(is_private_host))
        .unwrap_or(false);
    let chain = {
        let mut s = e.to_string();
        let mut source = std::error::Error::source(e);
        while let Some(inner) = source {
            s.push(' ');
            s.push_str(&inner.to_string());
            source = inner.source();
        }
        s.to_lowercase()
    };
    if chain.contains("certificate") || chain.contains("tls") || chain.contains("ssl") {
        return if own {
            said!("error-endpoint-certificate-own", place = place)
        } else {
            said!("error-endpoint-certificate", place = place)
        };
    }
    if e.is_timeout() {
        return if own {
            said!("error-endpoint-timeout-own", place = place)
        } else {
            said!("error-endpoint-timeout", place = place)
        };
    }
    if e.is_connect() {
        return if own {
            said!("error-endpoint-nothing-answers", place = place)
        } else {
            said!("error-endpoint-not-connected", place = place)
        };
    }
    said!(
        "error-endpoint-unreachable",
        place = place,
        error = e.to_string()
    )
}

/// A chat request the endpoint turned down (`status`, and the `message` it gave), in one line that
/// says what to do about it; `None` when its own words say it better. `key_sent`: whether a key
/// went with the request. `location`: where a redirect points.
pub fn refusal(
    provider: &DirectProvider,
    base_url: &str,
    model: &str,
    key_sent: bool,
    status: u16,
    message: &str,
    location: Option<&str>,
) -> Option<Said> {
    let name = provider.name;
    // A full context is for Trek to make room for, whatever else the message says.
    if super::failure::is_context_overflow(message) {
        return None;
    }
    // LiteLLM ends every error with the model group it served, whatever went wrong.
    let lower = message.to_lowercase();
    let said = lower
        .split("received model group")
        .next()
        .unwrap_or(&lower)
        .to_string();
    let says_model = [
        "model_not_found",
        "model not found",
        "no such model",
        "unknown model",
        "invalid model",
    ]
    .iter()
    .any(|w| said.contains(w))
        // "The model `x` does not exist": it names the model that was asked for.
        || (said.contains("model")
            && said.contains(&model.to_lowercase())
            && ["does not exist", "doesn't exist", "not found", "no such"]
                .iter()
                .any(|w| said.contains(w)));
    Some(match status {
        401 | 403 if !key_sent => said!("error-endpoint-wants-key", name = name),
        401 => said!("error-endpoint-key-refused", name = name),
        404 | 400 | 422 if says_model => {
            said!("error-endpoint-no-model", name = name, model = model)
        }
        404 | 405 | 501 => said!(
            "error-endpoint-no-chat",
            name = name,
            url = format!("{}/chat/completions", base_url.trim_end_matches('/'))
        ),
        300..=399 => said!(
            "error-endpoint-moved",
            name = name,
            place = redirected_to(base_url, location)
        ),
        _ => return None,
    })
}

/// Where a redirect from `base_url` points, for a sentence: the host and path, without the query
/// (which can carry a token). "somewhere else" when it names nothing.
pub fn redirected_to(base_url: &str, location: Option<&str>) -> Said {
    let target = location.map(str::trim).filter(|l| !l.is_empty());
    let url = target.and_then(|l| {
        reqwest::Url::parse(l)
            .ok()
            .or_else(|| reqwest::Url::parse(base_url).ok()?.join(l).ok())
    });
    match url {
        Some(u) => {
            let host = u.host_str().unwrap_or_default();
            let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
            let shown = format!("{}://{host}{port}{}", u.scheme(), u.path());
            shown.chars().take(120).collect::<String>().into()
        }
        None => said!("error-endpoint-moved-elsewhere"),
    }
}

/// What a 200 answer that wasn't a stream held.
pub enum Whole {
    /// A complete chat reply: the server doesn't stream, or ignored `stream: true`.
    Reply(Box<Reply>),
    /// Not a chat reply: what it started with (for words about it).
    Other(String),
}

/// A complete (non-streamed) chat reply, as the stream would have built it.
#[derive(Default)]
pub struct Reply {
    pub text: String,
    pub reasoning: Option<String>,
    pub tool_calls: Vec<AccumulatedToolCall>,
    pub finish: Option<String>,
    pub usage: Option<(TokenUsage, Option<f64>)>,
    /// An `{"error": …}` the server gave in a 200.
    pub error: Option<Value>,
}

/// Read `raw`, the whole body of a 200 answer to a streamed request that carried no event: a
/// server that doesn't stream answers with the finished reply in one piece.
pub fn whole_reply(raw: &[u8]) -> Whole {
    let text = String::from_utf8_lossy(raw);
    let trimmed = text.trim();
    let other = || {
        let head: String = trimmed.chars().take(60).collect();
        Whole::Other(head.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
        return other();
    };
    if let Some(error) = v.get("error").filter(|e| !e.is_null()) {
        return Whole::Reply(Box::new(Reply {
            error: Some(error.clone()),
            ..Reply::default()
        }));
    }
    let Some(choice) = v["choices"].get(0) else {
        return other();
    };
    let message = &choice["message"];
    let mut reply = Reply {
        text: content_text(message).unwrap_or_default(),
        reasoning: reasoning_text(message),
        finish: choice["finish_reason"].as_str().map(str::to_string),
        usage: openai_usage(&v),
        ..Reply::default()
    };
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        let f = &call["function"];
        reply.tool_calls.push(AccumulatedToolCall {
            id: call["id"].as_str().unwrap_or_default().to_string(),
            name: f["name"].as_str().unwrap_or_default().to_string(),
            arguments: match &f["arguments"] {
                Value::String(a) => a.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            },
        });
    }
    Whole::Reply(Box::new(reply))
}

/// The line for an answer that was neither a stream nor a chat reply: usually a web page, from an
/// address that isn't the API's.
pub fn not_a_chat_reply(provider: &DirectProvider, started_with: &str) -> Said {
    if started_with.is_empty() {
        said!("error-endpoint-empty-reply", name = provider.name)
    } else {
        said!(
            "error-endpoint-not-a-reply",
            name = provider.name,
            start = started_with
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use trek_core::catalog::Wire;

    fn provider() -> DirectProvider {
        DirectProvider {
            id: "custom-test",
            name: "Work gateway",
            base_url: "https://llm.example.com/v1",
            wire: Wire::OpenAiChat,
            env_key: None,
            local: false,
        }
    }

    #[test]
    fn a_refusal_says_what_to_do() {
        let p = provider();
        let at = "https://llm.example.com/v1";
        let say =
            |key_sent, status, message| refusal(&p, at, "gpt-x", key_sent, status, message, None);
        assert_eq!(
            say(false, 401, "Unauthorized").as_deref(),
            Some("Work gateway wants a key. Add the one it was set up with in Settings → Models.")
        );
        assert!(say(true, 401, "bad").unwrap().contains("refused this key"));
        assert!(
            say(true, 404, "The model `gpt-x` does not exist")
                .unwrap()
                .contains("has no model called gpt-x")
        );
        assert!(
            say(true, 400, "model not found: gpt-x")
                .unwrap()
                .contains("has no model called gpt-x")
        );
        let nowhere = say(true, 404, "404 page not found").unwrap();
        assert!(
            nowhere.contains("https://llm.example.com/v1/chat/completions")
                && nowhere.contains("/v1"),
            "{nowhere}"
        );
        assert!(say(true, 302, "").unwrap().contains("somewhere else"));
        // A redirect says where it points, without a query, and that the address can't be edited.
        let moved = refusal(
            &p,
            at,
            "gpt-x",
            true,
            301,
            "",
            Some("/gateway/v1?token=abc"),
        )
        .unwrap();
        assert!(
            moved.contains("https://llm.example.com/gateway/v1")
                && !moved.contains("token")
                && moved.contains("add a new endpoint"),
            "{moved}"
        );
        let elsewhere = refusal(
            &p,
            at,
            "gpt-x",
            true,
            308,
            "",
            Some("https://other.example.org/v1"),
        )
        .unwrap();
        assert!(
            elsewhere.contains("https://other.example.org/v1"),
            "{elsewhere}"
        );
        // A server that says "model" in every error isn't missing the model: LiteLLM's tail.
        let litellm = "tools.0.function.parameters: invalid schema\nReceived Model Group=gpt-x\nAvailable Model Group Fallbacks=None";
        assert_eq!(say(true, 400, litellm), None);
        assert_eq!(
            say(true, 400, "Invalid model name passed in model=gpt-y")
                .map(|l| l.contains("has no model")),
            Some(true)
        );
        // A full context is Trek's to make room for.
        for full in [
            "This model's maximum context length is 8192 tokens. However, you requested 9000 tokens. The model is invalid for this length.",
            "litellm.ContextWindowExceededError: prompt is too long\nReceived Model Group=gpt-x",
        ] {
            assert_eq!(say(true, 400, full), None, "{full}");
        }
        // Its own words say a bad request better.
        assert_eq!(say(true, 400, "max_tokens is too large"), None);
        assert_eq!(say(true, 500, "boom"), None);
        assert_eq!(say(true, 429, "slow down"), None);
    }

    #[test]
    fn a_reply_in_one_piece_is_read_as_the_stream_would_have() {
        let body = json!({
            "choices": [{
                "message": {
                    "content": "Done.",
                    "reasoning_content": "thinking",
                    "tool_calls": [
                        { "id": "c1", "type": "function", "function": { "name": "read_file", "arguments": "{\"path\":\"a\"}" } },
                        { "id": "c2", "type": "function", "function": { "name": "list_dir", "arguments": { "path": "." } } }
                    ]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 3 }
        });
        let Whole::Reply(r) = whole_reply(body.to_string().as_bytes()) else {
            panic!("a chat reply");
        };
        assert_eq!(r.text, "Done.");
        assert_eq!(r.reasoning.as_deref(), Some("thinking"));
        assert_eq!(r.finish.as_deref(), Some("tool_calls"));
        assert_eq!(r.tool_calls.len(), 2);
        assert_eq!(
            (
                r.tool_calls[0].id.as_str(),
                r.tool_calls[0].name.as_str(),
                r.tool_calls[0].arguments.as_str()
            ),
            ("c1", "read_file", "{\"path\":\"a\"}")
        );
        assert_eq!(r.tool_calls[1].arguments, "{\"path\":\".\"}");
        assert!(r.usage.is_some());

        let Whole::Reply(e) = whole_reply(br#"{"error":{"message":"overloaded"}}"#) else {
            panic!("an error in a 200");
        };
        assert!(e.error.is_some());

        for page in [
            "<html><body>Welcome to nginx!</body></html>",
            "",
            "{\"hello\":1}",
            "[]",
        ] {
            let Whole::Other(_) = whole_reply(page.as_bytes()) else {
                panic!("{page:?} isn't a chat reply");
            };
        }
        let Whole::Other(head) = whole_reply(b"<html>\n  <body>Welcome to nginx! and a very long page after it, going on and on and on</body>") else {
            panic!()
        };
        assert!(
            head.starts_with("<html> <body>Welcome") && head.chars().count() <= 60,
            "{head}"
        );
        let said = not_a_chat_reply(&provider(), &head);
        assert!(
            said.starts_with("Work gateway answered, but not with a chat reply"),
            "{said}"
        );
        assert!(!said.contains('\n'));
    }
}
