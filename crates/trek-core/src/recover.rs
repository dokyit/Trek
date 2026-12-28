//! Turns that fail for a reason that passes: the network going away, the agent's process
//! crashing, its answer running into its output limit. Trek takes those up again by itself
//! (`trek-app`'s `workspace::recover`), so a turn counts as failed only once recovery gives up.
//! Here: which kind of failure an error is (by what it says, not its exact wording), what to
//! tell the user of the ones only they can fix, and when to try again.

use crate::types::AgentId;
use std::time::Duration;
use trek_i18n::{Said, said};

/// What kind of failure an agent's error is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The network: can't resolve or reach the provider, the connection was refused, reset,
    /// dropped or timed out. Passes by itself, however long that takes.
    Network,
    /// The provider answered that it can't just now: a 5xx, overloaded. Usually passes; tried
    /// again for a while (`SERVER_TRIES`), not for as long as a lost connection.
    Server,
    /// The agent's process ended mid-turn and said so ("Claude Code exited unexpectedly"), or
    /// never answered as it started. Not a session that ended with nothing said (Trek's "The
    /// agent stopped unexpectedly."), nor one Trek's own code panicked in: those stay failures.
    Crash,
    /// The answer ran into the model's output limit.
    OutputLimit,
    /// The user stopped it (or quit Trek with it running): no failure at all.
    UserStop,
    /// Anything else: an account, a key, a model, a request the provider refused. Only the user
    /// can fix these, so they stay failures.
    Other,
}

/// Of a network-class error, what it says in lower case.
const NETWORK: &[&str] = &[
    "enotfound",
    "eai_again",
    "econnrefused",
    "econnreset",
    "econnaborted",
    "etimedout",
    "enetunreach",
    "enetdown",
    "ehostunreach",
    "ehostdown",
    "epipe",
    "socket hang up",
    "can't reach the api server",
    "cannot reach the api server",
    "connection error",
    "connection refused",
    "connection reset",
    "connection dropped",
    "connection closed",
    "connection timed out",
    "network error",
    "network is unreachable",
    "fetch failed",
    "dns error",
    "failed to lookup address",
    "nodename nor servname",
    "temporary failure in name resolution",
    "error sending request",
    "stream disconnected",
    "provider unreachable",
    "unable to connect",
    "request timed out",
    "check your internet",
];

/// Of a server that answered it can't just now.
const SERVER: &[&str] = &[
    "502 bad gateway",
    "503 service unavailable",
    "504 gateway",
    "status 502",
    "status 503",
    "status 504",
    "status 529",
    "api error: 502",
    "api error: 503",
    "api error: 504",
    "api error: 529",
    "529 overloaded",
    "overloaded errors",
    "overloaded_error",
    "an internal error occurred",
];

/// Of an agent that crashed or never started answering.
const CRASH: &[&str] = &[
    "exited unexpectedly",
    // With the last it wrote to its log ("Claude Code exited: out of memory").
    " exited: ",
    "didn't answer initialize",
    "did not answer initialize",
    "didn't answer thread/start",
    "didn't answer session/new",
    "killed by signal",
];

/// Of an answer cut off at the model's output limit.
const OUTPUT_LIMIT: &[&str] = &[
    "hit its output limit",
    "output token maximum",
    "exceeded the maximum output tokens",
    "max_output_tokens",
];

/// What the user stopping a turn leaves as its last word.
const USER_STOP: &[&str] = &[
    "interrupted",
    "work left running in the background stopped when trek closed",
];

/// Errors that look like the network's but are the account's: never retried.
const NOT_NETWORK: &[&str] = &[
    "api key",
    "authenticate",
    "unauthorized",
    "forbidden",
    "payment required",
    "credits",
    "not supported",
    "permission",
];

/// Which kind of failure `error` is. Matched by what it says, in any agent's wording.
pub fn classify(error: &str) -> Failure {
    let e = error.trim().to_lowercase();
    if USER_STOP.iter().any(|s| e == *s) {
        return Failure::UserStop;
    }
    if OUTPUT_LIMIT.iter().any(|s| e.contains(s)) {
        return Failure::OutputLimit;
    }
    // A server that turned the request down (a 4xx) has answered: whatever words its body
    // uses, asking again gets the same.
    if !NOT_NETWORK.iter().any(|s| e.contains(s)) && !turned_down(&e) {
        if NETWORK.iter().any(|s| e.contains(s)) {
            return Failure::Network;
        }
        if SERVER.iter().any(|s| e.contains(s)) {
            return Failure::Server;
        }
    }
    if CRASH.iter().any(|s| e.contains(s)) {
        return Failure::Crash;
    }
    Failure::Other
}

