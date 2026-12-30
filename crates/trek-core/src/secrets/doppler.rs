//! Doppler (`doppler://<project>/<config>/<NAME>`), through its `doppler` CLI.
//!
//! Trek takes a **service token** (`dp.st.…`: read-only, one config of one project), one for each
//! config agents may use, or a **service account's** (`dp.sa.…`: what that account was given). A
//! person's own CLI token (`dp.pt.…`, `dp.ct.…`) reaches every project they can, so it's refused.
//! The tokens are one Keychain item, each under the config it's for.
//!
//! Trek never runs `doppler login` (its token goes where an agent's shell can read it), `run` or
//! `secrets download` (both leave a copy of every secret on disk).

use super::providers::{Alone, FETCH_TIMEOUT, STATUS_TIMEOUT, held, program, value_of};
use super::{Provider, Reference};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};
use trek_i18n::{Said, said};
use zeroize::Zeroizing;

/// The Keychain's name for the tokens.
pub const ACCOUNT: &str = "provider-token:doppler";
/// What a service account's token is kept under: any config it was given.
const ANY: &str = "*";
/// The most configs Trek keeps tokens for (one Keychain item holds them all).
const MOST: usize = 16;
const API: &str = "https://api.doppler.com";

/// Each token, by `<project>/<config>` (or [`ANY`]).
type Tokens = BTreeMap<String, Zeroizing<String>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doppler {
    NotInstalled,
    NoToken,
    TokenLocked,
    /// Each token's config (`backend/dev`), or "a service account", and whether Doppler took it.
    Tokens(Vec<(Said, Result<(), Said>)>),
}

fn parse(kept: &str) -> Tokens {
    serde_json::from_str::<BTreeMap<String, String>>(kept)
        .unwrap_or_default()
        .into_iter()
        .map(|(k, v)| (k, Zeroizing::new(v)))
        .collect()
}

fn write(tokens: &Tokens) -> Result<(), Said> {
    if tokens.is_empty() {
        let _ = crate::keychain::delete(ACCOUNT);
        return Ok(());
    }
    let plain: BTreeMap<&str, &str> = tokens
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let kept = Zeroizing::new(serde_json::to_string(&plain).map_err(|e| e.to_string())?);
    crate::keychain::write(ACCOUNT, &kept).map_err(|e| Said::of(&*e))
}

