//! The providers of the copilot and their models, as the desktop program lists them
//! (`apps/desktop/src/data/aiModels.ts`).

use bondsmith_ai::{AiSettings, ModelInfo, ProviderKind, is_cli_default_model_sentinel};

/// Stands for the model that a command line program takes by itself.
pub const DEFAULT: &str = "__cli_default__";
/// Stands for a name that is typed.
pub const CUSTOM: &str = "__custom__";

pub const ALL: [(ProviderKind, &str, &str); 7] = [
    (ProviderKind::ClaudeCli, "Claude Subscription CLI", "Pro / Max / Team via the local claude program"),
    (ProviderKind::CodexCli, "ChatGPT / Codex CLI", "Plus / Pro / Team via the local codex program"),
    (ProviderKind::GeminiCli, "Gemini CLI", "Google AI Pro / Ultra via the local gemini program"),
    (ProviderKind::OllamaLocal, "Ollama (Local Offline)", "Runs entirely on this computer"),
    (ProviderKind::AnthropicApi, "Anthropic API", "Your own API key, direct HTTPS"),
    (ProviderKind::OpenAiCompatibleApi, "OpenAI / OpenRouter / Custom", "Any OpenAI-compatible endpoint"),
    (ProviderKind::GeminiApi, "Google Gemini API", "Your own API key, direct HTTPS"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub label: String,
    pub badge: String,
    pub about: String,
}

type Row = (&'static str, &'static str, &'static str, &'static str);

const fn m(id: &'static str, label: &'static str, badge: &'static str, about: &'static str) -> Row {
    (id, label, badge, about)
}

const CLAUDE: [Row; 12] = [
    m(
        "claude-sonnet-5-5",
        "Claude Sonnet 5.5",
        "Recommended",
        "Pinned 5.5: fast & reliable for chemistry & NMR",
    ),
    m(
        "claude-opus-5-5",
        "Claude Opus 5.5",
        "5.5 Flagship",
        "Pinned 5.5: deep synthesis without 5.6 science warnings",
    ),
    m("claude-haiku-5-5", "Claude Haiku 5.5", "5.5 Fast", "Pinned 5.5: quick structure & annotation edits"),
    m("claude-fable-5-2", "Claude Fable 5.2", "5.2", "Pinned 5.2: creative schematic & visual synthesis"),
    m("claude-mythos-5-2[1m]", "Claude Mythos 5.2 (1M)", "5.2 · 1M", "Pinned 5.2 with 1M context window"),
    m(
        "claude-opus-5",
        "Claude Opus 5",
        "5 Series",
        "Pinned 5 series: deep chemistry reasoning without 5.6 warnings",
    ),
    m(
        "claude-sonnet-5",
        "Claude Sonnet 5",
        "5 Series",
        "Pinned 5 series: balanced chemistry & NMR reasoning",
    ),
    m("claude-haiku-5", "Claude Haiku 5", "5 Fast", "Pinned 5 series: fast structure & annotation edits"),
    m(
        "claude-opus-5-6",
        "Claude Opus 5.6",
        "5.6",
        "Pinned 5.6 flagship (may trigger stricter bio/chem warnings)",
    ),
    m("claude-sonnet-5-6", "Claude Sonnet 5.6", "5.6", "Pinned 5.6 (may trigger stricter bio/chem warnings)"),
    m("claude-opus-4-6", "Claude Opus 4.6", "4.6", "Legacy pinned 4.6 flagship"),
    m("claude-sonnet-4-6", "Claude Sonnet 4.6", "4.6", "Legacy pinned 4.6"),
];

const ALIASES: [Row; 3] = [
    m("sonnet", "Claude Sonnet (latest alias)", "Alias", "Whatever is newest"),
    m("opus", "Claude Opus (latest alias)", "Alias", "Whatever is newest"),
    m("haiku", "Claude Haiku (latest alias)", "Alias", "Whatever is newest"),
];

const CODEX: [Row; 11] = [
    m("gpt-6.3-astra", "GPT-6.3 Astra", "Flagship", "Highest-craft scientific & visual reasoning"),
    m("gpt-6.2-astra", "GPT-6.2 Astra", "", "Balanced Astra reasoning"),
    m("gpt-6.2-sol", "GPT-6.2 Sol", "", "Fast Sol 6.2 reasoning"),
    m("gpt-6.1-terra", "GPT-6.1 Terra", "", "Fast high-throughput model"),
    m("gpt-6.1-sol", "GPT-6.1 Sol", "", "Balanced Sol 6.1 model"),
    m("gpt-6-astra", "GPT-6 Astra", "", "GPT-6 series flagship"),
    m("gpt-6-sol", "GPT-6 Sol", "", "GPT-6 series balanced"),
    m("gpt-6-luna", "GPT-6 Luna", "", "GPT-6 lightweight model"),
    m("gpt-5.4", "GPT-5.4", "", "General-purpose GPT-5.4 Codex model"),
    m("gpt-5.4-mini", "GPT-5.4 Mini", "", "Lightweight GPT-5.4 model"),
    m("gpt-5.3-codex", "GPT-5.3 Codex", "", "Pinned GPT-5.3 Codex model"),
];

const GEMINI: [Row; 7] = [
    m("gemini-4-neon", "Gemini 4 Neon", "4 Series", "High-speed Gemini 4 reasoning"),
    m("gemini-4-carbon", "Gemini 4 Carbon", "4 Series", "Deep Gemini 4 reasoning"),
    m("gemini-3.8-flash", "Gemini 3.8 Flash", "Fast", "Fast Gemini 3.8 model"),
    m("gemini-3.1-pro-preview", "Gemini 3.1 Pro Preview", "Pro", "Gemini 3.1 Pro preview"),
    m("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite", "", "Lightweight low-latency model"),
    m("gemini-2.5-pro", "Gemini 2.5 Pro", "Pro", "Strongest 2.5 reasoning"),
    m("gemini-2.5-flash", "Gemini 2.5 Flash", "Fast", "Low-latency 2.5 chemistry edits"),
];

const OLLAMA: [Row; 4] = [
    m("qwen2.5:14b", "qwen2.5:14b", "Local", "Air-gap 14B local model"),
    m("qwen2.5:7b", "qwen2.5:7b", "Fast", "Lightweight local model"),
    m("llama3.3", "llama3.3", "Local", "Meta Llama 3.3 local"),
    m("deepseek-r1:14b", "deepseek-r1:14b", "Reason", "Local reasoning model"),
];

#[must_use]
pub fn title(kind: ProviderKind) -> &'static str {
    ALL.iter().find(|a| a.0 == kind).map_or("", |a| a.1)
}