/// Whether `error` is whoever runs the model turning the request down, over the account, the key
/// or the model: asked again as it was, it gets the same.
pub fn refused(error: &str) -> bool {
    let e = error.trim().to_lowercase();
    NOT_NETWORK.iter().any(|s| e.contains(s)) || turned_down(&e)
}

/// Whether `e` (lower case) carries a 4xx status: after "status", or as Trek's own requests to
/// a provider say it ("400 Bad Request: …", "Anthropic API 400 Bad Request: …"). Not 408,
/// which is a timeout.
fn turned_down(e: &str) -> bool {
    let refused = |after: &str| {
        let code: String = after.chars().take_while(char::is_ascii_digit).collect();
        code.len() == 3 && code.starts_with('4') && code != "408"
    };
    refused(e)
        || ["status ", "api error: ", "anthropic api ", "http "]
            .iter()
            .any(|before| {
                e.match_indices(before)
                    .any(|(at, _)| refused(&e[at + before.len()..]))
            })
}

/// A failure, said so the user knows what to fix. Most agents' errors already do; the ones
/// that don't (a provider's raw JSON, a full disk, a model the account can't use) get a plain
/// reading. Anything else is returned as it was.
pub fn plain(error: impl Into<Said>) -> Said {
    let error = trimmed(error);
    let lower = error.to_lowercase();
    if lower.contains("no space left on device") || lower.contains("os error 28") {
        return said!("error-disk-full");
    }
    // `EMFILE`, which this process is at, or `ENFILE`, which the whole computer is, as Rust says
    // them: an agent's own ("EMFILE: too many open files, watch") stays in its own words.
    if cfg!(unix)
        && ["(os error 24)", "(os error 23)"]
            .iter()
            .any(|s| lower.contains(s))
    {
        return said!("error-too-many-files");
    }
    // A provider's error wrapped in its JSON body: what its message says.
    let text = match (json_message(&error), provider_status(&error)) {
        (Some(message), Some(status)) => {
            said!(
                "error-provider-refused-status",
                status = status,
                message = message
            )
        }
        (Some(message), None) => said!("error-provider-refused", message = message),
        (None, _) => match error.strip_prefix("Internal error: ") {
            Some(rest) => rest.into(),
            None => error,
        },
    };
    if lower.contains("model is not supported") || lower.contains("model is not available") {
        return text.and(" ", said!("error-other-model"));
    }
    text
}

fn trimmed(error: impl Into<Said>) -> Said {
    let error = error.into();
    match error.trim() {
        t if t.len() == error.len() => error,
        t => t.into(),
    }
}

/// `error`, then `more` as a sentence of its own.
fn followed(error: impl Into<Said>, more: Said) -> Said {
    let error = trimmed(error);
    let between = if error.ends_with('.') { " " } else { ". " };
    error.and(between, more)
}

/// `"message":"…"` in an error's JSON body, the innermost one.
fn json_message(e: &str) -> Option<String> {
    let start = e.find('{')?;
    let value: serde_json::Value = serde_json::from_str(e[start..].trim()).ok()?;
    let mut found = None;
    let mut at = Some(&value);
    while let Some(v) = at {
        if let Some(m) = v.get("message").and_then(|m| m.as_str()) {
            found = Some(m.to_string());
        }
        at = v.get("error");
    }
    found
}

/// "403 Forbidden" from "API error (status 403 Forbidden): …".
fn provider_status(e: &str) -> Option<String> {
    let rest = &e[e.find("status ")? + "status ".len()..];
    let end = rest.find([')', ':'])?;
    Some(rest[..end].trim().to_string())
}

/// The first waits after the network failed, each longer than the last.
const WAITS_MS: [i64; 4] = [15_000, 30_000, 60_000, 2 * 60_000];

/// Every wait after those.
const LONG_WAIT_MS: i64 = 5 * 60_000;

/// How much waiting Trek does for one outage before it gives up. Counted as the waits
/// themselves, not the clock: a Mac asleep, or Trek closed, uses none of it up.
pub const RETRY_FOR_MS: i64 = 2 * 60 * 60_000;

