//! Which provider to call, from a product's settings and environment variables.

use serde_json::{Map, Value};

use crate::{
    cli_agents, github, FallbackProvider, LiteLlmProvider, OllamaProvider, OllamaSettings,
    PluginProvider, Product, Provider,
};

#[derive(Debug, Clone, Default)]
pub struct ProviderConfig {
    pub name: String,
    pub model: Option<String>,
    pub suggest_model: Option<String>,
    pub endpoint: Option<String>,
    pub api_key_env: Option<String>,
    pub timeout_seconds: Option<f64>,
    pub keep_alive: Option<String>,
    pub num_ctx: Option<i64>,
    pub num_predict: Option<i64>,
    pub summary_num_predict: Option<i64>,
    pub classify_num_predict: Option<i64>,
    pub suggest_num_predict: Option<i64>,
    pub suggest_think: Option<bool>,
    pub plugin_manifest: Map<String, Value>,
    pub plugin_command: Vec<String>,
    pub plugin_config: Map<String, Value>,
    pub plugin_env: Vec<String>,
    pub fallbacks: Vec<Map<String, Value>>,
}

fn optional_text(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
        Some(Value::Bool(false)) => None,
        Some(other) => Some(other.to_string().trim().to_owned()).filter(|s| !s.is_empty()),
    }
}

/// Python `shlex.split` (POSIX mode) for configured command lines.
pub fn command_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .filter(|part| !part.trim().is_empty())
            .collect(),
        Some(Value::String(text)) => shlex::split(text).unwrap_or_default(),
        _ => Vec::new(),
    }
}

impl ProviderConfig {
    /// The `provider` block of a product's settings file.
    pub fn from_raw(raw: &Value) -> ProviderConfig {
        let empty = Map::new();
        let provider = raw
            .get("provider")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let mut config = ProviderConfig {
            name: "ollama".into(),
            model: Some("gemma4:latest".into()),
            keep_alive: Some("10m".into()),
            suggest_think: Some(false),
            ..Default::default()
        };
        if provider.is_empty() {
            return config;
        }
        config.name = optional_text(provider.get("name")).unwrap_or_else(|| config.name.clone());
        config.model = optional_text(provider.get("model"));
        config.suggest_model = optional_text(provider.get("suggest_model"));
        config.endpoint = optional_text(provider.get("endpoint"));
        config.api_key_env = optional_text(provider.get("api_key_env"));
        config.timeout_seconds = provider.get("timeout_seconds").and_then(Value::as_f64);
        if let Some(keep_alive) = provider.get("keep_alive") {
            config.keep_alive = match keep_alive {
                Value::Null => None,
                Value::String(s) => Some(s.trim().to_owned()),
                other => Some(other.to_string()),
            };
        }
        let int = |key: &str| provider.get(key).and_then(Value::as_i64);
        config.num_ctx = int("num_ctx");
        config.num_predict = int("num_predict");
        config.summary_num_predict = int("summary_num_predict");
        config.classify_num_predict = int("classify_num_predict");
        config.suggest_num_predict = int("suggest_num_predict");
        if let Some(think) = provider.get("suggest_think") {
            config.suggest_think = match think {
                Value::Null => None,
                Value::Bool(b) => Some(*b),
                other => Some(truthy(other)),
            };
        }
        config.plugin_manifest = provider
            .get("plugin_manifest")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        config.plugin_command = command_list(
            provider
                .get("plugin_command")
                .filter(|v| !v.is_null())
                .or_else(|| provider.get("command")),
        );
        config.plugin_config = provider
            .get("plugin_config")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        config.plugin_env = provider
            .get("plugin_env")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| optional_text(Some(v)))
                    .collect()
            })
            .unwrap_or_default();
        config.fallbacks = provider
            .get("fallbacks")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_object().cloned())
                    .collect()
            })
            .unwrap_or_default();
        config
    }

    /// A fallback entry layered over the primary config (ports `_provider_config_from_mapping`).
    fn fallback(&self, raw: &Map<String, Value>) -> ProviderConfig {
        let text_or = |key: &str, default: &Option<String>| {
            if raw.contains_key(key) {
                optional_text(raw.get(key))
            } else {
                default.clone()
            }
        };
        ProviderConfig {
            name: optional_text(raw.get("name")).unwrap_or_else(|| self.name.clone()),
            model: text_or("model", &self.model),
            suggest_model: text_or("suggest_model", &self.suggest_model),
            endpoint: text_or("endpoint", &self.endpoint),
            api_key_env: text_or("api_key_env", &self.api_key_env),
            timeout_seconds: raw
                .get("timeout_seconds")
                .and_then(Value::as_f64)
                .or(self.timeout_seconds),
            keep_alive: self.keep_alive.clone(),
            num_ctx: self.num_ctx,
            num_predict: self.num_predict,
            summary_num_predict: self.summary_num_predict,
            classify_num_predict: self.classify_num_predict,
            suggest_num_predict: self.suggest_num_predict,
            suggest_think: self.suggest_think,
            plugin_manifest: raw
                .get("plugin_manifest")
                .and_then(Value::as_object)
                .filter(|m| !m.is_empty())
                .cloned()
                .unwrap_or_else(|| self.plugin_manifest.clone()),
            plugin_command: if raw.contains_key("plugin_command") || raw.contains_key("command") {
                command_list(raw.get("plugin_command").or_else(|| raw.get("command")))
            } else {
                self.plugin_command.clone()
            },
            plugin_config: raw
                .get("plugin_config")
                .and_then(Value::as_object)
                .filter(|m| !m.is_empty())
                .cloned()
                .unwrap_or_else(|| self.plugin_config.clone()),
            plugin_env: raw
                .get("plugin_env")
                .and_then(Value::as_array)
                .filter(|items| !items.is_empty())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|v| optional_text(Some(v)))
                        .collect()
                })
                .unwrap_or_else(|| self.plugin_env.clone()),
            fallbacks: Vec::new(),
        }
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn env_float(product: &Product, name: &str, fallback: Option<f64>) -> Option<f64> {
    match product.env(name) {
        Some(raw) if !raw.trim().is_empty() => raw.trim().parse().ok().or(fallback),
        _ => fallback,
    }
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// The provider mode a config entry selects (CLI/env override first, as in `_build_single_provider`).
fn selected_mode(product: &Product, config: &ProviderConfig, mode: Option<&str>) -> String {
    mode.map(str::to_owned)
        .filter(|m| !m.is_empty())
        .or_else(|| product.env("MODEL_PROVIDER").filter(|m| !m.is_empty()))
        .unwrap_or_else(|| config.name.clone())
        .to_lowercase()
}

/// A provider name that neither this crate nor the product knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownProvider(pub String);

impl std::fmt::Display for UnknownProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "there is no model provider called {:?}", self.0)
    }
}

