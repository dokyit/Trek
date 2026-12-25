//! "Start free" on OpenCode: which of its models cost nothing, and which one to start with.
//! OpenCode's free models answer without an account, in OpenCode itself and nowhere else
//! (<https://opencode.ai/docs/zen/>), so they always run through the OpenCode agent, never
//! through Trek's own.
//!
//! What's free is OpenCode's word, asked of the one on this computer ([`free_models`]): OpenCode 1
//! lists each model's prices, and OpenCode 2 leaves its free models out of the list when it's told
//! to hide them. Only those it also names as free count ([`picked_free`]), so a list cut short
//! can't pass a paid model off as one, and a thread's model says by itself that it was free. When
//! there are none, that's said, and no paid one stands in.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;
use trek_core::UsageCost;
use trek_core::catalog::ModelInfo;

pub use crate::opencode::own_model;

/// How long OpenCode may take to list its models: it fetches the list first.
const LIST_LIMIT: Duration = Duration::from_secs(45);

/// The provider these models are under. Not `opencode-go`, which is a paid plan.
const PROVIDER: &str = "opencode/";

/// Tells OpenCode 2 to leave its free models out.
const HIDE_FREE: &str = "OPENCODE_DISABLE_FREE_MODELS";

/// What OpenCode's privacy notes say becomes of what's sent to a free model
/// (<https://opencode.ai/docs/zen/#privacy>, read on 2026-12-24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Data {
    /// Its provider keeps nothing and doesn't train on it.
    NotKept,
    /// Not trained on, and kept for 30 days.
    KeptAMonth,
    /// For trying out only, and logged: nothing personal or confidential.
    Trial,
    /// It may be used to improve the model.
    MayTrain,
    /// A model whose terms nobody has read for Trek yet.
    Unknown,
}

impl Data {
    /// In a few words, for beside a model's name.
    pub fn words(self) -> &'static str {
        match self {
            Data::NotKept => "not kept or trained on",
            Data::KeptAMonth => "not trained on, kept for 30 days",
            Data::Trial => "for trials only: send nothing private",
            Data::MayTrain => "may be used to improve the model",
            Data::Unknown => "Trek doesn't know what its provider keeps",
        }
    }
}

/// The free models whose data terms were read in OpenCode's privacy notes, by the id after
/// `opencode/`. A new one goes here once its terms have been read: until then it says that Trek
/// doesn't know them.
const KNOWN: &[(&str, &str, Data)] = &[
    (
        "deepseek-v4.1-flash-free",
        "DeepSeek V4.1 Flash Free",
        Data::NotKept,
    ),
    ("hy4-flash-free", "Hy4 flash Free", Data::NotKept),
    (
        "muse-ember-1.1-free",
        "Muse Ember 1.1 Free",
        Data::KeptAMonth,
    ),
    (
        "nemotron-3.5-lightning-free",
        "Nemotron 3.5 Lightning Free",
        Data::Trial,
    ),
    (
        "nemotron-3.5-super-vl-free",
        "Nemotron 3.5 Super VL Free",
        Data::Trial,
    ),
    ("big-pickle", "Big Pickle", Data::MayTrain),
    (
        "mimo-v2.6-flash-free",
        "MiMo-V2.6-Flash Free",
        Data::MayTrain,
    ),
    ("iceman-free", "Iceman Free", Data::MayTrain),
    ("tidepool-alpha-free", "Tidepool Alpha Free", Data::MayTrain),
    ("flint-v1.1-free", "Flint 1.1 Free", Data::MayTrain),
];

/// The models Trek picks for someone, best first, by the exact id: they did small coding tasks
/// reliably, tool calls included, and what's sent to them is neither kept nor trained on (`KNOWN`).
/// The next model of the same family isn't one of them until its own terms have been read.
/// Anything else is the person's own choice.
const PICKS: &[&str] = &["deepseek-v4.1-flash-free", "hy4-flash-free"];