/// How many times in one outage a server may answer that it can't (`Failure::Server`) before
/// Trek gives up: about half an hour of the waits above.
pub const SERVER_TRIES: u32 = 9;

/// The wait ahead of the try after `tries` that failed.
fn wait_after(tries: u32) -> i64 {
    WAITS_MS
        .get(tries as usize)
        .copied()
        .unwrap_or(LONG_WAIT_MS)
}

/// When to try again, `tries` tries into an outage (a look that found no connection, or a
/// resend that failed again). `None`: the waits have added up to `RETRY_FOR_MS`, and recovery
/// gives up.
pub fn next_try(now: i64, tries: u32) -> Option<i64> {
    let mut waited = 0;
    for n in 0..tries {
        waited += wait_after(n);
        if waited >= RETRY_FOR_MS {
            return None;
        }
    }
    Some(now + wait_after(tries).min(RETRY_FOR_MS - waited))
}

/// When the next try is, as the thread says it: "Trying again in 2 min".
pub fn trying_again(next: Option<i64>, now: i64) -> Said {
    let secs = next.map_or(0, |at| (at - now + 999) / 1000);
    match secs {
        ..=0 => said!("composer-offline-now"),
        1..60 => said!("composer-offline-seconds", seconds = secs),
        _ => said!("composer-offline-minutes", minutes = (secs + 59) / 60),
    }
}

/// What the thread says while it waits for the connection.
pub const OFFLINE_TITLE: &str = "Offline";

/// How the note left in place of a network error ends, in English.
const OFFLINE_NOTE: &str = " · Trek carries on when the connection is back.";

/// The note left in place of a network error Trek is recovering from.
pub fn offline_note(error: impl Into<Said>) -> Said {
    trimmed(error).and(" · ", said!("notice-offline"))
}

/// The note left in place of the error of an agent that crashed: `agent` was started again.
pub fn restarted_note(error: impl Into<Said>, agent: &str) -> Said {
    followed(error, said!("notice-restarted", agent = agent))
}

/// The note left in place of the error of an answer cut off at the output limit.
pub fn continued_note(error: impl Into<Said>) -> Said {
    followed(error, said!("notice-asked-to-carry-on"))
}

/// Whether `text` is such a note.
pub fn is_offline_note(text: &str) -> bool {
    text.ends_with(OFFLINE_NOTE)
}

/// What a turn that recovery gave up on says.
pub fn gave_up(error: impl Into<Said>) -> Said {
    followed(error, said!("error-gave-up"))
}

/// The hosts that say whether `agent` can reach its provider: any of them answering is enough.
pub fn probe_hosts(agent: &AgentId) -> &'static [&'static str] {
    match agent {
        AgentId::ClaudeCode => &["api.anthropic.com", "claude.ai"],
        AgentId::Codex => &["chatgpt.com", "api.openai.com"],
        AgentId::OpenCode => &["opencode.ai", "api.anthropic.com"],
        AgentId::Direct(p) if p == "anthropic" => &["api.anthropic.com"],
        AgentId::Direct(p) if p == "openrouter" => &["openrouter.ai"],
        AgentId::Direct(p) if p == "openai" => &["api.openai.com"],
        AgentId::Acp(id) if id == "grok" => &["api.x.ai", "x.ai"],
        _ => &["api.anthropic.com", "api.openai.com", "www.apple.com"],
    }
}