#[must_use]
pub fn short(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::ClaudeCli => "Claude",
        ProviderKind::CodexCli => "Codex",
        ProviderKind::GeminiCli => "Gemini",
        ProviderKind::OllamaLocal => "Ollama",
        ProviderKind::AnthropicApi => "Anthropic",
        ProviderKind::OpenAiCompatibleApi => "OpenAI",
        ProviderKind::GeminiApi => "Gemini API",
    }
}

/// It works through a program with a sign-in of its own.
#[must_use]
pub fn is_cli(kind: ProviderKind) -> bool {
    matches!(kind, ProviderKind::ClaudeCli | ProviderKind::CodexCli | ProviderKind::GeminiCli)
}

#[must_use]
pub fn has_key(kind: ProviderKind) -> bool {
    matches!(kind, ProviderKind::AnthropicApi | ProviderKind::OpenAiCompatibleApi | ProviderKind::GeminiApi)
}

#[must_use]
pub fn has_url(kind: ProviderKind) -> bool {
    matches!(kind, ProviderKind::OpenAiCompatibleApi | ProviderKind::OllamaLocal)
}

#[must_use]
pub fn url(kind: ProviderKind, s: &AiSettings) -> &str {
    match kind {
        ProviderKind::OpenAiCompatibleApi => &s.openai_base_url,
        ProviderKind::OllamaLocal => &s.ollama_base_url,
        _ => "",
    }
}

/// What is asked stays on this computer.
#[must_use]
pub fn stays_here(kind: ProviderKind, s: &AiSettings) -> bool {
    let rest = url(kind, s).trim();
    let rest = rest.strip_prefix("http://").or_else(|| rest.strip_prefix("https://")).unwrap_or("");
    let host = rest.split('/').next().unwrap_or("");
    let bare = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()));
    matches!(bare.map_or(host, |b| b.0), "127.0.0.1" | "localhost" | "[::1]")
}

/// The model that is set, or empty.
#[must_use]
pub fn saved(kind: ProviderKind, s: &AiSettings) -> &str {
    match kind {
        ProviderKind::ClaudeCli => s.claude_cli_model.as_deref().unwrap_or(""),
        ProviderKind::CodexCli => s.codex_cli_model.as_deref().unwrap_or(""),
        ProviderKind::GeminiCli => s.gemini_cli_model.as_deref().unwrap_or(""),
        ProviderKind::AnthropicApi => &s.anthropic_model,
        ProviderKind::OpenAiCompatibleApi => &s.openai_model,
        ProviderKind::GeminiApi => &s.gemini_model,
        ProviderKind::OllamaLocal => &s.ollama_model,
    }
}

/// The name of it for people.
#[must_use]
pub fn shown(kind: ProviderKind, s: &AiSettings) -> &str {
    match saved(kind, s) {
        "" => "CLI default",
        id => id,
    }
}

