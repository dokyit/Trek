//! Built-in knowledge about agents, providers and models. Live data (Codex `model/list`,
//! ACP config options, models.dev) refines this at runtime; these are the offline defaults.

use crate::registry::AddedAgent;
use crate::types::{AgentId, Effort};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub efforts: Vec<Effort>,
    /// 0 = fastest. Used to order the Power slider.
    pub tier: u8,
    /// Service tier that means "fast" for this model (Codex), or `"settings"` for Claude's fastMode.
    #[serde(default)]
    pub fast: Option<String>,
    /// The model's context window in tokens, when its provider's model list says
    /// (`context_window` has fallbacks for the rest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<u64>,
    /// What the model can take, when its provider's model list says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caps: Option<ModelCaps>,
    /// What its maker says it's for ("For complex work and everyday tasks"), when the list it came
    /// in says so: their words, in their language, as `maker_words` cleaned them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// Its source says a newer model took its place (`older_claude_models`, `mark_older_codex`,
    /// `mark_older_anthropic`): the model menu folds it under "Older models", and nothing picks it
    /// by itself while there's a current one. False wherever the source can't tell.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub older: bool,
}

/// What a provider's model list says a model can take. Every field is `None` (or empty) when it
/// doesn't say, which isn't the same as "can't".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelCaps {
    /// Most tokens one answer may use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<bool>,
    /// The reasoning levels it takes, in the provider's words (`high`, `none`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
    /// Whether it can see images.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<bool>,
}

impl ModelInfo {
    pub fn new(id: &str, name: &str, tier: u8, efforts: &[Effort]) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            efforts: efforts.to_vec(),
            tier,
            fast: None,
            context: None,
            caps: None,
            about: None,
            older: false,
        }
    }
}

/// Whether the effort setting does anything for `model` run through `agent`, so the composer
/// offers it only then. A model that lists its levels takes them; a model on this computer
/// (Ollama, LM Studio, llama.cpp) is sent none; one its provider says doesn't reason takes none.
/// Anything else (an agent that hasn't reported its levels yet) is left to offer them.
pub fn takes_effort(agent: &AgentId, model: Option<&ModelInfo>) -> bool {
    if model.is_some_and(|m| !m.efforts.is_empty()) {
        return true;
    }
    if matches!(agent, AgentId::Direct(p) if is_local_provider(p)) {
        return false;
    }
    !model
        .and_then(|m| m.caps.as_ref())
        .is_some_and(|c| c.reasoning == Some(false))
}

/// A provider whose models run on this computer.
pub fn is_local_provider(provider: &str) -> bool {
    matches!(provider, "ollama" | "lmstudio" | "llamacpp")
}

/// The context window Trek assumes for a model whose provider didn't say, by its id (with any
/// `vendor/` prefix, as OpenRouter names models): conservative, so a Direct session starts a
/// fresh context before the provider refuses the request.
pub fn context_window(model: &str) -> u64 {
    let id = model
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    let has = |p: &str| id.contains(p);
    if has("claude") {
        // The 1M window came with 4.6; Haiku's with 5.5.
        match claude_version(model) {
            Some((_, version)) if version >= (4, 6) => 1_000_000,
            _ => 200_000,
        }
    } else if has("gpt-5") || has("gpt-6") || has("gpt-4.1") || has("o3") || has("o4") {
        400_000
    } else if has("gemini") {
        1_000_000
    } else if has("deepseek") {
        128_000
    } else if has("grok-4") {
        256_000
    } else if has("kimi") || has("qwen3") || has("glm") || has("minimax") {
        128_000
    } else if has("llama") || has("mistral") || has("gemma") {
        32_000
    } else {
        // An unknown model, a local one above all, may well have a small window.
        32_000
    }
}

/// One stop on the Power slider: a model plus an effort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerPreset {
    pub model: String,
    pub model_name: String,
    pub effort: Effort,
}

impl PowerPreset {
    pub fn label(&self) -> String {
        format!("{} · {}", self.model_name, self.effort.label())
    }
}

/// A Claude model's name from its id, as Claude Code names it once its downloaded model catalog is
/// in: `claude-opus-5-5` is "Opus 5.5", `claude-haiku-4-5-20251001` "Haiku 4.5", the older
/// `claude-3-5-sonnet-20241022` "Sonnet 3.5", and `claude-fable-5-1[1m]` "Fable 5.1 (1M context)".
/// `None` for an id that isn't a Claude model's.
pub fn claude_model_name(id: &str) -> Option<String> {
    let (base, million) = match id.strip_suffix("[1m]") {
        Some(base) => (base, true),
        None => (id, false),
    };
    let mut parts: Vec<&str> = base.strip_prefix("claude-")?.split('-').collect();
    // A release date at the end: "-20251001".
    if parts
        .last()
        .is_some_and(|p| p.len() == 8 && p.bytes().all(|b| b.is_ascii_digit()))
    {
        parts.pop();
    }
    let number = |p: &&str| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let word = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphabetic());
    // "opus-5-5" (or "opus-5"), else the older "3-5-sonnet".
    let (family, version) = match parts.as_slice() {
        [family, version @ ..] if word(family) && !version.is_empty() => (*family, version),
        [version @ .., family] if word(family) && !version.is_empty() => (*family, version),
        _ => return None,
    };
    if version.len() > 2 || !version.iter().all(number) {
        return None;
    }
    let mut name = family[..1].to_ascii_uppercase() + &family[1..];
    name.push(' ');
    name.push_str(&version.join("."));
    if million {
        name.push_str(" (1M context)");
    }
    Some(name)
}

/// A Claude model's family and version from its id, however a provider writes it:
/// `claude-opus-5-6` and `anthropic/claude-opus-5.6` are ("opus", (5, 6)), `claude-sonnet-5` is
/// ("sonnet", (5, 0)), `claude-3-5-haiku-20241022` ("haiku", (3, 5)). `None` for an id without a
/// version, or one that isn't a Claude model's.
pub fn claude_version(id: &str) -> Option<(String, (u32, u32))> {
    let id = id.to_ascii_lowercase().replace('.', "-");
    let rest = &id[id.find("claude-")? + "claude-".len()..];
    let parts: Vec<&str> = rest
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    let family = parts
        .iter()
        .find(|p| p.bytes().all(|b| b.is_ascii_alphabetic()))?;
    // A release date (`20251001`) isn't part of the version.
    let mut numbers = parts
        .iter()
        .skip_while(|p| *p == family)
        .take_while(|p| p.len() <= 2 || *p == family)
        .filter_map(|p| p.parse::<u32>().ok());
    let major = numbers.next()?;
    Some((family.to_string(), (major, numbers.next().unwrap_or(0))))
}

/// A Codex model's name as Codex gives it, with one separator: it sends "GPT-6.1-Sol" beside
/// "GPT-6.1 Terra", and Trek shows both as the latter.
pub fn codex_model_name(name: &str) -> String {
    let Some(rest) = name.strip_prefix("GPT-") else {
        return name.to_string();
    };
    let version = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    match rest[version..].strip_prefix('-') {
        Some(tail) if version > 0 && tail.starts_with(|c: char| c.is_ascii_alphabetic()) => {
            format!("GPT-{} {tail}", &rest[..version])
        }
        _ => name.to_string(),
    }
}

use Effort::*;
const CLAUDE_EFFORTS: &[Effort] = &[Low, Medium, High, XHigh, Max];
const CODEX_EFFORTS: &[Effort] = &[Low, Medium, High, XHigh, Max];