fn run(
    doppler: &Path,
    token: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Zeroizing<String>, Said> {
    super::remember_value("DOPPLER_TOKEN", token);
    let alone = Alone::new("doppler")?;
    let mut args = args.to_vec();
    // Said outright, though nothing in its folder could say otherwise: where the token goes.
    args.extend(["--api-host", API, "--no-check-version"]);
    alone
        .run(
            doppler,
            "DOPPLER_",
            &args,
            &[
                ("DOPPLER_TOKEN", token),
                ("DOPPLER_CONFIG_DIR", &alone.home().to_string_lossy()),
            ],
            timeout,
        )
        .map_err(|e| {
            let its = e.trim_start_matches("Doppler Error: ");
            // With `--json` the error is JSON too.
            let json = serde_json::from_str::<serde_json::Value>(its).ok();
            match json.as_ref().and_then(|v| v["error"].as_str()) {
                Some(error) => error.into(),
                None if its.len() < e.len() => its.into(),
                None => e,
            }
        })
}

/// How a token's config is named to the user.
pub fn shown(config: &str) -> Said {
    if config == ANY {
        said!("managers-service-account")
    } else {
        config.into()
    }
}

/// Where it stands. Blocking (runs `doppler` once for each token).
pub fn status() -> Doppler {
    let Some(doppler) = program(Provider::Doppler) else {
        return Doppler::NotInstalled;
    };
    let tokens = match crate::keychain::read(ACCOUNT) {
        crate::keychain::Lookup::Found(t) => parse(&Zeroizing::new(t)),
        crate::keychain::Lookup::Locked => return Doppler::TokenLocked,
        crate::keychain::Lookup::Missing => return Doppler::NoToken,
    };
    if tokens.is_empty() {
        return Doppler::NoToken;
    }
    let checked = std::thread::scope(|s| {
        let runs: Vec<_> = tokens
            .iter()
            .map(|(config, token)| {
                let doppler = &doppler;
                let check = s.spawn(move || {
                    run(doppler, token, &["me", "--json"], STATUS_TIMEOUT).map(|_| ())
                });
                (config, check)
            })
            .collect();
        runs.into_iter()
            .map(|(config, check)| {
                let said = check
                    .join()
                    .unwrap_or_else(|_| Err(said!("managers-err-unchecked")));
                (shown(config), said)
            })
            .collect()
    });
    Doppler::Tokens(checked)
}

/// Keep a service token, after Doppler takes it, under the project and config it's for: which
/// Doppler tells. Returns them.
pub fn save(token: &str) -> Result<Said, Said> {
    let token = token.trim();
    let plain = token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    match token {
        "" => return Err(said!("managers-err-doppler-token")),
        t if t.starts_with("dp.pt.") || t.starts_with("dp.ct.") => {
            return Err(said!("managers-err-doppler-own"));
        }
        t if !plain || !(t.starts_with("dp.st.") || t.starts_with("dp.sa.")) => {
            return Err(said!("managers-err-doppler-other"));
        }
        _ => {}
    }
    let doppler =
        program(Provider::Doppler).ok_or_else(|| said!("managers-err-no-cli", name = "Doppler"))?;
    let refused = |e: Said| said!("managers-err-not-taken", name = "Doppler", why = e);
    run(&doppler, token, &["me", "--json"], STATUS_TIMEOUT).map_err(refused)?;
    let config = if token.starts_with("dp.sa.") {
        ANY.to_string()
    } else {
        let out = run(
            &doppler,
            token,
            &[
                "secrets",
                "get",
                "DOPPLER_PROJECT",
                "DOPPLER_CONFIG",
                "--json",
            ],
            STATUS_TIMEOUT,
        )
        .map_err(refused)?;
        config_of(&out).ok_or_else(|| said!("managers-err-doppler-unclear"))?
    };
    let mut tokens = match crate::keychain::read(ACCOUNT) {
        crate::keychain::Lookup::Found(t) => parse(&Zeroizing::new(t)),
        // Another build's: the user pasted a token to use now, so they start again here.
        _ => Tokens::new(),
    };
    if tokens.len() >= MOST && !tokens.contains_key(&config) {
        return Err(said!("managers-err-doppler-most", most = MOST));
    }
    tokens.insert(config.clone(), Zeroizing::new(token.to_string()));
    write(&tokens)?;
    forget_names();
    Ok(shown(&config))
}

/// `project/config`, from what Doppler says of the two names it puts in every config.
fn config_of(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let one = |name: &str| v[name]["computed"].as_str();
    let config = format!("{}/{}", one("DOPPLER_PROJECT")?, one("DOPPLER_CONFIG")?);
    // As a reference would have it, or no reference could reach it.
    Reference::parse(&format!("doppler://{config}/NAME")).ok()?;
    Some(config)
}

/// Forget every token, or only the one shown as `config`. Whether any is left.
pub fn forget(config: Option<&str>) -> bool {
    forget_names();
    let Some(config) = config else {
        let _ = crate::keychain::delete(ACCOUNT);
        return false;
    };
    let mut tokens = match crate::keychain::read(ACCOUNT) {
        crate::keychain::Lookup::Found(t) => parse(&Zeroizing::new(t)),
        crate::keychain::Lookup::Locked => return true,
        crate::keychain::Lookup::Missing => return false,
    };
    tokens.retain(|k, _| shown(k) != config);
    if tokens.is_empty() {
        let _ = crate::keychain::delete(ACCOUNT);
        return false;
    }
    let _ = write(&tokens);
    true
}

fn token_for<'a>(tokens: &'a Tokens, project: &str, config: &str) -> Option<&'a str> {
    tokens
        .get(&format!("{project}/{config}"))
        .or_else(|| tokens.get(ANY))
        .map(|t| t.as_str())
}

/// How long a list of names is used again.
const NAMES_FRESH: Duration = Duration::from_secs(300);
static NAMES: std::sync::Mutex<Option<(String, Instant, Vec<String>)>> =
    std::sync::Mutex::new(None);