impl std::error::Error for UnknownProvider {}

/// The provider that `mode`, the product's `MODEL_PROVIDER` setting or `config` names, in that
/// order, followed by the fallbacks in `config`.
pub fn build_provider(
    product: &'static Product,
    config: &ProviderConfig,
    mode: Option<&str>,
) -> Result<Box<dyn Provider>, UnknownProvider> {
    build_provider_with(product, config, mode, None)
}

/// The same with an explicit `suggest_model`. Even an empty one overrides the configured suggest
/// model of the Ollama, LiteLLM and plugin providers.
pub fn build_provider_with(
    product: &'static Product,
    config: &ProviderConfig,
    mode: Option<&str>,
    suggest_model: Option<&str>,
) -> Result<Box<dyn Provider>, UnknownProvider> {
    let primary = build_wrapped(product, config, mode, suggest_model)?;
    if config.fallbacks.is_empty() {
        return Ok(primary);
    }
    let mut providers = vec![primary];
    for raw in &config.fallbacks {
        providers.push(build_wrapped(
            product,
            &config.fallback(raw),
            None,
            suggest_model,
        )?);
    }
    Ok(Box::new(FallbackProvider { providers }))
}

fn build_wrapped(
    product: &'static Product,
    config: &ProviderConfig,
    mode: Option<&str>,
    suggest_override: Option<&str>,
) -> Result<Box<dyn Provider>, UnknownProvider> {
    let name = selected_mode(product, config, mode);
    let provider = build_single(product, config, mode, suggest_override)?;
    Ok((product.wrap)(&name, provider))
}