pub fn default_models(agent: &AgentId) -> Vec<ModelInfo> {
    match agent {
        AgentId::ClaudeCode => vec![
            ModelInfo::new("claude-haiku-5-5", "Haiku 5.5", 0, CLAUDE_EFFORTS),
            ModelInfo::new("claude-sonnet-5-6", "Sonnet 5.6", 1, CLAUDE_EFFORTS),
            // No fast mode for 5.6 on Anthropic's own API.
            ModelInfo::new("claude-opus-5-6", "Opus 5.6", 2, CLAUDE_EFFORTS),
            ModelInfo {
                fast: Some("settings".into()),
                ..ModelInfo::new("claude-fable-5-2", "Fable 5.2", 3, CLAUDE_EFFORTS)
            },
            ModelInfo::new(
                "claude-haiku-4-5",
                "Haiku 4.5",
                0,
                &[Off, Low, Medium, High],
            ),
            ModelInfo::new("claude-sonnet-5-5", "Sonnet 5.5", 1, CLAUDE_EFFORTS),
            ModelInfo {
                fast: Some("settings".into()),
                ..ModelInfo::new("claude-opus-5-5", "Opus 5.5", 2, CLAUDE_EFFORTS)
            },
            ModelInfo::new("claude-fable-5-1", "Fable 5.1", 3, CLAUDE_EFFORTS),
            ModelInfo::new("claude-sonnet-5", "Sonnet 5", 1, CLAUDE_EFFORTS),
            ModelInfo {
                fast: Some("settings".into()),
                ..ModelInfo::new("claude-opus-5", "Opus 5", 2, CLAUDE_EFFORTS)
            },
            ModelInfo::new("claude-fable-5", "Fable 5", 3, CLAUDE_EFFORTS),
            ModelInfo {
                fast: Some("settings".into()),
                ..ModelInfo::new("claude-opus-4-8", "Opus 4.8", 2, CLAUDE_EFFORTS)
            },
        ],
        // Named as Codex names them (`codex_model_name`), so the button reads the same before
        // its list arrives and after.
        AgentId::Codex => vec![
            ModelInfo::new("gpt-5.6-luna", "GPT-5.6 Luna", 0, CODEX_EFFORTS),
            ModelInfo::new("gpt-5.6-sol", "GPT-5.6 Sol", 1, CODEX_EFFORTS),
            ModelInfo::new("gpt-5.6-terra", "GPT-5.6 Terra", 2, CODEX_EFFORTS),
            ModelInfo::new("gpt-6-astra", "GPT-6 Astra", 3, CODEX_EFFORTS),
        ],
        AgentId::Direct(p) if p == MOCK_PROVIDER => {
            let names = mock_names(demo_dress().as_ref());
            vec![
                ModelInfo::new("mock-swift", &names.swift, 0, &[Low, Medium, High]),
                ModelInfo::new("mock-deep", &names.deep, 1, &[Low, Medium, High, Max]),
            ]
        }
        AgentId::Direct(p) if p == MOCK_RELAY_PROVIDER => vec![ModelInfo::new(
            "relay-swift",
            "Relay Swift",
            0,
            &[Low, Medium, High],
        )],
        AgentId::Direct(p) if p == "ollama" || p == "lmstudio" || p == "llamacpp" => vec![],
        _ => vec![],
    }
}

/// The older Claude models the model menu offers beside what Claude Code lists, newest first. Claude
/// Code lists only the current model of each line, though it runs these when asked. One goes on this
/// list only once it was run through Claude Code and the answer named that same model, never because
/// it exists: Claude Code can answer with another. Which are current is Claude Code's own to say.
pub const OLDER_CLAUDE: &[&str] = &[
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-fable-5-1",
    "claude-haiku-4-5",
    "claude-opus-5",
    "claude-sonnet-5",
    "claude-fable-5",
    "claude-opus-4-8",
];

/// `OLDER_CLAUDE` beside `listed`, the models Claude Code says it has: those of a line it lists a
/// newer model of. A line it doesn't list (one the plan hasn't got) adds nothing, and nor does a
/// list of another provider's ids (Bedrock's, a gateway's), which don't take these.
pub fn older_claude_models(listed: &[ModelInfo]) -> Vec<ModelInfo> {
    let current: Vec<(String, (u32, u32))> = listed
        .iter()
        .filter(|m| m.id.starts_with("claude-"))
        .filter_map(|m| claude_version(&m.id))
        .collect();
    let known = default_models(&AgentId::ClaudeCode);
    OLDER_CLAUDE
        .iter()
        .filter_map(|id| {
            let (line, version) = claude_version(id)?;
            let mut same_line = current.iter().filter(|(l, _)| *l == line).peekable();
            same_line.peek()?;
            if !same_line.all(|(_, v)| *v > version) {
                return None;
            }
            let model = known.iter().find(|m| m.id == *id)?.clone();
            Some(ModelInfo {
                older: true,
                ..model
            })
        })
        .collect()
}

/// A Claude model the user chose that no list has: one of `OLDER_CLAUDE`, or any other by its id.
/// `None` for an id that isn't a Claude model's.
pub fn unlisted_claude_model(id: &str) -> Option<ModelInfo> {
    let known = default_models(&AgentId::ClaudeCode)
        .into_iter()
        .find(|m| m.id == id);
    let model = match known {
        Some(m) => m,
        None => ModelInfo::new(id, &claude_model_name(id)?, 0, &[]),
    };
    Some(ModelInfo {
        older: true,
        ..model
    })
}

/// A Codex model's version and line from its id: `gpt-6.2-sol` is ((6, 2), "sol"). `None` for an
/// id that isn't written so (`gpt-5.5`, `o3`, a date where the line goes).
fn codex_version(id: &str) -> Option<((u32, u32), &str)> {
    let (version, line) = id.strip_prefix("gpt-")?.split_once('-')?;
    let (major, minor) = version.split_once('.').unwrap_or((version, "0"));
    line.starts_with(|c: char| c.is_ascii_alphabetic())
        .then_some(())?;
    Some(((major.parse().ok()?, minor.parse().ok()?), line))
}

/// Mark the models of Codex's list that have a newer version of the same line in that very list
/// (`gpt-6.1-sol` beside `gpt-6.2-sol`). An id that doesn't say its line is never marked, nor is
/// `default`, the one Codex starts on.
pub fn mark_older_codex(models: &mut [ModelInfo], default: Option<&str>) {
    let versions: Vec<Option<((u32, u32), String)>> = models
        .iter()
        .map(|m| codex_version(&m.id).map(|(v, line)| (v, line.to_string())))
        .collect();
    for (model, own) in models.iter_mut().zip(&versions) {
        model.older = Some(model.id.as_str()) != default
            && own.as_ref().is_some_and(|(version, line)| {
                (versions.iter().flatten()).any(|(v, l)| l == line && v > version)
            });
    }
}

/// Mark the models of Anthropic's own list (`GET /v1/models`) that it says are on their way out
/// (`lifecycle`), or whose line has a later active one. Its docs say the line is the `line` it
/// gives and nothing read from the id, so a model with none is only ever marked by its lifecycle.
pub fn mark_older_anthropic(models: &mut [ModelInfo], list: &serde_json::Value) {
    let listed = || list["data"].as_array().into_iter().flatten();
    let active = |m: &serde_json::Value| m["lifecycle"] == "active";
    // RFC 3339 in UTC, as the list writes them: the later is the greater text.
    let made = |m: &serde_json::Value| m["created_at"].as_str().map(str::to_string);
    for model in models {
        let Some(own) = listed().find(|m| m["id"] == model.id.as_str()) else {
            continue;
        };
        let leaving = matches!(own["lifecycle"].as_str(), Some("deprecated" | "retired"));
        let passed = own["line"].as_str().is_some_and(|line| {
            made(own).is_some_and(|at| {
                listed().any(|m| m["line"] == line && active(m) && made(m).is_some_and(|m| m > at))
            })
        });
        model.older = leaving || passed;
    }
}