/// How long one look at a host may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether this Mac can reach `agent`'s provider now: a name lookup and a connection to port
/// 443 of one of its hosts.
pub async fn online(agent: &AgentId) -> bool {
    for host in probe_hosts(agent) {
        let connect = tokio::net::TcpStream::connect((*host, 443));
        if let Ok(Ok(_)) = tokio::time::timeout(PROBE_TIMEOUT, connect).await {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_errors_are_known_by_what_they_say() {
        for e in [
            "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)",
            "API Error: Connection refused — a firewall or proxy may be blocking it (ECONNREFUSED)",
            "API Error: Connection dropped (ECONNRESET). A VPN, firewall, or security software can cause this. Check those or switch networks, then try again.",
            "Connection error, send a message to continue retrying",
            "unexpected status 502 Bad Gateway: Provider unreachable: Unable to connect. Is the computer able to access the url?, url: http://127.0.0.1:10100/v1/responses",
            "error sending request for url (https://api.openai.com/v1/responses): dns error: failed to lookup address information: nodename nor servname provided, or not known",
            "stream disconnected before completion: Transport error: Error decoding response body",
            "fetch failed",
            "API Error: Request timed out. Check your internet connection and proxy settings",
            "API Error: 408 Request timed out",
            "connect ETIMEDOUT 160.79.104.10:443",
        ] {
            assert_eq!(classify(e), Failure::Network, "{e}");
        }
    }

    #[test]
    fn a_server_that_cant_just_now_is_its_own_kind() {
        for e in [
            "an internal error occurred (error ID: b0798c535b2c4305b52582cb59175ad5)",
            "API Error: 529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}",
            "API Error: Repeated 529 Overloaded errors. The API is at capacity",
            "API Error: 502 Bad Gateway",
            "API Error: 503 Service Unavailable",
            "unexpected status 504 Gateway Timeout",
            "503 Service Unavailable: try later",
        ] {
            assert_eq!(classify(e), Failure::Server, "{e}");
        }
        // About half an hour of them, where a lost connection gets two hours.
        let waited: i64 = (0..SERVER_TRIES)
            .filter_map(|tries| next_try(0, tries))
            .sum();
        assert_eq!(waited, 1_725_000);
    }

    #[test]
    fn a_server_that_turns_the_request_down_stays_a_failure() {
        for e in [
            "API Error: 400 {\"message\":\"the last connection error is in your history\"}",
            "unexpected status 404 Not Found: connection closed",
            "API Error: 401 fetch failed",
            "unexpected status 429 Too Many Requests: overloaded_error",
            "HTTP 422: request timed out",
            "400 Bad Request: Request timed out",
            "Anthropic API 400 Bad Request: connection error",
            "API Error: Claude Code is unable to respond to this request, which appears to violate our Usage Policy",
            "The provider refused the request (403 Forbidden): not from here",
        ] {
            assert_eq!(classify(e), Failure::Other, "{e}");
        }
    }

    #[test]
    fn crashes_output_limits_and_stops_are_their_own() {
        assert_eq!(classify("Claude Code exited unexpectedly"), Failure::Crash);
        assert_eq!(
            classify("Claude Code exited: assertion failed"),
            Failure::Crash
        );
        assert_eq!(
            classify("OpenCode didn't answer initialize in 30s"),
            Failure::Crash
        );
        assert_eq!(
            classify("codex app-server didn't answer thread/start in 30s"),
            Failure::Crash
        );
        // Ended with nothing said, or Trek's own session code panicked: no crash Trek can fix by
        // starting it again.
        assert_eq!(classify("The agent stopped unexpectedly."), Failure::Other);
        assert_eq!(
            classify("the agent session crashed: task 12 panicked"),
            Failure::Other
        );
        assert_eq!(
            classify("The agent hit its output limit."),
            Failure::OutputLimit
        );
        assert_eq!(
            classify("API Error: Claude's response exceeded the 32000 output token maximum."),
            Failure::OutputLimit
        );
        assert_eq!(classify("Interrupted"), Failure::UserStop);
        assert_eq!(classify(" interrupted\n"), Failure::UserStop);
        assert_eq!(
            classify("Work left running in the background stopped when Trek closed"),
            Failure::UserStop
        );
        // A message that only mentions being interrupted isn't the stop itself.
        assert_eq!(
            classify("The request was interrupted by the server"),
            Failure::Other
        );
    }

    #[test]
    fn account_and_config_errors_stay_failures() {
        for e in [
            "Your organization has disabled Claude subscription access for Claude Code · Use an Anthropic API key instead, or ask your admin to enable access",
            "Internal error: This API key has expired. Create a new API key in OpenCode Console and replace it in your client or secret store.",
            "The 'gpt-5.6-sol' model is not supported when using Codex with a ChatGPT account.",
            "402 Payment Required: Prompt tokens limit exceeded: 35628 > 4520. To increase, visit https://openrouter.ai and adjust the key's total limit",
            "Internal error: This request requires more credits, or fewer max_tokens. You requested up to 32000 tokens, but can only afford 2598.",
            "Grok has no plan mode, so it could change files, and this task is read-only. Ask another agent for advice.",
            "Failed to authenticate: this login reached its time limit and cannot be renewed. Run `claude auth login` to sign in again",
            // A gateway error about the key is the account's, whatever else it says.
            "unexpected status 503 Service Unavailable: invalid API key",
            "API Error: 400 duplicate tool_use ID in conversation history.",
            "Invalid API key · Please run /login",
            "Client error: Protocol error (invalid_argument): There is an issue with this request, please try a different model.",
        ] {
            assert_eq!(classify(e), Failure::Other, "{e}");
        }
    }

    #[test]
    fn errors_that_hide_the_fix_are_said_plainly() {
        let free = r#"Internal error: API error (status 403 Forbidden): permission_error: Provider error 403: {"type":"error","error":{"type":"FreeTierError","message":"OpenCode's free tier can only be used from within OpenCode. Download it at https://opencode.ai and keep building."}}"#;
        assert_eq!(
            plain(free),
            "The provider refused the request (403 Forbidden): OpenCode's free tier can only be used from within OpenCode. Download it at https://opencode.ai and keep building."
        );
        assert!(
            plain("creating /var/folders/5n/T/trek-mcp-1-0.json: No space left on device (os error 28)")
                .starts_with("The disk is full")
        );
        #[cfg(unix)]
        assert!(
            plain(
                "creating /var/folders/5n/T/trek-mcp-1-0.json: Too many open files (os error 24)"
            )
            .starts_with("Trek has too many files open")
        );
        let agents_own = "EMFILE: too many open files, watch '/work/src'";
        assert_eq!(plain(agents_own), agents_own);
        assert_eq!(
            plain(
                "The 'gpt-5.6-sol' model is not supported when using Codex with a ChatGPT account."
            ),
            "The 'gpt-5.6-sol' model is not supported when using Codex with a ChatGPT account. Pick another model for this thread, or sign the agent in with an account that has it."
        );
        assert_eq!(
            plain(
                "Internal error: This API key has expired. Create a new API key in OpenCode Console."
            ),
            "This API key has expired. Create a new API key in OpenCode Console."
        );
        // Already plain: as it was.
        let org = "Your organization has disabled Claude subscription access for Claude Code · Use an Anthropic API key instead, or ask your admin to enable access";
        assert_eq!(plain(org), org);
    }

    #[test]
    fn the_wait_grows_to_five_minutes_and_stops_at_two_hours() {
        let waits: Vec<i64> = (0..)
            .map_while(|tries| next_try(1_000, tries).map(|at| at - 1_000))
            .collect();
        assert_eq!(
            waits[..6],
            [15_000, 30_000, 60_000, 120_000, 300_000, 300_000]
        );
        assert!(
            waits[4..waits.len() - 1].iter().all(|w| *w == 5 * 60_000),
            "{waits:?}"
        );
        // Two hours of waiting in all, the last wait cut to fit.
        assert_eq!(waits.iter().sum::<i64>(), RETRY_FOR_MS);
        assert_eq!(waits.len(), 28);
        assert_eq!(next_try(0, waits.len() as u32), None);
        assert_eq!(next_try(0, u32::MAX), None);
        // Counted in waits: how late it is makes no difference (a Mac that slept all night).
        assert_eq!(
            next_try(12 * 60 * 60_000, 3),
            Some(12 * 60 * 60_000 + 120_000)
        );
    }

    #[test]
    fn the_wait_is_said_plainly() {
        assert_eq!(trying_again(Some(15_000), 0), "Trying again in 15 s");
        assert_eq!(trying_again(Some(60_000), 0), "Trying again in 1 min");
        assert_eq!(trying_again(Some(120_000), 500), "Trying again in 2 min");
        assert_eq!(trying_again(Some(5_000), 5_000), "Trying again now");
        assert_eq!(trying_again(None, 0), "Trying again now");
    }

    #[test]
    fn what_a_recovered_or_abandoned_turn_says() {
        assert_eq!(
            offline_note("API Error: Connection refused (ECONNREFUSED)"),
            "API Error: Connection refused (ECONNREFUSED) · Trek carries on when the connection is back."
        );
        assert!(is_offline_note(&offline_note("fetch failed")));
        for error in ["Connection error.", "Connection error"] {
            assert_eq!(
                gave_up(error),
                "Connection error. Trek kept trying and gave up; send a message to try again."
            );
        }
        assert_eq!(probe_hosts(&AgentId::ClaudeCode)[0], "api.anthropic.com");
    }
}
