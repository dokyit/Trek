//! Turns that fail for a reason that passes: the network going away, the agent's process
//! crashing, its answer running into its output limit. Trek takes those up again by itself
//! (`trek-app`'s `workspace::recover`), so a turn counts as failed only once recovery gives up.
//! Here: which kind of failure an error is (by what it says, not its exact wording), what to
//! tell the user of the ones only they can fix, and when to try again.

use crate::types::AgentId;
use std::time::Duration;

/// What kind of failure an agent's error is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The network or the provider's servers: can't resolve or reach them, the connection was
    /// refused, reset or dropped, a gateway in between failed. Passes by itself.
    Network,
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
    "502 bad gateway",
    "503 service unavailable",
    "504 gateway",
    "status 502",
    "status 503",
    "status 504",
    "overloaded_error",
    "an internal error occurred",
];

/// Of an agent that crashed or never started answering.
const CRASH: &[&str] = &[
    "exited unexpectedly",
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
    if NETWORK.iter().any(|s| e.contains(s)) && !NOT_NETWORK.iter().any(|s| e.contains(s)) {
        return Failure::Network;
    }
    if CRASH.iter().any(|s| e.contains(s)) {
        return Failure::Crash;
    }
    Failure::Other
}

/// A failure, said so the user knows what to fix. Most agents' errors already do; the ones
/// that don't (a provider's raw JSON, a full disk, a model the account can't use) get a plain
/// reading. Anything else is returned as it was.
pub fn plain(error: &str) -> String {
    let e = error.trim();
    let lower = e.to_lowercase();
    if lower.contains("no space left on device") || lower.contains("os error 28") {
        return "The disk is full, so the agent couldn't start its tools. Free some space on this Mac, then send again.".into();
    }
    // A provider's error wrapped in its JSON body: what its message says.
    let mut text = match json_message(e) {
        Some(message) => {
            let status = provider_status(e);
            match status {
                Some(s) => format!("The provider refused the request ({s}): {message}"),
                None => format!("The provider refused the request: {message}"),
            }
        }
        None => e.strip_prefix("Internal error: ").unwrap_or(e).to_string(),
    };
    if lower.contains("model is not supported") || lower.contains("model is not available") {
        text.push_str(" Pick another model for this thread, or sign the agent in with an account that has it.");
    }
    text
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

/// Resends after the network failed before recovery gives up.
pub const MAX_TRIES: u32 = 5;

/// How long after the first failure recovery gives up, connection or not.
pub const GIVE_UP_AFTER_MS: i64 = 30 * 60_000;

/// The first wait before the connection is looked at again.
pub const FIRST_WAIT_MS: i64 = 5_000;

/// The longest wait between looks.
pub const MAX_WAIT_MS: i64 = 2 * 60_000;

/// When to look at the connection next, for a turn whose network failed first at `since`,
/// after `tries` resends that failed again: soon at first, less often the longer it's down
/// and the more resends failed, never past the give-up time. `None`: recovery gives up.
pub fn next_try(since: i64, now: i64, tries: u32) -> Option<i64> {
    let deadline = since + GIVE_UP_AFTER_MS;
    if tries >= MAX_TRIES || now >= deadline {
        return None;
    }
    let wait = ((now - since) / 4)
        .max(FIRST_WAIT_MS << tries.min(8))
        .min(MAX_WAIT_MS);
    Some((now + wait).min(deadline))
}

/// What the thread says while it waits for the connection.
pub const OFFLINE_TITLE: &str = "Offline";

/// The note left in place of a network error Trek is recovering from.
pub fn offline_note(error: &str) -> String {
    format!(
        "{} · Trek carries on when the connection is back.",
        error.trim()
    )
}

/// What a turn that recovery gave up on says.
pub fn gave_up(error: &str, tries: u32) -> String {
    let error = error.trim().trim_end_matches('.');
    match tries {
        0 => format!(
            "{error}. Trek waited 30 minutes for the connection; send a message to try again."
        ),
        n => format!(
            "{error}. Trek tried again {n} {} and gave up; send a message to try again.",
            if n == 1 { "time" } else { "times" }
        ),
    }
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
            "an internal error occurred (error ID: b0798c535b2c4305b52582cb59175ad5)",
            "API Error: 529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}",
            "fetch failed",
        ] {
            assert_eq!(classify(e), Failure::Network, "{e}");
        }
    }

    #[test]
    fn crashes_output_limits_and_stops_are_their_own() {
        assert_eq!(classify("Claude Code exited unexpectedly"), Failure::Crash);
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
    fn retries_back_off_and_give_up_after_five_tries_or_half_an_hour() {
        let since = 1_000_000;
        // At first: five seconds, then more the longer it's down.
        assert_eq!(next_try(since, since, 0), Some(since + 5_000));
        assert_eq!(
            next_try(since, since + 60_000, 0),
            Some(since + 60_000 + 15_000)
        );
        assert_eq!(
            next_try(since, since + 20 * 60_000, 0),
            Some(since + 22 * 60_000)
        );
        // Each resend that failed again doubles the least wait.
        let waits: Vec<i64> = (0..=MAX_TRIES)
            .map(|tries| next_try(since, since, tries).map_or(-1, |at| at - since))
            .collect();
        assert_eq!(waits, [5_000, 10_000, 20_000, 40_000, 80_000, -1]);
        // Never past the half hour, and nothing after it.
        assert_eq!(
            next_try(since, since + GIVE_UP_AFTER_MS - 1_000, 0),
            Some(since + GIVE_UP_AFTER_MS)
        );
        assert_eq!(next_try(since, since + GIVE_UP_AFTER_MS, 0), None);
        assert_eq!(next_try(since, since, MAX_TRIES), None);
    }

    #[test]
    fn what_a_recovered_or_abandoned_turn_says() {
        assert_eq!(
            offline_note("API Error: Connection refused (ECONNREFUSED)"),
            "API Error: Connection refused (ECONNREFUSED) · Trek carries on when the connection is back."
        );
        assert_eq!(
            gave_up("Connection error.", 5),
            "Connection error. Trek tried again 5 times and gave up; send a message to try again."
        );
        assert!(gave_up("ENOTFOUND", 0).contains("waited 30 minutes"));
        assert_eq!(probe_hosts(&AgentId::ClaudeCode)[0], "api.anthropic.com");
    }
}
