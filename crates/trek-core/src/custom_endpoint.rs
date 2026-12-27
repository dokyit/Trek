//! Custom OpenAI-compatible endpoints: any server that speaks Chat Completions (a company's
//! gateway, LiteLLM, vLLM, a llama.cpp or Ollama on another machine, a hosted router Trek doesn't
//! list) as a model provider for Trek's own API threads.
//!
//! The user's list is `Settings::custom_endpoints`. Each entry becomes a [`DirectProvider`] under
//! the id `custom-<8 hex digits>`, so everything that already works for a provider works for it:
//! its key in the Keychain under that id and the place it answers ([`key_account`]), its model list on disk, its models in the composer's
//! menu, `AgentId::Direct("custom-…")` on a thread. [`sync`] puts the list where
//! `catalog::direct_provider` finds it; the app calls it when settings load and when the list
//! changes.
//!
//! Addresses follow the iPhone app's "server of your own" (`CustomServers.address`): https
//! anywhere, http only for this computer and the user's own network, because over plain http
//! anyone on the way could read the conversation and the key.

use crate::catalog::{DirectProvider, Wire};
use crate::settings::CustomEndpoint;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Mutex, RwLock};
use trek_i18n::{Said, said};

/// What every custom endpoint's provider id starts with.
pub const PREFIX: &str = "custom-";

/// The longest name Trek keeps for an endpoint.
pub const MAX_NAME: usize = 40;

/// Whether `id` names a custom endpoint's provider.
pub fn is_custom_id(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// A new endpoint's provider id.
pub fn new_id() -> String {
    format!(
        "{PREFIX}{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    )
}

/// Why an address can't be used, as a sentence for the person who typed it.
pub type BadAddress = Said;

/// What the user typed as a base URL, made into the address requests go to: `192.168.1.20:11434`
/// becomes `http://192.168.1.20:11434/v1`, `llm.example.com` becomes `https://llm.example.com/v1`,
/// and a copied `…/v1/chat/completions` loses its end. Plain http is for addresses of the user's
/// own only ([`is_private_host`]); a key never travels in the address.
pub fn normalize(raw: &str) -> Result<String, BadAddress> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(said!("endpoint-address-missing"));
    }
    if raw.contains(char::is_whitespace) {
        return Err(said!("endpoint-address-spaces"));
    }
    let bare = !raw.contains("://");
    let mut url = reqwest::Url::parse(&if bare {
        format!("http://{raw}")
    } else {
        raw.to_string()
    })
    .map_err(|_| said!("endpoint-address-unread-example"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(said!("endpoint-address-scheme"));
    }
    let Some(host) = url.host_str().map(str::to_string) else {
        return Err(said!("endpoint-address-unread"));
    };
    if !url.username().is_empty() || url.password().is_some() {
        return Err(said!("endpoint-address-password"));
    }
    if !is_private_host(&host) {
        if bare {
            let _ = url.set_scheme("https");
        } else if url.scheme() == "http" {
            return Err(said!("endpoint-address-public", host = host));
        }
    }
    url.set_query(None);
    url.set_fragment(None);
    let mut path = url.path().trim_end_matches('/').to_string();
    // The whole address of a call, copied from a server's docs.
    for end in ["/chat/completions", "/completions", "/models", "/responses"] {
        if let Some(rest) = path.strip_suffix(end) {
            path = rest.trim_end_matches('/').to_string();
            break;
        }
    }
    url.set_path(if path.is_empty() { "/v1" } else { &path });
    Ok(url.to_string().trim_end_matches('/').to_string())
}

/// Whether `host` (as a parsed address gives it: an IPv6 number in its brackets) is the user's
/// own: this computer, their local network or their tailnet. Decided on the form requests really
/// go to: `010.8.8.8` and `0x08080808` have already become the public `8.8.8.8` by then.
pub fn is_private_host(host: &str) -> bool {
    let h = host
        .trim_matches(|c| c == '[' || c == ']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => private_v4(v4),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => private_v4(v4),
                None => {
                    let first = v6.segments()[0];
                    v6.is_loopback()
                        || v6.is_unspecified()
                        // Unique local (Tailscale's among them) and link-local.
                        || first & 0xfe00 == 0xfc00
                        || first & 0xffc0 == 0xfe80
                }
            },
        };
    }
    if h.is_empty() {
        return false;
    }
    if h == "localhost" || h.ends_with(".localhost") {
        return true;
    }
    // A name with no dot is one only a local network answers for.
    if !h.contains('.') {
        return true;
    }
    [".local", ".lan", ".home.arpa", ".internal", ".ts.net"]
        .iter()
        .any(|end| h.ends_with(end))
}