/// The longest a maker's words are kept: two lines of the model menu hold about a hundred.
const MAKER_WORDS_MAX: usize = 160;

/// What a model list says a model is for, as the model menu shows it: one line of plain text, with
/// the model's own name off its front (Claude Code writes "Opus 5.6 · For complex work and
/// everyday tasks"), nothing that hides or turns text round, no price, and no full stop after a
/// single sentence. It's text from outside: cut at a word when it's long, and `None` when nothing
/// is left.
pub fn maker_words(text: &str, name: &str) -> Option<String> {
    let plain: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !crate::approval_text::hidden(*c))
        .collect();
    let family = name.split([' ', '-']).next().unwrap_or(name);
    let said = plain
        .split(" · ")
        .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
        .enumerate()
        .find(|(i, part)| {
            let names_it = *i == 0
                && plain.contains(" · ")
                && part
                    .split([' ', '-'])
                    .next()
                    .is_some_and(|first| !first.is_empty() && first.eq_ignore_ascii_case(family));
            !names_it && !part.is_empty() && !part.contains('$')
        })?
        .1;
    let said = match said.strip_suffix('.') {
        Some(one) if !one.contains(". ") && !one.ends_with('.') => one.to_string(),
        _ => said,
    };
    if said.chars().count() <= MAKER_WORDS_MAX {
        return Some(said).filter(|s| s.chars().any(char::is_alphanumeric));
    }
    let kept: String = said.chars().take(MAKER_WORDS_MAX).collect();
    let kept = kept.rsplit_once(' ').map_or(kept.as_str(), |(k, _)| k);
    Some(format!(
        "{}…",
        kept.trim_end_matches([',', ';', ':', '.', ' '])
    ))
}