fn forget_names() {
    NAMES.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// The references of every config Trek has a service token for: names alone, which Doppler sends
/// without their values. Blocking (runs `doppler`).
pub fn names() -> Result<Vec<String>, String> {
    let kept = held(ACCOUNT, Provider::Doppler)?;
    let of = super::fingerprint(&[&kept]);
    if let Some((had, at, names)) = &*NAMES.lock().unwrap_or_else(|e| e.into_inner())
        && *had == of
        && at.elapsed() < NAMES_FRESH
    {
        return Ok(names.clone());
    }
    let doppler = program(Provider::Doppler).ok_or("Doppler's CLI isn't installed.")?;
    let tokens = parse(&kept);
    let mut out = vec![];
    for (config, token) in tokens.iter().filter(|(c, _)| c.as_str() != ANY) {
        let Some((project, name)) = config.split_once('/') else {
            continue;
        };
        let args = [
            "secrets",
            "--only-names",
            "--json",
            "-p",
            project,
            "-c",
            name,
        ];
        let said = run(&doppler, token, &args, STATUS_TIMEOUT)?;
        let names: BTreeMap<String, serde::de::IgnoredAny> =
            serde_json::from_str(&said).map_err(|_| "Doppler's answer wasn't JSON.".to_string())?;
        out.extend(
            names
                .into_keys()
                // The three Doppler adds to every config say nothing secret.
                .filter(|n| {
                    !matches!(
                        n.as_str(),
                        "DOPPLER_PROJECT" | "DOPPLER_CONFIG" | "DOPPLER_ENVIRONMENT"
                    )
                })
                .map(|n| format!("doppler://{config}/{n}"))
                .filter(|r| Reference::parse(r).is_ok()),
        );
    }
    *NAMES.lock().unwrap_or_else(|e| e.into_inner()) = Some((of, Instant::now(), out.clone()));
    Ok(out)
}

/// The value `reference` names. Blocking (runs `doppler`).
pub(super) fn fetch(reference: &Reference) -> Result<Zeroizing<String>, String> {
    let (project, config, name) = reference
        .doppler_parts()
        .ok_or("That isn't a Doppler reference.")?;
    let doppler =
        program(Provider::Doppler).ok_or("Doppler's CLI isn't installed on this computer.")?;
    let tokens = parse(&held(ACCOUNT, Provider::Doppler)?);
    let token = token_for(&tokens, project, config).ok_or_else(|| {
        format!("Trek has no Doppler token for {project}/{config}. The user adds a service token for it in Settings › Passwords & Keys.")
    })?;
    run(
        &doppler,
        token,
        &[
            "secrets", "get", name, "--plain", "-p", project, "-c", config,
        ],
        FETCH_TIMEOUT,
    )
    .map(value_of)
    .map_err(|e| format!("Doppler: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_for_its_config_and_a_service_accounts_for_any() {
        let mut tokens = Tokens::new();
        tokens.insert("backend/dev".into(), Zeroizing::new("one".into()));
        assert_eq!(token_for(&tokens, "backend", "dev"), Some("one"));
        assert_eq!(token_for(&tokens, "backend", "prd"), None);
        tokens.insert(ANY.into(), Zeroizing::new("any".into()));
        assert_eq!(token_for(&tokens, "backend", "dev"), Some("one"));
        assert_eq!(token_for(&tokens, "backend", "prd"), Some("any"));
    }

    #[test]
    fn a_persons_own_token_is_refused_before_it_goes_anywhere() {
        let random = uuid::Uuid::new_v4().simple().to_string();
        for kind in ["pt", "ct"] {
            let why = save(&format!("dp.{kind}.{random}")).unwrap_err();
            assert!(why.contains("your own token"), "{why}");
            assert!(!why.contains(&random), "{why}");
        }
        for bad in [String::new(), random.clone(), format!("dp.st.{random} --x")] {
            assert!(save(&bad).is_err());
        }
    }

    #[test]
    fn doppler_says_which_config_a_token_is_for() {
        let json = r#"{"DOPPLER_CONFIG":{"computed":"dev","note":""},"DOPPLER_PROJECT":{"computed":"backend","note":""}}"#;
        assert_eq!(config_of(json).as_deref(), Some("backend/dev"));
        assert_eq!(config_of("{}"), None);
        let odd =
            r#"{"DOPPLER_CONFIG":{"computed":"-c"},"DOPPLER_PROJECT":{"computed":"backend"}}"#;
        assert_eq!(config_of(odd), None, "no reference could name it");
    }
}