/// A model OpenCode offers for nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeModel {
    /// As OpenCode and Trek name it: `opencode/deepseek-v4.1-flash-free`.
    pub id: String,
    pub name: String,
    pub data: Data,
}

impl FreeModel {
    pub fn of(id: &str) -> FreeModel {
        let short = id.strip_prefix(PROVIDER).unwrap_or(id);
        let known = KNOWN.iter().find(|(k, _, _)| *k == short);
        FreeModel {
            id: id.to_string(),
            name: known.map_or_else(|| title(short), |(_, name, _)| name.to_string()),
            data: known.map_or(Data::Unknown, |(_, _, data)| *data),
        }
    }
}

/// An id Trek has no name for, as a name: `new-model-free` → `New Model Free`.
fn title(id: &str) -> String {
    let words = id.split('-').filter(|w| !w.is_empty()).map(|w| {
        let mut letters = w.chars();
        letters
            .next()
            .map(|c| c.to_uppercase().chain(letters).collect::<String>())
            .unwrap_or_default()
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Whether `model` was one of OpenCode's free ones when it was picked: they're all named so but
/// one. For what to say and do when it doesn't answer; what's free now is [`free_models`]'.
pub fn picked_free(model: &str) -> bool {
    model
        .strip_prefix(PROVIDER)
        .is_some_and(|m| m == "big-pickle" || m.ends_with("-free"))
}

/// Whether a failed turn's `error` is OpenCode's limit on its free models. They were seen to share
/// it (2026-12-24): when it's reached on one, another doesn't answer either.
pub fn limit_reached(error: &str) -> bool {
    error.to_lowercase().contains("free usage limit")
}

/// The model to start someone on: the best of `PICKS` that's in `free`. `None` when none of them
/// is there: the person picks, or starts another way.
pub fn pick(free: &[FreeModel]) -> Option<&FreeModel> {
    PICKS.iter().find_map(|pick| {
        free.iter()
            .find(|m| m.id.strip_prefix(PROVIDER) == Some(*pick))
    })
}

/// The model OpenCode runs on when nobody named one: the first of `chosen` (what the user chose in
/// Trek, then what their own OpenCode config starts on, `own_model`) that's among those
/// `offered`, else one Trek picks (`pick`). `None` when there's none of them: the user chooses. It's
/// never simply the first OpenCode lists, which may be a paid model, or a free one whose terms
/// nobody has read. With nothing `offered` the list isn't known yet: a choice stands, and nothing
/// is picked.
pub fn start_on(chosen: &[Option<&str>], offered: &[ModelInfo]) -> Option<String> {
    let there = |id: &&str| offered.is_empty() || offered.iter().any(|m| m.id == **id);
    if let Some(id) = chosen.iter().copied().flatten().find(there) {
        return Some(id.to_string());
    }
    let free: Vec<FreeModel> = (offered.iter())
        .filter(|m| picked_free(&m.id))
        .map(|m| FreeModel::of(&m.id))
        .collect();
    pick(&free).map(|m| m.id.clone())
}

/// Whether a turn's `error` is that nobody named a model and there's none to start on
/// (`start_on`): the user chooses one.
pub fn nothing_to_start_on(error: &str) -> bool {
    error.contains("none of the models Trek starts on by itself")
}

/// What OpenCode says using `model` cost, as far as its word can be taken: it says 0 for a model
/// it has no price for too, so 0 only counts for one it
/// names as free (`picked_free`).
pub fn said_cost(model: Option<&str>, usd: Option<f64>) -> Option<UsageCost> {
    let free = model.is_some_and(picked_free);
    usd.filter(|usd| *usd > 0.0 || (free && *usd == 0.0))
        .map(UsageCost::reported)
}

/// The models the OpenCode at `bin` offers for nothing on this computer now, as it says itself.
/// Empty when it says there are none; what goes wrong is in words for the panel.
pub async fn free_models(bin: &Path) -> Result<Vec<FreeModel>, String> {
    let stamp = crate::acp::stamp(bin);
    let free = if crate::opencode::is_1x(bin, stamp).await {
        // Without a refresh it lists what it shipped with, models since retired among them.
        let args = ["models", "opencode", "--refresh", "--verbose"];
        priced_at_nothing(&list(bin, &args, false).await?)
    } else {
        // `--standalone`: a server of its own for the question, and none left running after it.
        let args = ["models", "--standalone"];
        let (all, paid) = tokio::join!(list(bin, &args, false), list(bin, &args, true));
        hidden_when_asked(&all?, &paid?)
    };
    Ok(named_free(free))
}

/// Those of `ids` that OpenCode names as free ones too.
fn named_free(ids: Vec<String>) -> Vec<FreeModel> {
    let free = ids.iter().filter(|id| picked_free(id));
    free.map(|id| FreeModel::of(id)).collect()
}

/// What the OpenCode at `bin` prints for `args`, its free models left out if `hide`.
async fn list(bin: &Path, args: &[&str], hide: bool) -> Result<String, String> {
    let db = crate::opencode::db_env(bin, crate::acp::stamp(bin)).await;
    let mut command = trek_core::procs::async_command(bin);
    command
        .args(args)
        .envs(db.env.iter().cloned())
        .env("PATH", trek_core::detect::login_path())
        // A project's own config has no say in what someone starts on.
        .current_dir(trek_core::paths::home())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    if hide {
        command.env(HIDE_FREE, "1");
    }
    let out = tokio::time::timeout(LIST_LIMIT, command.output())
        .await
        .map_err(|_| "OpenCode took too long to list its models.".to_string())?
        .map_err(|e| format!("OpenCode didn't start: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        let last = said.lines().rev().find(|l| !l.trim().is_empty());
        return Err(match last {
            Some(line) => format!("OpenCode couldn't list its models: {}", line.trim()),
            None => "OpenCode couldn't list its models.".to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The ids in `list`, one to a line, that are OpenCode's own.
fn ids(list: &str) -> impl Iterator<Item = &str> {
    list.lines()
        .map(str::trim)
        .filter(|l| l.starts_with(PROVIDER) && !l.contains(char::is_whitespace))
}

/// OpenCode 1's list with each model's details after its id: those that cost nothing whatever
/// they're used for, and that it still offers. One without prices isn't taken for free.
fn priced_at_nothing(list: &str) -> Vec<String> {
    let mut free = vec![];
    let mut rest = list;
    while let Some(at) = rest.find(PROVIDER) {
        let line_start = at == 0 || rest[..at].ends_with('\n');
        let entry = &rest[at..];
        let (id, after) = entry.split_once('\n').unwrap_or((entry, ""));
        rest = after;
        if !line_start {
            continue;
        }
        let mut read = serde_json::Deserializer::from_str(after).into_iter::<Value>();
        let Some(Ok(model)) = read.next() else {
            continue;
        };
        rest = &after[read.byte_offset()..];
        let offered = model["status"].as_str().is_none_or(|s| s != "deprecated");
        if offered && costs_nothing(&model["cost"]) {
            free.push(id.trim().to_string());
        }
    }
    free
}

/// Every price in `cost` is 0, and there's one for what goes in and one for what comes out.
fn costs_nothing(cost: &Value) -> bool {
    fn all_zero(v: &Value) -> bool {
        match v {
            Value::Number(n) => n.as_f64() == Some(0.0),
            Value::Object(o) => o.values().all(all_zero),
            Value::Array(a) => a.iter().all(all_zero),
            _ => true,
        }
    }
    cost["input"].is_number() && cost["output"].is_number() && all_zero(cost)
}

/// OpenCode 2's free models: those in `all` that go when it's told to hide them (`paid`).
fn hidden_when_asked(all: &str, paid: &str) -> Vec<String> {
    let paid: BTreeSet<&str> = ids(paid).collect();
    ids(all)
        .filter(|id| !paid.contains(id))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn models(ids: &[&str]) -> Vec<FreeModel> {
        ids.iter().map(|id| FreeModel::of(id)).collect()
    }

    /// `opencode models opencode --refresh --verbose` as 1.19.6 prints it, with a paid model as an
    /// account has them.
    #[test]
    fn opencode_1_says_whats_free_by_its_prices() {
        let entry = |id: &str, cost: &str, status: &str| {
            format!(
                "opencode/{id}\n{{\n  \"id\": \"{id}\",\n  \"providerID\": \"opencode\",\n  \
                 \"api\": {{ \"url\": \"https://opencode.ai/inference/openai/v1\" }},\n  \
                 \"status\": \"{status}\",\n  \"cost\": {cost}\n}}\n"
            )
        };
        let zero = r#"{ "input": 0, "output": 0, "cache": { "read": 0, "write": 0 } }"#;
        let list = [
            "\u{1b}[92m\u{1b}[1mModels cache refreshed\u{1b}[0m\n".to_string(),
            entry("big-pickle", zero, "active"),
            entry("gpt-5", r#"{ "input": 1.25, "output": 10 }"#, "active"),
            entry("old-free", zero, "deprecated"),
            // Free to read, paid to cache: not free. No prices at all: not known to be.
            entry(
                "half-free",
                r#"{ "input": 0, "output": 0, "cache": { "read": 0.1 } }"#,
                "active",
            ),
            entry("unpriced-free", "{}", "active"),
            entry("deepseek-v4.1-flash-free", zero, "active"),
        ]
        .concat();
        assert_eq!(
            priced_at_nothing(&list),
            ["opencode/big-pickle", "opencode/deepseek-v4.1-flash-free"]
        );
        assert!(priced_at_nothing("").is_empty());
        assert!(priced_at_nothing("opencode/big-pickle\n").is_empty());
    }

    /// `opencode models --standalone` as 2.6.7 prints it, with and without its free models.
    #[test]
    fn opencode_2_says_whats_free_by_hiding_it() {
        let all = "ollama/qwen3:1.7b\nopencode/big-pickle\nopencode/gpt-5\n\
                   opencode/hy4-flash-free\nopencode-go/glm-5\n";
        let paid = "ollama/qwen3:1.7b\nopencode/gpt-5\nopencode-go/glm-5\n";
        assert_eq!(
            hidden_when_asked(all, paid),
            ["opencode/big-pickle", "opencode/hy4-flash-free"]
        );
        // An OpenCode that doesn't know the setting hides nothing, so nothing counts as free.
        assert!(hidden_when_asked(all, all).is_empty());
        // One whose second list was cut short: a paid model still isn't one.
        let short = named_free(hidden_when_asked(all, ""));
        assert_eq!(
            short.iter().map(|m| &m.id[..]).collect::<Vec<_>>(),
            ["opencode/big-pickle", "opencode/hy4-flash-free"]
        );
    }

    #[test]
    fn a_model_is_picked_only_when_its_own_terms_were_read() {
        let id = |free: &[&str]| pick(&models(free)).map(|m| m.id.clone());
        assert_eq!(
            id(&[
                "opencode/big-pickle",
                "opencode/hy4-flash-free",
                "opencode/deepseek-v4.1-flash-free"
            ])
            .as_deref(),
            Some("opencode/deepseek-v4.1-flash-free")
        );
        // A new model of a picked one's family, or a longer name, isn't picked in its place.
        assert_eq!(
            id(&["opencode/deepseek-v5-free", "opencode/hy4-flash-free"]).as_deref(),
            Some("opencode/hy4-flash-free")
        );
        assert_eq!(
            id(&[
                "opencode/deepseek-v5-free",
                "opencode/deepseek-v4.1-flash-free-2-free",
                "opencode/hy5-flash-free"
            ]),
            None
        );
        assert_eq!(
            id(&["opencode/big-pickle", "opencode/hy4-flash-free"]).as_deref(),
            Some("opencode/hy4-flash-free")
        );
        // One whose terms were read and that keeps what's sent is the person's choice; a paid one
        // is never Trek's.
        assert_eq!(
            id(&["opencode/big-pickle", "opencode/muse-ember-1.1-free"]),
            None
        );
        assert_eq!(
            id(&["opencode/deepseek-v4.1-flash", "opencode/gpt-5"]),
            None
        );
        assert_eq!(id(&[]), None);
        for pick in PICKS {
            assert_eq!(FreeModel::of(pick).data, Data::NotKept, "{pick}");
        }
    }

    #[test]
    fn a_model_nobody_named_is_a_choice_or_a_checked_free_one() {
        let offered = |ids: &[&str]| -> Vec<ModelInfo> {
            ids.iter()
                .map(|id| ModelInfo::new(id, id, 0, &[]))
                .collect()
        };
        let all = offered(&[
            "opencode/gpt-5",
            "opencode/big-pickle",
            "opencode/deepseek-v5-free",
            "opencode/hy4-flash-free",
            "anthropic/claude-opus-5-6",
        ]);
        let (trek, own) = (Some("opencode/gpt-5"), Some("anthropic/claude-opus-5-6"));
        // The user's choice in Trek, then their OpenCode config's, then a checked free one.
        assert_eq!(start_on(&[trek, own], &all).as_deref(), trek);
        assert_eq!(start_on(&[None, own], &all).as_deref(), own);
        let checked = Some("opencode/hy4-flash-free");
        assert_eq!(start_on(&[None, None], &all).as_deref(), checked);
        // One that isn't offered any more leaves it to the next.
        let gone = Some("opencode/gone");
        assert_eq!(start_on(&[gone, own], &all).as_deref(), own);
        assert_eq!(start_on(&[gone, gone], &all).as_deref(), checked);
        // None of them there: never the first listed, a paid one or one nobody has read about.
        let paid = offered(&["opencode/gpt-5", "opencode/big-pickle"]);
        assert_eq!(start_on(&[None, gone], &paid), None);
        let unread = offered(&["opencode/deepseek-v5-free", "opencode/muse-ember-1.1-free"]);
        assert_eq!(start_on(&[None, None], &unread), None);
        // The list isn't known yet: a choice stands, and nothing is picked.
        assert_eq!(start_on(&[None, own], &[]).as_deref(), own);
        assert_eq!(start_on(&[None, None], &[]), None);
    }

    #[test]
    fn a_model_says_what_becomes_of_whats_sent() {
        let of = |id: &str| FreeModel::of(id);
        assert_eq!(of("opencode/deepseek-v4.1-flash-free").data, Data::NotKept);
        assert_eq!(of("opencode/muse-ember-1.1-free").data, Data::KeptAMonth);
        assert_eq!(of("opencode/iceman-free").data, Data::MayTrain);
        // One nobody has read about says so, whatever its family's terms are.
        let new = of("opencode/deepseek-v5-free");
        assert_eq!(new.name, "Deepseek V5 Free");
        assert_eq!(new.data, Data::Unknown);
        assert_eq!(
            new.data.words(),
            "Trek doesn't know what its provider keeps"
        );
        assert!(picked_free("opencode/big-pickle") && picked_free("opencode/hy4-flash-free"));
        assert!(!picked_free("opencode/gpt-5") && !picked_free("openrouter/x-free"));
    }

    #[test]
    fn nothing_is_free_only_for_a_free_model_opencode_says_cost_nothing() {
        let cost = |model, usd| said_cost(model, usd).map(|c| (c.usd, c.reported));
        let free = Some("opencode/deepseek-v4.1-flash-free");
        assert_eq!(cost(free, Some(0.0)), Some((0.0, true)));
        assert_eq!(cost(free, None), None);
        // OpenCode says 0 for what it has no price for.
        assert_eq!(cost(Some("opencode/gpt-5"), Some(0.0)), None);
        assert_eq!(cost(Some("ollama/x-free"), Some(0.0)), None);
        assert_eq!(cost(None, Some(0.0)), None);
        assert_eq!(cost(Some("opencode/gpt-5"), Some(0.2)), Some((0.2, true)));
        assert_eq!(cost(free, Some(-1.0)), None);
    }
}