/// Slider stops ordered Faster → Smarter. Walks models by tier, using a low effort
/// on fast models and climbing effort on the strongest one.
pub fn power_presets(models: &[ModelInfo]) -> Vec<PowerPreset> {
    let mut sorted: Vec<&ModelInfo> = models.iter().collect();
    sorted.sort_by_key(|m| m.tier);
    let mut out = Vec::new();
    let n = sorted.len();
    for (i, m) in sorted.iter().enumerate() {
        let efforts: Vec<Effort> = if m.efforts.is_empty() {
            vec![Medium]
        } else {
            m.efforts.clone()
        };
        let pick = |e: Effort| e.clamp_to(&efforts);
        let stops: Vec<Effort> = if i + 1 == n {
            // Strongest model: medium, high, max.
            vec![pick(Medium), pick(High), pick(Max)]
        } else if i == 0 {
            vec![pick(Low)]
        } else {
            vec![pick(Medium)]
        };
        for e in stops {
            let p = PowerPreset {
                model: m.id.clone(),
                model_name: m.name.clone(),
                effort: e,
            };
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// A provider Trek talks to directly with its own agent loop.
#[derive(Debug, Clone, Copy)]
pub struct DirectProvider {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub wire: Wire,
    /// Environment variable commonly holding the key (used for detection only).
    pub env_key: Option<&'static str>,
    pub local: bool,
}

impl DirectProvider {
    /// A server the user added (`custom_endpoint`): any OpenAI-compatible address, with a key or
    /// without one.
    pub fn is_custom(&self) -> bool {
        crate::custom_endpoint::is_custom_id(self.id)
    }

    /// The secret-store account of its key: its id, and for a custom endpoint the place it answers
    /// too, so a key is only ever found for the address it was saved for.
    pub fn key_account(&self) -> String {
        if self.is_custom() {
            crate::custom_endpoint::key_account(self.id, self.base_url)
        } else {
            self.id.to_string()
        }
    }

    /// Requests to it can't go without a key: a hosted provider's, not a server on this computer
    /// and not a custom endpoint (many take none).
    pub fn needs_key(&self) -> bool {
        !self.local && !self.is_custom()
    }

    /// Where it answers now: `base_url`, but Ollama's is `OLLAMA_HOST`'s when that is set
    /// (`detect::ollama_base`).
    pub fn url(&self) -> String {
        if self.id == "ollama" {
            crate::detect::ollama_base()
        } else {
            self.base_url.to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    Anthropic,
    OpenAiChat,
    Gemini,
}

pub const DIRECT_PROVIDERS: &[DirectProvider] = &[
    DirectProvider {
        id: "anthropic",
        name: "Anthropic API",
        base_url: "https://api.anthropic.com",
        wire: Wire::Anthropic,
        env_key: Some("ANTHROPIC_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "openai",
        name: "OpenAI API",
        base_url: "https://api.openai.com/v1",
        wire: Wire::OpenAiChat,
        env_key: Some("OPENAI_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "google",
        name: "Google Gemini API",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        wire: Wire::OpenAiChat,
        env_key: Some("GEMINI_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        wire: Wire::OpenAiChat,
        env_key: Some("OPENROUTER_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "deepseek",
        name: "DeepSeek",
        base_url: "https://api.deepseek.com/v1",
        wire: Wire::OpenAiChat,
        env_key: Some("DEEPSEEK_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "xai",
        name: "xAI",
        base_url: "https://api.x.ai/v1",
        wire: Wire::OpenAiChat,
        env_key: Some("XAI_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "mistral",
        name: "Mistral",
        base_url: "https://api.mistral.ai/v1",
        wire: Wire::OpenAiChat,
        env_key: Some("MISTRAL_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "groq",
        name: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        wire: Wire::OpenAiChat,
        env_key: Some("GROQ_API_KEY"),
        local: false,
    },
    DirectProvider {
        id: "ollama",
        name: "Ollama",
        base_url: "http://127.0.0.1:11434/v1",
        wire: Wire::OpenAiChat,
        env_key: None,
        local: true,
    },
    DirectProvider {
        id: "lmstudio",
        name: "LM Studio",
        base_url: "http://127.0.0.1:1234/v1",
        wire: Wire::OpenAiChat,
        env_key: None,
        local: true,
    },
    DirectProvider {
        id: "llamacpp",
        // MLX runs on Apple silicon alone.
        name: if cfg!(target_os = "macos") {
            "llama.cpp / MLX"
        } else {
            "llama.cpp"
        },
        base_url: "http://127.0.0.1:8080/v1",
        wire: Wire::OpenAiChat,
        env_key: None,
        local: true,
    },
];

/// The provider `id` names: one of `DIRECT_PROVIDERS`, or an endpoint the user added
/// (`custom_endpoint::sync`).
pub fn direct_provider(id: &str) -> Option<&'static DirectProvider> {
    DIRECT_PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .or_else(|| crate::custom_endpoint::provider(id))
}

/// Provider id of Trek's scripted mock agent (`trek_agents::mock`), offered only when
/// `TREK_MOCK_AGENT=1` and in tests.
pub const MOCK_PROVIDER: &str = "mock";

/// A second mock agent, offered with the first: a conversation can be handed from one agent to
/// another (and its recap checked) without real agents.
pub const MOCK_RELAY_PROVIDER: &str = "mock-relay";

/// Whether a direct provider is one of the mock agents.
pub fn is_mock(provider: &str) -> bool {
    provider == MOCK_PROVIDER || provider == MOCK_RELAY_PROVIDER
}

/// The names the scripted mock agent goes by: itself and its two models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoDress {
    pub agent: String,
    pub swift: String,
    pub deep: String,
}

/// The demo dress, when one is on. Only a `shots` build's `dress` command sets it
/// (`crates/trek-app/src/shots.rs`), so a whole window can be pictured for the website and the
/// README without the word "Mock" in it. Nothing but the names changes: the agent is still the
/// scripted one, with no process and no network, and such pictures are captioned as examples.
static DEMO_DRESS: std::sync::RwLock<Option<DemoDress>> = std::sync::RwLock::new(None);

/// Put the demo dress on (`Some`) or take it off (`None`).
pub fn set_demo_dress(dress: Option<DemoDress>) {
    *DEMO_DRESS.write().unwrap_or_else(|e| e.into_inner()) = dress;
}

/// The demo dress that's on, if any.
pub fn demo_dress() -> Option<DemoDress> {
    DEMO_DRESS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What the mock agent and its models are called: the dress's names, else its own.
pub fn mock_names(dress: Option<&DemoDress>) -> DemoDress {
    dress.cloned().unwrap_or_else(|| DemoDress {
        agent: "Mock agent".into(),
        swift: "Mock Swift".into(),
        deep: "Mock Deep".into(),
    })
}

/// A `dress` command's argument: `Agent|Fast model|Deep model`, each trimmed and none empty.
pub fn parse_demo_dress(arg: &str) -> Option<DemoDress> {
    let mut parts = arg.split('|').map(str::trim);
    let (agent, swift, deep) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || [agent, swift, deep].iter().any(|p| p.is_empty()) {
        return None;
    }
    Some(DemoDress {
        agent: agent.into(),
        swift: swift.into(),
        deep: deep.into(),
    })
}

pub fn provider_display_name(id: &str) -> String {
    if id == MOCK_PROVIDER {
        return mock_names(demo_dress().as_ref()).agent;
    }
    if id == MOCK_RELAY_PROVIDER {
        return "Mock relay".into();
    }
    direct_provider(id)
        .map(|p| p.name.to_string())
        .unwrap_or_else(|| id.to_string())
}

/// How to install an agent's CLI: the line to run on macOS and on Windows, side by side so the
/// platform is chosen in one place (`here`). Each is the vendor's own installer as its
/// documentation gives it (`curl … | bash`, PowerShell's `irm … | iex`, WinGet), which needs no
/// Node.js; npm only where the vendor publishes nothing else. Trek sets up Node.js itself before
/// an npm line on a computer without it (`node`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint {
    pub unix: &'static str,
    pub windows: &'static str,
}

impl Hint {
    /// One line for both.
    const fn same(line: &'static str) -> Self {
        Self {
            unix: line,
            windows: line,
        }
    }

    /// The line for the platform Trek runs on.
    pub const fn here(&self) -> &'static str {
        if cfg!(windows) {
            self.windows
        } else {
            self.unix
        }
    }
}

// From each vendor's install documentation as of 2026-10-28 (code.claude.com/docs/en/setup, the
// Codex, Copilot CLI and Qwen Code READMEs, kimi.com/code/docs, goose-docs.ai). Their scripts
// install into the user's home (`~/.local/bin`, `~/.kimi-code/bin`; on Windows
// `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`, `%LOCALAPPDATA%\qwen-code\bin`), which `detect`
// searches.
const CLAUDE_CODE: Hint = Hint {
    unix: "curl -fsSL https://claude.ai/install.sh | bash",
    windows: "irm https://claude.ai/install.ps1 | iex",
};
const CODEX: Hint = Hint {
    unix: "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
    windows: "irm https://chatgpt.com/codex/install.ps1 | iex",
};
// OpenCode has no PowerShell installer (its docs list npm, Scoop, Chocolatey and a release download).
const OPENCODE: Hint = Hint {
    unix: "curl -fsSL https://opencode.ai/install | bash",
    windows: "npm i -g opencode-ai",
};
const DROID: Hint = Hint {
    unix: "curl -fsSL https://app.factory.ai/cli | sh",
    windows: "irm https://app.factory.ai/cli/windows | iex",
};
// Copilot CLI's README gives its script for macOS and Linux, and WinGet or npm for Windows.
const GITHUB_COPILOT: Hint = Hint {
    unix: "curl -fsSL https://gh.io/copilot-install | bash",
    windows: "winget install GitHub.Copilot",
};
const KIMI: Hint = Hint {
    unix: "curl -fsSL https://code.kimi.com/kimi-code/install.sh | bash",
    windows: "irm https://code.kimi.com/kimi-code/install.ps1 | iex",
};
// npm, which Trek sets Node.js up for when it's missing: Qwen's standalone installers are served
// from Hangzhou and didn't answer from the US (2026-10-28).
const QWEN_CODE: Hint = Hint::same("npm i -g @qwen-code/qwen-code");
/// Qwen's standalone installers (they bring their own Node.js): what updates a Qwen Code
/// installed that way (`agent_update`), since it has no update command of its own.
pub const QWEN_STANDALONE: Hint = Hint {
    unix: "curl -fsSL https://qwen-code-assets.oss-cn-hangzhou.aliyuncs.com/installation/install-qwen-standalone.sh | bash",
    windows: "irm https://qwen-code-assets.oss-cn-hangzhou.aliyuncs.com/installation/install-qwen-standalone.ps1 | iex",
};
// Grok Build's unified CLI (docs.grok.com/build/overview, 2026-12-28), which is what Cursor's
// became: who has neither gets it for either id (`grok_build`).
const GROK: Hint = Hint {
    unix: "curl -fsSL https://x.ai/cli/unified/install.sh | bash",
    windows: "irm https://x.ai/cli/unified/install.ps1 | iex",
};
// The line `devin update` itself prints on Windows. The script's own usage note still names
// static.devin.ai/cli/install.ps1, which answers 403 now (2026-10-11).
const DEVIN: Hint = Hint {
    unix: "curl -fsSL https://cli.devin.ai/install.sh | bash",
    windows: "irm https://cli.devin.ai/install.ps1 | iex",
};
// The lines Antigravity CLI's README gives (github.com/google-antigravity/antigravity-cli).
const ANTIGRAVITY: Hint = Hint {
    unix: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
    windows: "irm https://antigravity.google/cli/install.ps1 | iex",
};
// Goose's script, without the interactive `goose configure` it ends with (Sign in runs that).
// Its installer for Windows is a script; it supports x86-64 only. Run from memory, as the others
// are, so that a machine's execution policy doesn't stop it.
const GOOSE: Hint = Hint {
    unix: "curl -fsSL https://github.com/aaif-goose/goose/releases/download/stable/download_cli.sh | CONFIGURE=false bash",
    windows: "irm https://raw.githubusercontent.com/aaif-goose/goose/main/download_cli.ps1 | iex",
};
// Amp's CLI has a native installer, but its ACP adapter (`amp-acp`, a Node program) is an npm
// package only, as are Pi's CLI and adapter.
const AMP: Hint = Hint::same("npm i -g @sourcegraph/amp amp-acp");
const PI: Hint = Hint::same("npm i -g @earendil-works/pi-coding-agent pi-acp");

/// ACP agents Trek knows how to launch. The user adds more (`added_agent`).
#[derive(Debug, Clone, Copy)]
pub struct AcpAgent {
    pub id: &'static str,
    pub name: &'static str,
    pub binary: &'static str,
    pub args: &'static [&'static str],
    /// Text that must appear in `<binary> --version` to confirm identity
    /// (e.g. `agent` on PATH may be a different tool).
    pub version_marker: Option<&'static str>,
    /// The line that installs it on this platform (`Hint::here`).
    pub install_hint: &'static str,
}

pub const ACP_AGENTS: &[AcpAgent] = &[
    // One product under two ids: the CLI, and the one that was Cursor's (`grok_build`).
    AcpAgent {
        id: "grok",
        name: crate::grok_build::NAME,
        binary: "grok",
        args: &["agent", "stdio"],
        version_marker: None,
        install_hint: GROK.here(),
    },
    AcpAgent {
        id: "cursor",
        name: crate::grok_build::NAME,
        binary: "cursor-agent",
        args: &["acp"],
        version_marker: None,
        install_hint: GROK.here(),
    },
    AcpAgent {
        id: "github-copilot",
        name: "GitHub Copilot",
        binary: "copilot",
        args: &["--acp"],
        version_marker: None,
        install_hint: GITHUB_COPILOT.here(),
    },
    AcpAgent {
        id: "kimi",
        name: "Kimi",
        binary: "kimi",
        args: &["acp"],
        version_marker: None,
        install_hint: KIMI.here(),
    },
    AcpAgent {
        id: "qwen-code",
        name: "Qwen Code",
        binary: "qwen",
        args: &["--acp"],
        version_marker: None,
        install_hint: QWEN_CODE.here(),
    },
    AcpAgent {
        id: "devin",
        name: "Devin",
        binary: "devin",
        args: &["acp"],
        version_marker: None,
        install_hint: DEVIN.here(),
    },
    // Google's Antigravity CLI, which serves ACP itself (`agy acp`) with the models of the
    // account's plan. The ACP Registry's "Google Antigravity" (`antigravity-acp`) is another
    // program, Google's separate ACP server, which offers fewer of them (`registry::same_maker_cli`).
    AcpAgent {
        id: "antigravity",
        name: "Antigravity CLI",
        binary: "agy",
        args: &["acp"],
        version_marker: None,
        install_hint: ANTIGRAVITY.here(),
    },
    AcpAgent {
        id: "goose",
        name: "Goose",
        binary: "goose",
        args: &["acp"],
        version_marker: None,
        install_hint: GOOSE.here(),
    },
    AcpAgent {
        id: "amp",
        name: "Amp",
        binary: "amp-acp",
        args: &[],
        version_marker: None,
        install_hint: AMP.here(),
    },
    AcpAgent {
        id: "pi",
        name: "Pi",
        binary: "pi-acp",
        args: &[],
        version_marker: None,
        install_hint: PI.here(),
    },
];

/// How to install a CLI agent and sign in to it, keyed by `AgentId::key()`.
#[derive(Debug, Clone, Copy)]
pub struct AgentSetup {
    /// The line that installs it on this platform.
    pub install: &'static str,
    /// Command that signs the user in (opens a browser or device-code flow).
    pub login: &'static str,
    /// Where the plan or account is managed.
    pub account_url: &'static str,
}

/// The agents Trek can install, by `AgentId::key()` (an ACP agent's bare id), and their lines.
const INSTALL_HINTS: &[(&str, Hint)] = &[
    ("claude-code", CLAUDE_CODE),
    ("codex", CODEX),
    ("opencode", OPENCODE),
    ("droid", DROID),
    // Before "cursor", so the line they share is Grok Build's own (`install_key`).
    ("grok", GROK),
    ("cursor", GROK),
    ("github-copilot", GITHUB_COPILOT),
    ("kimi", KIMI),
    ("qwen-code", QWEN_CODE),
    ("devin", DEVIN),
    ("antigravity", ANTIGRAVITY),
    ("goose", GOOSE),
    ("amp", AMP),
    ("pi", PI),
];

/// The install lines of the agent `key`, for macOS and for Windows.
pub fn install_hint(key: &str) -> Option<Hint> {
    INSTALL_HINTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, hint)| *hint)
}

/// The key (`install_hint`'s) of the agent whose install line on this platform `line` is.
pub fn install_key(line: &str) -> Option<&'static str> {
    INSTALL_HINTS
        .iter()
        .find(|(_, hint)| hint.here() == line.trim())
        .map(|(key, _)| *key)
}

/// The name of the agent whose install line on this platform `line` is ("Pi").
pub fn installed_by(line: &str) -> Option<String> {
    let key = install_key(line)?;
    Some(if ACP_AGENTS.iter().any(|a| a.id == key) {
        acp_display_name(key)
    } else {
        AgentId::from_key(key).display_name()
    })
}

/// The keys `agent_setup` knows.
const SETUP_KEYS: &[&str] = &[
    "claude-code",
    "codex",
    "opencode",
    "droid",
    "grok",
    "cursor",
    "github-copilot",
    "kimi",
    "qwen-code",
    "devin",
    "goose",
    "amp",
    "pi",
    "antigravity",
    "antigravity-acp",
];

/// The keys (`agent_setup`'s) of the agents whose own sign-in line `line` is: what Settings'
/// Sign in, "Switch account…" and onboarding run in a terminal. Where the same line signs in
/// more than one (Antigravity's two keys), all of them.
pub fn login_keys(line: &str) -> Vec<&'static str> {
    let line = line.trim();
    SETUP_KEYS
        .iter()
        .copied()
        .filter(|key| agent_setup(key).is_some_and(|s| s.login == line))
        .collect()
}

pub fn agent_setup(key: &str) -> Option<AgentSetup> {
    let (login, account_url) = match key {
        "claude-code" => ("claude auth login", "https://claude.ai/settings/usage"),
        "codex" => ("codex login", "https://chatgpt.com/codex/settings/usage"),
        "opencode" => ("opencode auth login", "https://opencode.ai/auth"),
        "droid" => ("droid", "https://app.factory.ai/settings/billing"),
        "cursor" => (
            crate::grok_build::old_login(),
            "https://cursor.com/dashboard",
        ),
        "github-copilot" => ("copilot login", "https://github.com/settings/copilot"),
        "kimi" => ("kimi login", "https://www.kimi.com/code"),
        "qwen-code" => ("qwen", "https://chat.qwen.ai"),
        "grok" => ("grok login", "https://grok.com/dashboard"),
        "devin" => ("devin auth login", "https://app.devin.ai/settings"),
        "goose" => ("goose configure", "https://block.github.io/goose"),
        "amp" => ("amp login", "https://ampcode.com/settings"),
        "pi" => ("pi", "https://pi.dev"),
        "antigravity" | "antigravity-acp" => ("agy", "https://antigravity.google"),
        _ => return None,
    };
    let install = install_hint(key).map(|h| h.here()).unwrap_or("");
    Some(AgentSetup {
        install,
        login,
        account_url,
    })
}

pub fn acp_display_name(id: &str) -> String {
    // The registry's server; Google's CLI is "Antigravity CLI" (`ACP_AGENTS`).
    if id == "antigravity-acp" {
        return "Google Antigravity".to_string();
    }
    if let Some(name) = crate::grok_build::name(id) {
        return name;
    }
    match ACP_AGENTS.iter().find(|a| a.id == id) {
        Some(a) => a.name.to_string(),
        None => added_agent(id).map_or_else(|| id.to_string(), |a| a.name),
    }
}

/// The agents the user added (Settings › Agents › Add agent), as settings last said. Set at
/// launch and whenever they change, so launching, detection and names know them everywhere.
static ADDED: std::sync::RwLock<Vec<AddedAgent>> = std::sync::RwLock::new(Vec::new());

pub fn set_added_agents(agents: &[AddedAgent]) {
    *ADDED.write().unwrap_or_else(|e| e.into_inner()) = agents.to_vec();
}

pub fn added_agents() -> Vec<AddedAgent> {
    ADDED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// An added agent by its id (`AgentId::Acp(id)`). Built-in ids are never added ones.
pub fn added_agent(id: &str) -> Option<AddedAgent> {
    ADDED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|a| a.id == id)
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The composer offers an effort only where it does something: a model on this computer takes
    /// none, one its provider says doesn't reason takes none, and one that lists levels takes them.
    #[test]
    fn effort_is_offered_only_for_models_that_take_it() {
        let direct = |p: &str| AgentId::Direct(p.into());
        let plain = |id: &str| ModelInfo::new(id, id, 0, &[]);
        let leveled = ModelInfo::new("m", "m", 0, &[Effort::Low, Effort::High]);
        let mut silent = plain("s");
        silent.caps = Some(ModelCaps {
            reasoning: Some(false),
            ..Default::default()
        });
        // On this computer: none, however it is listed.
        assert!(!takes_effort(&direct("ollama"), Some(&plain("llama3"))));
        assert!(!takes_effort(&direct("lmstudio"), None));
        // Its provider says it doesn't reason.
        assert!(!takes_effort(&direct("openrouter"), Some(&silent)));
        // Levels listed, or nothing known yet: offered.
        assert!(takes_effort(&direct("openrouter"), Some(&leveled)));
        assert!(takes_effort(&direct("openrouter"), Some(&plain("x"))));
        assert!(takes_effort(&AgentId::ClaudeCode, None));
        assert!(takes_effort(&AgentId::Codex, Some(&plain("gpt"))));
    }

    /// The dress changes what the mock agent is called and nothing else, and a malformed
    /// `dress` argument is refused. (The names are read through `mock_names`, so this doesn't
    /// touch the dress other tests may be reading.)
    #[test]
    fn the_mock_agent_takes_a_demo_dress_names_and_only_names() {
        let own = mock_names(None);
        assert_eq!(
            (own.agent.as_str(), own.swift.as_str(), own.deep.as_str()),
            ("Mock agent", "Mock Swift", "Mock Deep")
        );
        let dress = parse_demo_dress(" Claude Code | Opus 4.8 |Fable 5 ").unwrap();
        assert_eq!(
            dress,
            DemoDress {
                agent: "Claude Code".into(),
                swift: "Opus 4.8".into(),
                deep: "Fable 5".into()
            }
        );
        assert_eq!(mock_names(Some(&dress)), dress);
        for bad in ["", "Claude Code", "a|b", "a||c", "a|b|c|d", " | | "] {
            assert_eq!(parse_demo_dress(bad), None, "{bad:?}");
        }
        // Undressed, the catalogue says what it always has, with the same model ids.
        assert_eq!(demo_dress(), None);
        assert_eq!(provider_display_name(MOCK_PROVIDER), "Mock agent");
        let models = default_models(&AgentId::Direct(MOCK_PROVIDER.into()));
        assert_eq!(
            models
                .iter()
                .map(|m| (m.id.as_str(), m.name.as_str()))
                .collect::<Vec<_>>(),
            [("mock-swift", "Mock Swift"), ("mock-deep", "Mock Deep")]
        );
    }

    #[test]
    fn claude_models_are_named_by_their_version() {
        for (id, name) in [
            ("claude-opus-5-5", "Opus 5.5"),
            ("claude-fable-5-1", "Fable 5.1"),
            ("claude-sonnet-5", "Sonnet 5"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("claude-3-5-sonnet-20241022", "Sonnet 3.5"),
            ("claude-fable-5-1[1m]", "Fable 5.1 (1M context)"),
        ] {
            assert_eq!(claude_model_name(id).as_deref(), Some(name), "{id}");
        }
        for id in [
            "gpt-6-sol",
            "claude-x",
            "claude-opus",
            "claude-opus-latest",
            "opus",
        ] {
            assert_eq!(claude_model_name(id), None, "{id}");
        }
    }

    #[test]
    fn a_claude_version_is_read_however_the_id_is_written() {
        for (id, family, version) in [
            ("claude-opus-5-6", "opus", (5, 6)),
            ("anthropic/claude-opus-5.6", "opus", (5, 6)),
            ("claude-sonnet-5", "sonnet", (5, 0)),
            ("claude-sonnet-5-20260101", "sonnet", (5, 0)),
            ("claude-haiku-4-5-20251001", "haiku", (4, 5)),
            ("claude-3-5-haiku-20241022", "haiku", (3, 5)),
            ("claude-fable-5-2[1m]", "fable", (5, 2)),
            ("us.anthropic.claude-opus-4-6-v1:0", "opus", (4, 6)),
        ] {
            assert_eq!(
                claude_version(id),
                Some((family.to_string(), version)),
                "{id}"
            );
        }
        for id in ["claude-x", "claude-mythos-preview", "gpt-5.6-sol", ""] {
            assert_eq!(claude_version(id), None, "{id}");
        }
    }

    /// What Trek assumes when the provider's list didn't say.
    #[test]
    fn claude_windows_are_a_million_from_4_6_on() {
        for id in [
            "claude-opus-5-6",
            "anthropic/claude-sonnet-5.6",
            "claude-haiku-5-5",
            "claude-opus-4-6",
        ] {
            assert_eq!(context_window(id), 1_000_000, "{id}");
        }
        for id in ["claude-haiku-4-5", "claude-opus-4-5-20251101", "claude-x"] {
            assert_eq!(context_window(id), 200_000, "{id}");
        }
    }

    #[test]
    fn codex_models_get_one_separator() {
        assert_eq!(codex_model_name("GPT-6.1-Sol"), "GPT-6.1 Sol");
        assert_eq!(codex_model_name("GPT-6-Astra"), "GPT-6 Astra");
        assert_eq!(codex_model_name("GPT-6.1 Terra"), "GPT-6.1 Terra");
        assert_eq!(codex_model_name("GPT-5.4-mini"), "GPT-5.4 mini");
        // Not a "GPT-<version>-<name>": as given.
        assert_eq!(codex_model_name("gpt-oss-120b"), "gpt-oss-120b");
        assert_eq!(codex_model_name("GPT-6.1-2"), "GPT-6.1-2");
        assert_eq!(codex_model_name("Sol"), "Sol");
    }

    #[test]
    fn claude_presets_run_fast_to_smart() {
        let presets = power_presets(&default_models(&AgentId::ClaudeCode));
        assert_eq!(presets.first().unwrap().model, "claude-haiku-5-5");
        assert_eq!(presets.last().unwrap().effort, Effort::Max);
        assert!(presets.len() >= 4);
    }

    /// Every agent Trek can install, by `AgentId::key()`.
    const INSTALLABLE: &[&str] = &[
        "claude-code",
        "codex",
        "opencode",
        "droid",
        "cursor",
        "github-copilot",
        "kimi",
        "qwen-code",
        "grok",
        "devin",
        "antigravity",
        "goose",
        "amp",
        "pi",
    ];

    #[test]
    fn install_lines_for_macos_are_the_vendors_own_installers() {
        let mac = |key: &str| install_hint(key).unwrap().unix;
        assert_eq!(
            mac("claude-code"),
            "curl -fsSL https://claude.ai/install.sh | bash"
        );
        assert_eq!(
            mac("codex"),
            "curl -fsSL https://chatgpt.com/codex/install.sh | sh"
        );
        assert_eq!(
            mac("github-copilot"),
            "curl -fsSL https://gh.io/copilot-install | bash"
        );
        assert_eq!(
            mac("kimi"),
            "curl -fsSL https://code.kimi.com/kimi-code/install.sh | bash"
        );
        assert_eq!(mac("qwen-code"), "npm i -g @qwen-code/qwen-code");
        assert_eq!(
            mac("opencode"),
            "curl -fsSL https://opencode.ai/install | bash"
        );
        assert_eq!(mac("droid"), "curl -fsSL https://app.factory.ai/cli | sh");
        assert_eq!(
            mac("grok"),
            "curl -fsSL https://x.ai/cli/unified/install.sh | bash"
        );
        // Cursor's CLI is Grok Build's now: one line for both ids, which installs Grok Build.
        assert_eq!(mac("cursor"), mac("grok"));
        let line = install_hint("cursor").unwrap().here();
        assert_eq!(install_key(line), Some("grok"));
        assert_eq!(installed_by(line).as_deref(), Some("Grok Build"));
        assert_eq!(
            mac("devin"),
            "curl -fsSL https://cli.devin.ai/install.sh | bash"
        );
        assert!(mac("goose").contains("aaif-goose/goose/releases/download/stable/download_cli.sh"));
        assert_eq!(mac("pi"), "npm i -g @earendil-works/pi-coding-agent pi-acp");
    }

    /// A fresh Mac has neither Node.js nor Homebrew: only agents whose vendor publishes nothing
    /// but npm packages (or, Qwen Code, whose other installer is unreachable) install with npm (Trek sets up Node.js for them), and none needs brew.
    #[test]
    fn only_npm_only_agents_need_node_and_none_needs_homebrew() {
        for key in INSTALLABLE {
            let hint = install_hint(key).unwrap();
            for line in [hint.unix, hint.windows] {
                let npm_only = matches!(*key, "amp" | "pi" | "qwen-code")
                    || (*key == "opencode" && line == hint.windows);
                assert_eq!(crate::node::needs_node(line), npm_only, "{key}: {line}");
            }
            assert!(!hint.unix.starts_with("brew "), "{key}: {}", hint.unix);
        }
    }

    #[test]
    fn install_lines_for_windows_are_ones_a_windows_shell_runs() {
        let win = |key: &str| install_hint(key).unwrap().windows;
        // From the vendors' own documentation and install scripts.
        assert_eq!(
            win("claude-code"),
            "irm https://claude.ai/install.ps1 | iex"
        );
        assert_eq!(
            win("codex"),
            "irm https://chatgpt.com/codex/install.ps1 | iex"
        );
        assert_eq!(win("github-copilot"), "winget install GitHub.Copilot");
        assert_eq!(
            win("kimi"),
            "irm https://code.kimi.com/kimi-code/install.ps1 | iex"
        );
        assert_eq!(win("qwen-code"), "npm i -g @qwen-code/qwen-code");
        assert_eq!(
            win("grok"),
            "irm https://x.ai/cli/unified/install.ps1 | iex"
        );
        assert_eq!(win("cursor"), win("grok"));
        assert_eq!(win("devin"), "irm https://cli.devin.ai/install.ps1 | iex");
        assert_eq!(win("droid"), "irm https://app.factory.ai/cli/windows | iex");
        // OpenCode has no PowerShell installer: npm, which its documentation lists.
        assert_eq!(win("opencode"), "npm i -g opencode-ai");
        assert!(
            win("goose").contains("download_cli.ps1"),
            "{}",
            win("goose")
        );
        // The npm packages are the same on both.
        for key in ["amp", "pi"] {
            let hint = install_hint(key).unwrap();
            assert_eq!(hint.unix, hint.windows, "{key}");
            assert!(hint.windows.starts_with("npm i -g "), "{key}");
        }
        // And none is a Unix idiom: no `| bash`, `| sh`, `curl … -fsSL`, `brew`.
        for key in INSTALLABLE {
            let line = install_hint(key).unwrap().windows;
            assert!(
                !line.contains("| bash")
                    && !line.contains("| sh")
                    && !line.contains("brew ")
                    && !line.starts_with("curl"),
                "{key}: {line}"
            );
            assert!(
                line.starts_with("irm ")
                    || line.starts_with("npm i -g ")
                    || line.starts_with("winget install "),
                "{key}: {line}"
            );
            // One command, and no script file for an execution policy to stop.
            assert!(
                !line.contains(';') && !line.contains("&&") && !line.contains(".\\"),
                "{key}: {line}"
            );
        }
    }

    /// Every agent `agent_setup` knows is found by its sign-in line, and no other line is one.
    #[test]
    fn a_sign_in_line_names_its_agent() {
        for key in SETUP_KEYS {
            let login = agent_setup(key).expect(key).login;
            assert!(login_keys(login).contains(key), "{key}: {login}");
        }
        assert_eq!(login_keys(" claude auth login "), ["claude-code"]);
        assert_eq!(login_keys("droid"), ["droid"]);
        assert_eq!(login_keys("agy"), ["antigravity", "antigravity-acp"]);
        assert!(login_keys("cargo test").is_empty());
        assert!(login_keys("").is_empty());
        // The list is whole: nothing `agent_setup` answers for is missing from it.
        for acp in ACP_AGENTS {
            assert!(
                agent_setup(acp.id).is_none() || SETUP_KEYS.contains(&acp.id),
                "{}",
                acp.id
            );
        }
    }

    #[test]
    fn the_install_line_is_picked_by_platform_in_one_place() {
        for key in INSTALLABLE {
            let hint = install_hint(key).unwrap();
            let here = if cfg!(windows) {
                hint.windows
            } else {
                hint.unix
            };
            assert_eq!(hint.here(), here, "{key}");
            assert_eq!(agent_setup(key).unwrap().install, here, "{key}");
        }
        // The ACP agents carry the same line as their setup, so the "isn't installed" message
        // and the install chip never disagree.
        for a in ACP_AGENTS {
            assert_eq!(
                a.install_hint,
                agent_setup(a.id).unwrap().install,
                "{}",
                a.id
            );
        }
        assert!(install_hint("not-an-agent").is_none() && agent_setup("not-an-agent").is_none());
        // An install line names its agent, for "Pi needs Node.js".
        let line = |key: &str| install_hint(key).unwrap().here();
        assert_eq!(installed_by(line("pi")).as_deref(), Some("Pi"));
        assert_eq!(installed_by(line("amp")).as_deref(), Some("Amp"));
        assert_eq!(
            installed_by(line("claude-code")).as_deref(),
            Some(AgentId::ClaudeCode.display_name().as_str())
        );
        assert_eq!(installed_by("npm i -g something-else"), None);
        assert_eq!(INSTALL_HINTS.len(), INSTALLABLE.len());
    }

    fn codex(ids: &[&str], default: Option<&str>) -> Vec<String> {
        let mut models: Vec<ModelInfo> =
            (ids.iter().map(|id| ModelInfo::new(id, id, 0, &[]))).collect();
        mark_older_codex(&mut models, default);
        (models.into_iter().filter(|m| m.older).map(|m| m.id)).collect()
    }

    /// The list codex-cli 0.180.0 gave on 1 January 2027: what's marked is what OpenAI's own words
    /// for each call "previous generation" or "legacy", and nothing else.
    #[test]
    fn a_codex_model_is_older_when_its_line_has_a_newer_one() {
        let listed = [
            "gpt-6.3-astra",
            "gpt-6.2-astra",
            "gpt-6.2-sol",
            "gpt-6.1-terra",
            "gpt-6.1-sol",
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-luna",
        ];
        assert_eq!(
            codex(&listed, Some("gpt-6.3-astra")),
            [
                "gpt-6.2-astra",
                "gpt-6.1-sol",
                "gpt-6-astra",
                "gpt-6-sol",
                "gpt-5.6-luna"
            ]
        );
        // The one Codex starts on stays in front, whatever is newer.
        assert!(!codex(&listed, Some("gpt-6.2-sol")).contains(&"gpt-6.2-sol".to_string()));
        assert!(!codex(&listed, Some("gpt-6.1-sol")).contains(&"gpt-6.1-sol".to_string()));
        // 6.10 is after 6.9; an id that says no line, or another make's, is left alone.
        assert_eq!(
            codex(&["gpt-6.10-sol", "gpt-6.9-sol"], None),
            ["gpt-6.9-sol"]
        );
        for odd in [
            ["gpt-5.5", "gpt-6-sol"],
            ["gpt-5-2025-08-07", "gpt-6-2026-08-07"],
            ["o3", "o4"],
            ["gpt--sol", "gpt-6-sol"],
            ["my-model-1", "my-model-2"],
        ] {
            assert!(codex(&odd, None).is_empty(), "{odd:?}");
        }
    }

    /// Claude Code lists the current model of each line; the older ones come from the list of those
    /// seen to run, under a line it has.
    #[test]
    fn older_claude_models_are_those_tested_of_a_line_claude_code_lists() {
        let listed = |ids: &[&str]| -> Vec<ModelInfo> {
            ids.iter()
                .map(|id| ModelInfo::new(id, id, 0, &[]))
                .collect()
        };
        let older = |ids: &[&str]| -> Vec<String> {
            let models = older_claude_models(&listed(ids));
            assert!(models.iter().all(|m| m.older && !m.efforts.is_empty()));
            models.into_iter().map(|m| m.id).collect()
        };
        let now = [
            "claude-opus-5-6",
            "claude-fable-5-2",
            "claude-sonnet-5-6",
            "claude-haiku-5-5",
        ];
        assert_eq!(older(&now), OLDER_CLAUDE);
        // A plan without Fable isn't offered an old one.
        let no_fable = older(&["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"]);
        assert!(!no_fable.is_empty() && !no_fable.iter().any(|m| m.contains("fable")));
        // An older Claude Code, whose current ones are on the list, doesn't show one twice, nor
        // one newer than its own.
        assert_eq!(
            older(&["claude-opus-5", "claude-haiku-4-5-20251001"]),
            ["claude-opus-4-8"]
        );
        // Another provider's ids, or nothing yet.
        assert!(older(&["us.anthropic.claude-opus-5-6-v1:0", "glm-5"]).is_empty());
        assert!(older(&[]).is_empty());
    }

    /// Anthropic's list says the line and the lifecycle, and only those count.
    #[test]
    fn an_anthropic_model_is_older_by_the_line_and_lifecycle_its_list_gives() {
        let m = |id: &str, line: Option<&str>, lifecycle: &str, at: &str| serde_json::json!({ "id": id, "line": line, "lifecycle": lifecycle, "created_at": at });
        let list = serde_json::json!({ "data": [
            m("claude-opus-5-6", Some("opus"), "active", "2026-09-21T00:00:00Z"),
            m("claude-opus-5-5", Some("opus"), "active", "2026-07-01T00:00:00Z"),
            m("claude-haiku-4-5", Some("haiku"), "deprecated", "2025-10-01T00:00:00Z"),
            // Newer, but on its way out: it doesn't make the active one older.
            m("claude-sonnet-5-6", Some("sonnet"), "active", "2026-09-01T00:00:00Z"),
            m("claude-sonnet-5-7", Some("sonnet"), "deprecated", "2026-10-01T00:00:00Z"),
            // No line: the id says "opus", which doesn't count.
            m("claude-opus-4-1", None, "active", "2025-08-01T00:00:00Z"),
        ] });
        let ids = |list: &serde_json::Value| -> Vec<String> {
            let mut models: Vec<ModelInfo> = (list["data"].as_array().unwrap().iter())
                .map(|m| ModelInfo::new(m["id"].as_str().unwrap(), "", 0, &[]))
                .collect();
            mark_older_anthropic(&mut models, list);
            (models.into_iter().filter(|m| m.older).map(|m| m.id)).collect()
        };
        assert_eq!(
            ids(&list),
            ["claude-opus-5-5", "claude-haiku-4-5", "claude-sonnet-5-7"]
        );
        // A list without these fields (an older API, a proxy) marks nothing.
        let bare =
            serde_json::json!({ "data": [{ "id": "claude-opus-5-6" }, { "id": "claude-opus-5" }] });
        assert!(ids(&bare).is_empty());
    }

    #[test]
    fn a_makers_words_are_one_plain_line_without_the_name() {
        let words = |text: &str, name: &str| maker_words(text, name);
        let is = |text: &str, name: &str, want: &str| {
            assert_eq!(words(text, name).as_deref(), Some(want), "{text:?}");
        };
        is(
            "Opus 5.6 · For complex work and everyday tasks",
            "Opus 5.6",
            "For complex work and everyday tasks",
        );
        is(
            "Our most capable and intuitive model.",
            "GPT-6.3 Astra",
            "Our most capable and intuitive model",
        );
        // Two sentences keep their stops; a part that only says a price isn't shown.
        is("Fast. Cheap to run.", "X", "Fast. Cheap to run.");
        is(
            "Haiku 5.5 · $1/$5 per Mtok · Quick answers",
            "Haiku 5.5",
            "Quick answers",
        );
        // Words that only start with the name are the words.
        is(
            "Opus Plan Mode: plans first",
            "Opus Plan Mode",
            "Opus Plan Mode: plans first",
        );
        // From outside: one line, nothing hidden or turned round, and not a page of it.
        is("For\n\nhard\twork", "X", "For hard work");
        is("Safe\u{202E}exe.\u{200B}gpj\u{7}", "X", "Safeexe.gpj");
        is(
            "<b>Bold</b> [link](https://example.com)",
            "X",
            "<b>Bold</b> [link](https://example.com)",
        );
        let long = words(&"very good at things, ".repeat(40), "X").unwrap();
        assert!(
            long.chars().count() <= MAKER_WORDS_MAX + 1 && long.ends_with('…'),
            "{long}"
        );
        assert!(words(&"a".repeat(5_000), "X").unwrap().chars().count() <= MAKER_WORDS_MAX + 1);
        for nothing in ["", "  \n ", "Opus 5.6 · ", "Opus 5.6 · $5", "\u{200B}", "…"] {
            assert_eq!(words(nothing, "Opus 5.6"), None, "{nothing:?}");
        }
    }

    /// A list kept by an older Trek has neither field, and one without them writes neither.
    #[test]
    fn a_models_words_and_mark_are_optional_where_it_is_kept() {
        let old = r#"{"id":"a","name":"A","efforts":[],"tier":0}"#;
        let m: ModelInfo = serde_json::from_str(old).unwrap();
        assert!(m.about.is_none() && !m.older);
        let kept = serde_json::to_string(&m).unwrap();
        assert!(!kept.contains("about") && !kept.contains("older"), "{kept}");
    }
}
