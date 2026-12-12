//! Remote model catalog (`models.json`). Lets us add/fix/hide models without a release.
//! Process-global on purpose: provider crates read it from their `capabilities()`.
//! shortcut: global state instead of plumbing a handle into every provider, upgrade if tests need isolation.

use std::collections::HashSet;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::{EffortMode, ModelCapabilities, ModelRef};

/// Highest `format` this build can read. Newer catalogs are rejected (cache is kept).
pub const CATALOG_FORMAT: u32 = 1;
pub const CATALOG_PROVIDERS: &[&str] = &["anthropic", "openai", "google", "gemini-api", "xai", "kimi"];
// Only levels preserved by both the UI and the provider request encoder are accepted.
fn thinking_levels(provider: &str, id: &str) -> &'static [&'static str] {
    match provider {
        "anthropic" => &["off", "low", "medium", "high", "xhigh", "max"],
        "openai" if matches!(id, "gpt-5.3-codex-spark" | "gpt-6.3-astra" | "gpt-6.2-astra" | "gpt-6.2-sol") => &["low", "medium", "high", "xhigh", "max"],
        "openai" => &["off", "low", "medium", "high", "xhigh", "max"],
        "google" if id.contains("-pro") => &["low", "medium", "high"],
        "google" => &["minimal", "low", "medium", "high"],
        "gemini-api" if matches!(id, "gemini-4-neon" | "gemini-4-hydrogen") =>
            &["low", "medium", "high", "xhigh"],
        "gemini-api" => &["low", "medium", "high"],
        "xai" => &["off", "low", "medium", "high", "xhigh"],
        "kimi" => &["off", "high"],
        _ => &[],
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogModel {
    pub provider: String,
    pub id: String,
    pub label: String,
    pub context_window: u32,
    pub preferred_window: u32,
    pub max_output: u32,
    pub thinking: Vec<String>,
    pub default_thinking: String,
    #[serde(default)]
    pub supports_fast: bool,
    #[serde(default = "yes")]
    pub supports_images: bool,
    /// Anthropic opt-in 1M context beta windows.
    #[serde(default, rename = "contextWindow1m")]
    pub context_window_1m: Option<u32>,
    #[serde(default, rename = "preferredWindow1m")]
    pub preferred_window_1m: Option<u32>,
    #[serde(default)]
    pub hidden: bool,
    /// Public API list price, USD per million tokens. Absent = unknown (never zero by default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pricing: Option<CatalogPricing>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PriceRates {
    pub input: f64,
    pub output: f64,
    #[serde(default)]
    pub cache_read: f64,
    #[serde(default)]
    pub cache_write: f64,
}

impl PriceRates {
    fn valid(&self) -> bool {
        [self.input, self.output, self.cache_read, self.cache_write].iter().all(|v| v.is_finite() && *v >= 0.0)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LongContextPricing {
    /// Rates switch when the prompt of one request exceeds this many tokens.
    pub above_tokens: u64,
    #[serde(flatten)]
    pub rates: PriceRates,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPricing {
    #[serde(flatten)]
    pub rates: PriceRates,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_context: Option<LongContextPricing>,
}

impl CatalogPricing {
    /// Rates for one request whose prompt (cache included) has `prompt_tokens` tokens.
    pub fn rates_for(&self, prompt_tokens: u64) -> PriceRates {
        match self.long_context {
            Some(long) if prompt_tokens > long.above_tokens => long.rates,
            _ => self.rates,
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Catalog {
    pub format: u32,
    pub models: Vec<CatalogModel>,
}

/// Parse + validate. Any problem rejects the whole catalog.
pub fn parse(json: &str) -> Result<Catalog, String> {
    let catalog: Catalog = serde_json::from_str(json).map_err(|e| format!("invalid json: {e}"))?;
    if catalog.format > CATALOG_FORMAT {
        return Err(format!("unsupported format {}", catalog.format));
    }
    let mut seen = HashSet::new();
    for m in &catalog.models {
        let name = format!("{}:{}", m.provider, m.id);
        if !CATALOG_PROVIDERS.contains(&m.provider.as_str()) {
            return Err(format!("{name}: unknown provider"));
        }
        if m.id.trim().is_empty() || m.label.trim().is_empty() {
            return Err(format!("{name}: empty id or label"));
        }
        if !seen.insert(name.clone()) {
            return Err(format!("{name}: duplicate"));
        }
        if m.context_window == 0 || m.max_output == 0 || m.preferred_window > m.context_window {
            return Err(format!("{name}: bad context/output windows"));
        }
        let allowed = thinking_levels(&m.provider, &m.id);
        if m.thinking.is_empty() || m.thinking.iter().any(|t| !allowed.contains(&t.as_str()))
        {
            return Err(format!("{name}: thinking levels unsupported by this provider adapter"));
        }
        if !m.thinking.contains(&m.default_thinking) {
            return Err(format!("{name}: defaultThinking not in thinking"));
        }
        if let Some(p) = &m.pricing {
            if !p.rates.valid() || p.long_context.is_some_and(|l| !l.rates.valid() || l.above_tokens == 0) {
                return Err(format!("{name}: bad pricing"));
            }
        }
        match (m.context_window_1m, m.preferred_window_1m) {
            (None, None) => {}
            (Some(c), Some(p)) if p <= c && c > 0 => {}
            _ => return Err(format!("{name}: bad 1m windows")),
        }
    }
    Ok(catalog)
}

const EMBEDDED_JSON: &str = include_str!("../../../models.json");

/// Catalog shipped inside the binary: the offline / first-launch baseline.
fn embedded() -> &'static Catalog {
    static EMBEDDED: OnceLock<Catalog> = OnceLock::new();
    EMBEDDED.get_or_init(|| parse(EMBEDDED_JSON).expect("embedded models.json must be valid"))
}

/// Remote wins on id, remote order first, then embedded models the remote does not mention.
/// Hidden models stay in the list (engine lookups); UIs filter them out.
pub fn merge(remote: &Catalog, embedded: &Catalog) -> Catalog {
    let mut models = remote.models.clone();
    models.extend(
        embedded
            .models
            .iter()
            .filter(|e| !remote.models.iter().any(|r| r.provider == e.provider && r.id == e.id))
            .cloned(),
    );
    Catalog { format: CATALOG_FORMAT, models }
}

static REMOTE: RwLock<Option<Catalog>> = RwLock::new(None);

/// Activate a validated remote catalog (`None` = back to embedded only).
pub fn set(remote: Option<Catalog>) {
    if let Ok(mut guard) = REMOTE.write() {
        *guard = remote;
    }
}

/// Single source of truth for every consumer (engine, desktop UI, phone UI).
pub fn current() -> Catalog {
    match REMOTE.read().ok().and_then(|g| g.clone()) {
        Some(remote) => merge(&remote, embedded()),
        None => embedded().clone(),
    }
}

/// Hidden models are still returned: existing conversations must keep working.
pub fn lookup(provider: &str, id: &str) -> Option<CatalogModel> {
    current().models.into_iter().find(|m| m.provider == provider && m.id == id)
}

/// List price of a catalog model, if the catalog knows it.
pub fn pricing(provider: &str, id: &str) -> Option<CatalogPricing> {
    lookup(provider, id).and_then(|m| m.pricing)
}

pub fn capabilities(model: &ModelRef, effort_mode: EffortMode) -> Option<ModelCapabilities> {
    let m = lookup(&model.provider, &model.name)?;
    let beta = match (model.use_1m_context_enabled(), m.context_window_1m, m.preferred_window_1m) {
        (true, Some(c), Some(p)) => Some((c, p)),
        _ => None,
    };
    let (context_window, preferred_window) = beta.unwrap_or((m.context_window, m.preferred_window));
    Some(ModelCapabilities {
        model: model.clone(),
        context_window,
        preferred_window,
        max_output_tokens: m.max_output,
        supports_thinking: true,
        visible_thinking: true,
        supports_tools: true,
        supports_images: m.supports_images,
        effort_mode,
    })
}

/// Cautious (context, preferred, max output) for a model nobody knows, per provider.
pub fn fallback_limits(provider: &str) -> (u32, u32, u32) {
    match provider {
        "anthropic" | "google" => (200_000, 180_000, 32_000),
        "openai" => (272_000, 240_000, 32_000),
        _ => (128_000, 115_000, 16_000),
    }
}

pub fn fallback_capabilities(model: &ModelRef, effort_mode: EffortMode) -> ModelCapabilities {
    let (context_window, preferred_window, max_output_tokens) = fallback_limits(&model.provider);
    ModelCapabilities {
        model: model.clone(),
        context_window,
        preferred_window,
        max_output_tokens,
        supports_thinking: true,
        visible_thinking: true,
        supports_tools: true,
        supports_images: true,
        effort_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(provider: &str, id: &str, label: &str, hidden: bool) -> String {
        let level = if provider == "kimi" { "high" } else { "low" };
        format!(
            r#"{{"provider":"{provider}","id":"{id}","label":"{label}","contextWindow":100,"preferredWindow":90,"maxOutput":10,"thinking":["off","{level}"],"defaultThinking":"{level}","hidden":{hidden}}}"#
        )
    }

    fn catalog(entries: &[String]) -> String {
        format!(r#"{{"format":1,"models":[{}]}}"#, entries.join(","))
    }

    fn one() -> String {
        catalog(&[entry("openai", "x", "X", false)])
    }

    #[test]
    fn embedded_catalog_is_valid() {
        assert!(!embedded().models.is_empty());
    }

    #[test]
    fn pricing_parses_switches_on_long_context_and_rejects_negative_rates() {
        let astra = embedded().models.iter().find(|m| m.id == "gpt-6.3-astra").and_then(|m| m.pricing).unwrap();
        assert_eq!(astra.rates_for(10_000).output, 40.0);
        assert_eq!(astra.rates_for(300_000).output, 60.0);
        let bad = entry("openai", "x", "X", false).replace("}", r#","pricing":{"input":-1,"output":2}}"#);
        assert!(parse(&catalog(&[bad])).unwrap_err().contains("bad pricing"));
    }

    #[test]
    fn gpt_6_2_and_6_3_catalog_requires_reasoning_and_uses_documented_windows() {
        for id in ["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra"] {
            let model = embedded().models.iter().find(|m| m.provider == "openai" && m.id == id).unwrap();
            assert_eq!(model.context_window, 1_050_000);
            assert_eq!(model.preferred_window, 922_000);
            assert_eq!(model.max_output, 128_000);
            assert!(model.supports_images);
            assert!(!model.thinking.iter().any(|level| level == "off"));
            let invalid = entry("openai", id, "test", false);
            assert!(parse(&catalog(&[invalid])).is_err());
        }
    }

    #[test]
    fn rejects_bad_catalogs() {
        assert!(parse("not json").is_err());
        assert!(parse(&one()).is_ok());
        assert!(parse(&one().replace("\"openai\"", "\"nope\"")).is_err());
        assert!(parse(&one().replace("\"defaultThinking\":\"low\"", "\"defaultThinking\":\"max\"")).is_err());
        assert!(parse(&one().replace("\"preferredWindow\":90", "\"preferredWindow\":900")).is_err());
        assert!(parse(&one().replace("\"format\":1", "\"format\":99")).is_err());
        assert!(parse(&one().replace("\"hidden\":false", "\"contextWindow1m\":5")).is_err());
        let dup = catalog(&[entry("openai", "x", "A", false), entry("openai", "x", "B", false)]);
        assert!(parse(&dup).is_err());
    }

    #[test]
    fn rejects_levels_that_adapters_would_silently_convert() {
        for (provider, id, rejected) in [
            ("kimi", "future", "low"),
            ("kimi", "future", "medium"),
            ("google", "future", "off"),
            ("google", "future-pro", "minimal"),
            ("xai", "future", "max"),
            ("anthropic", "future", "minimal"),
            ("openai", "future", "minimal"),
            ("openai", "gpt-5.3-codex-spark", "off"),
        ] {
            let mut value: serde_json::Value = serde_json::from_str(&one()).unwrap();
            let model = &mut value["models"][0];
            model["provider"] = provider.into();
            model["id"] = id.into();
            model["thinking"] = serde_json::json!([rejected]);
            model["defaultThinking"] = rejected.into();
            let error = parse(&value.to_string()).unwrap_err();
            assert!(error.contains("unsupported by this provider adapter"), "{provider}: {error}");
        }
    }

    #[test]
    fn accepts_supported_provider_levels() {
        for provider in CATALOG_PROVIDERS {
            let mut value: serde_json::Value = serde_json::from_str(&one()).unwrap();
            let model = &mut value["models"][0];
            let levels = thinking_levels(provider, "future");
            model["provider"] = (*provider).into();
            model["thinking"] = serde_json::json!(levels);
            model["defaultThinking"] = levels[0].into();
            assert!(parse(&value.to_string()).is_ok(), "{provider}");
        }
    }

    #[test]
    fn merge_remote_wins_adds_hides_and_orders() {
        let base = parse(&catalog(&[
            entry("openai", "a", "A built-in", false),
            entry("openai", "b", "B built-in", false),
            entry("kimi", "k", "K built-in", false),
        ]))
        .unwrap();
        let remote = parse(&catalog(&[
            entry("openai", "new", "New", false),
            entry("openai", "b", "B fixed", false),
            entry("kimi", "k", "K", true),
        ]))
        .unwrap();
        let merged = merge(&remote, &base);
        let ids: Vec<_> = merged.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["new", "b", "k", "a"]); // remote order first, then untouched built-ins
        assert_eq!(merged.models[1].label, "B fixed"); // remote wins
        assert!(merged.models[2].hidden); // hidden kept for the engine, UIs filter it
    }

    #[test]
    fn engine_lookup_uses_remote_then_embedded_then_fallback() {
        let remote = parse(&catalog(&[entry("openai", "brand-new", "N", true)])).unwrap();
        set(Some(remote));
        let caps = capabilities(&ModelRef::new("openai", "brand-new"), EffortMode::Tier).unwrap();
        assert_eq!((caps.context_window, caps.max_output_tokens), (100, 10)); // hidden still resolves
        assert!(capabilities(&ModelRef::new("openai", "gpt-5.5"), EffortMode::Tier).is_some()); // embedded kept
        assert!(capabilities(&ModelRef::new("openai", "unknown"), EffortMode::Tier).is_none());
        set(None);
        assert!(lookup("openai", "brand-new").is_none());
    }

    #[test]
    fn fallback_is_cautious_and_per_provider() {
        let anth = fallback_capabilities(&ModelRef::new("anthropic", "u"), EffortMode::Tier);
        let kimi = fallback_capabilities(&ModelRef::new("kimi", "u"), EffortMode::Flag);
        assert_eq!((anth.context_window, anth.max_output_tokens), (200_000, 32_000));
        assert_eq!((kimi.context_window, kimi.max_output_tokens), (128_000, 16_000));
    }
}