/// Whether an address is on this computer itself.
pub fn is_loopback(base_url: &str) -> bool {
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|h| {
            let h = h.trim_matches(|c| c == '[' || c == ']');
            h == "localhost"
                || h.ends_with(".localhost")
                || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        })
}

fn private_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        // Tailscale's addresses (100.64.0.0/10).
        || (a == 100 && (64..=127).contains(&b))
}

/// The secret-store account of endpoint `id`'s key: its id and where it answers. A key saved for
/// one place is found only under that place, so an address changed in the settings file to
/// another host finds no key, and none is sent there.
pub fn key_account(id: &str, base_url: &str) -> String {
    format!("{id}@{}", origin(base_url))
}

/// Where an address is: scheme, host and port.
pub fn origin(base_url: &str) -> String {
    match reqwest::Url::parse(base_url) {
        Ok(u) => format!(
            "{}://{}:{}",
            u.scheme(),
            u.host_str().unwrap_or_default(),
            u.port_or_known_default().unwrap_or(0)
        ),
        Err(_) => base_url.to_string(),
    }
}

/// An address's host and port, for words about it ("nothing answers at 192.168.1.20:8000").
pub fn place(base_url: &str) -> String {
    match reqwest::Url::parse(base_url) {
        Ok(u) => match (u.host_str(), u.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_string(),
            _ => base_url.to_string(),
        },
        Err(_) => base_url.to_string(),
    }
}

/// What an endpoint is called until the user names it: the app that usually answers at its port,
/// else its host.
pub fn default_name(base_url: &str) -> String {
    let url = reqwest::Url::parse(base_url).ok();
    match url.as_ref().and_then(|u| u.port()) {
        // Not the built-in names: they are the ones on this computer.
        Some(11434) => format!("Ollama at {}", url_host(url.as_ref())),
        Some(1234) => format!("LM Studio at {}", url_host(url.as_ref())),
        _ => url
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| "Custom endpoint".into()),
    }
}

fn url_host(url: Option<&reqwest::Url>) -> String {
    url.and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "another computer".into())
}

/// A name as kept: trimmed, on one line, and not longer than [`MAX_NAME`].
pub fn clean_name(name: &str) -> String {
    let one_line: String = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_NAME)
        .collect();
    one_line.trim().to_string()
}

/// Model ids as typed: separated by commas, spaces or lines, each once, in order.
pub fn parse_models(typed: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in typed.split(|c: char| c == ',' || c.is_whitespace()) {
        let id = id.trim();
        if !id.is_empty() && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    out
}

/// The endpoints that can be used, as providers: a copy of the list a [`sync`] was given, and the
/// provider records built for it. A record lives as long as the process (the catalog's
/// `DirectProvider` holds `&'static str`); one is made once for each name and address seen, so
/// editing doesn't grow it without end.
static LIVE: RwLock<Vec<&'static DirectProvider>> = RwLock::new(Vec::new());
static MADE: Mutex<Vec<&'static DirectProvider>> = Mutex::new(Vec::new());

fn provider_for(endpoint: &CustomEndpoint) -> Option<&'static DirectProvider> {
    if !is_custom_id(&endpoint.id)
        || endpoint
            .id
            .contains(|c: char| !c.is_ascii_alphanumeric() && c != '-')
    {
        return None;
    }
    let base = normalize(&endpoint.base_url).ok()?;
    let name = match clean_name(&endpoint.name) {
        n if n.is_empty() => default_name(&base),
        n => n,
    };
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = made
        .iter()
        .find(|p| p.id == endpoint.id && p.name == name && p.base_url == base)
    {
        return Some(found);
    }
    let provider: &'static DirectProvider = Box::leak(Box::new(DirectProvider {
        id: endpoint.id.clone().leak(),
        name: name.leak(),
        base_url: base.leak(),
        wire: Wire::OpenAiChat,
        env_key: None,
        local: false,
    }));
    made.push(provider);
    Some(provider)
}