fn build_single(
    product: &'static Product,
    config: &ProviderConfig,
    mode: Option<&str>,
    suggest_override: Option<&str>,
) -> Result<Box<dyn Provider>, UnknownProvider> {
    let override_or = |env: Option<String>, configured: &Option<String>| match suggest_override {
        Some(explicit) => normalize_optional(Some(explicit.to_owned())),
        None => match env {
            Some(raw) => normalize_optional(Some(raw)),
            None => normalize_optional(configured.clone()),
        },
    };
    let mode = selected_mode(product, config, mode);
    let named = |names: &[&str]| names.contains(&config.name.to_lowercase().as_str());
    let provider: Box<dyn Provider> = match mode.as_str() {
        "plugin" | "external-plugin" | "model-plugin" => {
            let command = match product.env("PLUGIN_COMMAND") {
                Some(raw) if !raw.trim().is_empty() => shlex::split(&raw).unwrap_or_default(),
                _ => config.plugin_command.clone(),
            };
            let env_names = match product.env("PLUGIN_ENV") {
                Some(raw) => raw
                    .split(',')
                    .map(|p| p.trim().to_owned())
                    .filter(|p| !p.is_empty())
                    .collect(),
                None => config.plugin_env.clone(),
            };
            let model = product
                .env("PLUGIN_MODEL")
                .filter(|m| !m.is_empty())
                .or_else(|| {
                    named(&["plugin", "external-plugin", "model-plugin"])
                        .then(|| config.model.clone())
                        .flatten()
                });
            let suggest_model =
                override_or(product.env("PLUGIN_SUGGEST_MODEL"), &config.suggest_model);
            Box::new(PluginProvider::new(
                product,
                &config.plugin_manifest,
                command,
                config.plugin_config.clone(),
                env_names,
                model,
                suggest_model,
                env_float(product, "PLUGIN_TIMEOUT_SECONDS", config.timeout_seconds),
            ))
        }
        "litellm" | "lite-llm" => {
            let model = product
                .env("LITELLM_MODEL")
                .filter(|m| !m.is_empty())
                .or_else(|| {
                    named(&["litellm", "lite-llm"])
                        .then(|| config.model.clone())
                        .flatten()
                });
            let suggest_model =
                override_or(product.env("LITELLM_SUGGEST_MODEL"), &config.suggest_model);
            Box::new(LiteLlmProvider::new(
                product,
                product
                    .env("LITELLM_ENDPOINT")
                    .or_else(|| config.endpoint.clone()),
                model,
                suggest_model,
                product
                    .env("LITELLM_API_KEY_ENV")
                    .or_else(|| config.api_key_env.clone()),
                env_float(product, "LITELLM_TIMEOUT_SECONDS", config.timeout_seconds),
                config.num_predict,
            ))
        }
        "github-copilot" | "github" | "copilot" => Box::new(github::GitHubModelsProvider::new(
            product,
            product
                .env("GITHUB_MODELS_ENDPOINT")
                .or_else(|| config.endpoint.clone()),
            product.env("GITHUB_MODEL").or_else(|| config.model.clone()),
        )),
        "codex-cli" | "codex" => Box::new(cli_agents::CliAgentProvider::new(
            product,
            cli_agents::Agent::Codex,
            config.model.clone(),
            env_float(product, "CODEX_TIMEOUT_SECONDS", config.timeout_seconds),
        )),
        "claude-code" | "claude" => Box::new(cli_agents::CliAgentProvider::new(
            product,
            cli_agents::Agent::ClaudeCode,
            config.model.clone(),
            env_float(product, "CLAUDE_TIMEOUT_SECONDS", config.timeout_seconds),
        )),
        "ollama" | "local" => {
            let env_flag = |name: &str| {
                matches!(
                    product
                        .env(name)
                        .unwrap_or_default()
                        .trim()
                        .to_lowercase()
                        .as_str(),
                    "1" | "true" | "yes" | "on"
                )
            };
            let env_int = |name: &str, fallback: Option<i64>| match product.env(name) {
                Some(raw) if !raw.trim().is_empty() => raw.trim().parse().ok().or(fallback),
                _ => fallback,
            };
            let suggest_model =
                override_or(product.env("OLLAMA_SUGGEST_MODEL"), &config.suggest_model);
            Box::new(OllamaProvider::new(
                product,
                OllamaSettings {
                    endpoint: product
                        .env("OLLAMA_ENDPOINT")
                        .or_else(|| config.endpoint.clone()),
                    model: product.env("OLLAMA_MODEL").or_else(|| config.model.clone()),
                    suggest_model,
                    timeout_seconds: env_float(
                        product,
                        "OLLAMA_TIMEOUT_SECONDS",
                        config.timeout_seconds,
                    )
                    .or(Some(15.0)),
                    stream: env_flag("OLLAMA_STREAM"),
                    keep_alive: product
                        .env("OLLAMA_KEEP_ALIVE")
                        .or_else(|| config.keep_alive.clone()),
                    num_ctx: env_int("OLLAMA_NUM_CTX", config.num_ctx),
                    num_predict: env_int("OLLAMA_NUM_PREDICT", config.num_predict),
                    summary_num_predict: env_int(
                        "OLLAMA_SUMMARY_NUM_PREDICT",
                        config.summary_num_predict,
                    ),
                    classify_num_predict: env_int(
                        "OLLAMA_CLASSIFY_NUM_PREDICT",
                        config.classify_num_predict,
                    ),
                    suggest_num_predict: env_int(
                        "OLLAMA_SUGGEST_NUM_PREDICT",
                        config.suggest_num_predict,
                    ),
                    suggest_think: match product.env("OLLAMA_SUGGEST_THINK") {
                        Some(raw) if !raw.trim().is_empty() => Some(matches!(
                            raw.trim().to_lowercase().as_str(),
                            "1" | "true" | "yes" | "on"
                        )),
                        _ => config.suggest_think,
                    },
                },
            ))
        }
        other => {
            return (product.other)(other, config).ok_or_else(|| UnknownProvider(other.to_owned()))
        }
    };
    Ok(provider)
}