/// Use this model with this provider.
///
/// # Errors
/// The name cannot be one of a model.
pub fn set(kind: ProviderKind, model: &str, s: &mut AiSettings) -> Result<(), String> {
    let named = if is_cli_default_model_sentinel(model) {
        None
    } else {
        Some(bondsmith_ai::validate_model_name(model).map_err(|e| e.to_string())?)
    };
    let (slot, direct) = match kind {
        ProviderKind::ClaudeCli => (Some(&mut s.claude_cli_model), None),
        ProviderKind::CodexCli => (Some(&mut s.codex_cli_model), None),
        ProviderKind::GeminiCli => (Some(&mut s.gemini_cli_model), None),
        ProviderKind::AnthropicApi => (None, Some(&mut s.anthropic_model)),
        ProviderKind::OpenAiCompatibleApi => (None, Some(&mut s.openai_model)),
        ProviderKind::GeminiApi => (None, Some(&mut s.gemini_model)),
        ProviderKind::OllamaLocal => (None, Some(&mut s.ollama_model)),
    };
    match (slot, direct, named) {
        (Some(slot), _, named) => *slot = named,
        (_, Some(slot), Some(named)) => *slot = named,
        _ => {}
    }
    Ok(())
}

/// What to choose from: the list above, and what was found on this computer or at the provider.
#[must_use]
pub fn choices(kind: ProviderKind, live: &[ModelInfo], found: &[String]) -> Vec<Model> {
    let lists: &[&[Row]] = match kind {
        ProviderKind::ClaudeCli => &[&CLAUDE, &ALIASES],
        ProviderKind::AnthropicApi => &[&CLAUDE],
        ProviderKind::CodexCli | ProviderKind::OpenAiCompatibleApi => &[&CODEX],
        ProviderKind::GeminiCli | ProviderKind::GeminiApi => &[&GEMINI],
        ProviderKind::OllamaLocal => &[&OLLAMA],
    };
    let model = |id: &str, label: &str, badge: &str, about: &str| Model {
        id: id.into(),
        label: label.into(),
        badge: badge.into(),
        about: about.into(),
    };
    let mut all: Vec<Model> =
        lists.iter().flat_map(|l| l.iter()).map(|r| model(r.0, r.1, r.2, r.3)).collect();
    let local = kind == ProviderKind::OllamaLocal;
    for (i, id) in found.iter().map(|f| f.trim()).filter(|f| !is_cli_default_model_sentinel(f)).enumerate() {
        if local {
            // What is installed can be used at once, so it comes first.
            all.retain(|a| a.id != id);
            all.insert(i.min(all.len()), model(id, id, "Installed", "Found in Ollama on this computer"));
        } else if !all.iter().any(|a| a.id == id) {
            all.push(model(id, id, "Detected", ""));
        }
    }
    for l in live.iter().filter(|l| !is_cli_default_model_sentinel(&l.id)) {
        if !all.iter().any(|a| a.id == l.id) {
            let badge = if l.local {
                "Local"
            } else if l.supports_vision {
                "Vision"
            } else {
                ""
            };
            all.push(model(&l.id, if l.label.is_empty() { &l.id } else { &l.label }, badge, ""));
        }
    }
    if is_cli(kind) {
        all.push(model(DEFAULT, "CLI default", "", "The model that the program itself is set to"));
    }
    all.push(model(CUSTOM, "Custom model ID...", "", "Any exact name of a model"));
    all
}

/// The desktop program has a note for these.
#[must_use]
pub fn is_56(kind: ProviderKind, model: &str) -> bool {
    matches!(kind, ProviderKind::ClaudeCli | ProviderKind::AnthropicApi)
        && (matches!(model, "opus" | "sonnet")
            || model.starts_with("claude-opus-5-6")
            || model.starts_with("claude-sonnet-5-6"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_installed_comes_first_and_only_once() {
        let all = choices(ProviderKind::OllamaLocal, &[], &["mine:1b".into(), "llama3.3".into()]);
        let ids: Vec<_> = all.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["mine:1b", "llama3.3", "qwen2.5:14b", "qwen2.5:7b", "deepseek-r1:14b", CUSTOM]);
    }

    #[test]
    fn only_addresses_of_this_computer_stay_here() {
        let mut s = AiSettings::default();
        let kind = ProviderKind::OpenAiCompatibleApi;
        for (at, here) in [
            ("http://localhost:1234/v1", true),
            ("http://127.0.0.1:1234", true),
            ("http://[::1]:8080/v1", true),
            ("https://api.openai.com/v1", false),
            ("http://localhost.evil.com/v1", false),
            ("https://127.0.0.1@evil.com/", false),
        ] {
            s.openai_base_url = at.into();
            assert_eq!(stays_here(kind, &s), here, "{at}");
        }
        assert!(stays_here(ProviderKind::OllamaLocal, &s) && !stays_here(ProviderKind::ClaudeCli, &s));
    }

    #[test]
    fn a_model_is_set_where_it_belongs() {
        let mut s = AiSettings::default();
        set(ProviderKind::ClaudeCli, DEFAULT, &mut s).unwrap();
        assert_eq!(
            (s.claude_cli_model.as_deref(), shown(ProviderKind::ClaudeCli, &s)),
            (None, "CLI default")
        );
        set(ProviderKind::OllamaLocal, "a:1b", &mut s).unwrap();
        assert_eq!(s.ollama_model, "a:1b");
        assert!(set(ProviderKind::ClaudeCli, "--danger", &mut s).is_err());
    }
}