/// Make `endpoints` the custom providers `catalog::direct_provider` finds. An entry whose id or
/// address can't be used is left out.
pub fn sync(endpoints: &[CustomEndpoint]) {
    let live: Vec<&'static DirectProvider> = endpoints.iter().filter_map(provider_for).collect();
    *LIVE.write().unwrap_or_else(|e| e.into_inner()) = live;
}

/// The custom provider `id`, if the last [`sync`] had it.
pub fn provider(id: &str) -> Option<&'static DirectProvider> {
    if !is_custom_id(id) {
        return None;
    }
    LIVE.read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|p| p.id == id)
        .copied()
}

/// All the custom providers, in the order the user added them.
pub fn providers() -> Vec<&'static DirectProvider> {
    LIVE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_made_whole() {
        for (typed, base) in [
            ("192.168.1.20:11434", "http://192.168.1.20:11434/v1"),
            ("localhost:8000", "http://localhost:8000/v1"),
            ("http://localhost:8000/v1/", "http://localhost:8000/v1"),
            ("llm.example.com", "https://llm.example.com/v1"),
            ("https://llm.example.com/v1", "https://llm.example.com/v1"),
            (
                "https://llm.example.com/api/openai/v1/chat/completions",
                "https://llm.example.com/api/openai/v1",
            ),
            (
                "https://llm.example.com/v1/models?x=1#top",
                "https://llm.example.com/v1",
            ),
            ("https://llm.example.com", "https://llm.example.com/v1"),
            ("http://gpu-box:8080", "http://gpu-box:8080/v1"),
            ("http://gpu.local:8080/v1", "http://gpu.local:8080/v1"),
            ("http://[::1]:8080/v1", "http://[::1]:8080/v1"),
            ("http://100.101.1.2:8000/v1", "http://100.101.1.2:8000/v1"),
            ("  http://10.0.0.5/v1  ", "http://10.0.0.5/v1"),
        ] {
            assert_eq!(normalize(typed).as_deref(), Ok(base), "{typed}");
        }
    }

    #[test]
    fn plain_http_is_for_the_users_own_network_only() {
        for typed in [
            "http://llm.example.com/v1",
            "http://8.8.8.8/v1",
            "http://172.32.0.1/v1",
            "http://100.128.0.1/v1",
            "http://169.253.1.1/v1",
            // A system may read these as other numbers than they are.
            "http://010.8.8.8/v1",
            "http://0x08080808/v1",
            "http://134744072/v1",
            "http://[2001:db8::1]/v1",
            "http://localhost.example.com/v1",
        ] {
            let said = normalize(typed).expect_err(typed);
            assert!(said.contains("https://"), "{typed}: {said}");
        }
        // The same hosts are fine over https.
        for typed in [
            "https://llm.example.com/v1",
            "https://8.8.8.8/v1",
            "https://[2001:db8::1]/v1",
        ] {
            assert!(normalize(typed).is_ok(), "{typed}");
        }
    }

    #[test]
    fn what_cant_be_an_address_says_why() {
        for (typed, word) in [
            ("", "Type"),
            ("   ", "Type"),
            ("my server", "spaces"),
            ("ftp://example.com", "starts with https"),
            ("https://user:pw@example.com/v1", "password"),
            ("https://user@example.com/v1", "password"),
            ("https://", "address"),
        ] {
            let said = normalize(typed).expect_err(typed);
            assert!(said.contains(word), "{typed}: {said}");
        }
    }

    #[test]
    fn the_users_own_network() {
        for host in [
            "localhost",
            "app.localhost",
            "127.0.0.1",
            "127.9.9.9",
            "[::1]",
            "::1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "[fd7a:115c:a1e0::1]",
            "[fe80::1]",
            "[::ffff:192.168.1.5]",
            "nas",
            "gpu.local",
            "box.lan",
            "x.home.arpa",
            "svc.internal",
            "mac.tail1234.ts.net",
        ] {
            assert!(is_private_host(host), "{host}");
        }
        for host in [
            "",
            "8.8.8.8",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "[2001:db8::1]",
            "[::ffff:8.8.8.8]",
            "example.com",
            "localhost.example.com",
            "api.openai.com",
        ] {
            assert!(!is_private_host(host), "{host}");
        }
    }

    #[test]
    fn this_computer_is_told_from_the_network() {
        for base in [
            "http://localhost:8000/v1",
            "http://127.0.0.1:8000/v1",
            "http://[::1]:8000/v1",
            "http://app.localhost/v1",
        ] {
            assert!(is_loopback(base), "{base}");
        }
        for base in [
            "http://192.168.1.20:8000/v1",
            "https://llm.example.com/v1",
            "http://nas/v1",
            "not an address",
        ] {
            assert!(!is_loopback(base), "{base}");
        }
    }

    #[test]
    fn a_key_goes_where_it_was_given() {
        assert_eq!(
            origin("https://llm.example.com/v1"),
            origin("https://llm.example.com:443/other")
        );
        assert_ne!(
            origin("https://llm.example.com/v1"),
            origin("https://llm.example.org/v1")
        );
        assert_ne!(
            origin("http://10.0.0.5:8000/v1"),
            origin("http://10.0.0.5:8001/v1")
        );
        assert_ne!(
            origin("https://llm.example.com/v1"),
            origin("http://llm.example.com/v1")
        );
    }

    /// The key's account carries the place: an address changed in the settings file finds no key.
    #[test]
    fn a_saved_key_is_found_only_for_the_place_it_was_saved_for() {
        let here = key_account("custom-1", "https://llm.example.com/v1");
        assert_eq!(
            here,
            key_account("custom-1", "https://llm.example.com:443/other")
        );
        for elsewhere in [
            key_account("custom-1", "https://llm.example.org/v1"),
            key_account("custom-1", "http://llm.example.com/v1"),
            key_account("custom-1", "https://llm.example.com:8443/v1"),
            key_account("custom-2", "https://llm.example.com/v1"),
        ] {
            assert_ne!(here, elsewhere);
        }
        // A built-in provider's key stays under its id.
        assert_eq!(
            crate::catalog::direct_provider("openai")
                .unwrap()
                .key_account(),
            "openai"
        );
    }

    #[test]
    fn names_and_models_are_cleaned() {
        assert_eq!(
            default_name("http://10.0.0.5:11434/v1"),
            "Ollama at 10.0.0.5"
        );
        assert_eq!(
            default_name("http://10.0.0.5:1234/v1"),
            "LM Studio at 10.0.0.5"
        );
        assert_eq!(
            default_name("https://llm.example.com/v1"),
            "llm.example.com"
        );
        assert_eq!(clean_name("  My \n  gateway "), "My gateway");
        assert_eq!(clean_name(&"x".repeat(100)).chars().count(), MAX_NAME);
        assert_eq!(
            parse_models("a/b, c:1\nd  c:1,,"),
            vec!["a/b".to_string(), "c:1".into(), "d".into()]
        );
    }

    #[test]
    fn a_synced_endpoint_is_a_provider() {
        let id = format!("{PREFIX}test{}", std::process::id());
        let bad = format!("{PREFIX}bad{}", std::process::id());
        let endpoints = vec![
            CustomEndpoint {
                id: id.clone(),
                name: "  Work gateway ".into(),
                base_url: "https://llm.example.com".into(),
                models: vec![],
            },
            CustomEndpoint {
                id: bad.clone(),
                name: "Bad".into(),
                base_url: "http://llm.example.com/v1".into(),
                models: vec![],
            },
            CustomEndpoint {
                id: "openai".into(),
                name: "Not custom".into(),
                base_url: "https://llm.example.com/v1".into(),
                models: vec![],
            },
        ];
        sync(&endpoints);
        let p = provider(&id).expect("synced");
        assert_eq!(
            (p.name, p.base_url, p.local, p.wire, p.env_key),
            (
                "Work gateway",
                "https://llm.example.com/v1",
                false,
                Wire::OpenAiChat,
                None
            )
        );
        assert!(provider(&bad).is_none(), "an unusable address is left out");
        assert!(provider("openai").is_none(), "a built-in id isn't custom");
        assert_eq!(
            crate::catalog::direct_provider(&id).map(|p| p.name),
            Some("Work gateway")
        );
        assert_eq!(crate::catalog::provider_display_name(&id), "Work gateway");
        // The same entry again is the same record; a new name is a new one.
        sync(&endpoints);
        assert!(std::ptr::eq(provider(&id).unwrap(), p));
        let mut renamed = endpoints.clone();
        renamed[0].name = "Other".into();
        sync(&renamed);
        assert_eq!(provider(&id).unwrap().name, "Other");
        sync(&[]);
        assert!(provider(&id).is_none());
    }
}
