//! Verlato's side of the shared `model-kit` crate, which calls the models: the prompts, the
//! deterministic [`mock`] and stub providers, and the extension hooks.

pub mod mock;

use serde_json::{Map, Value};

pub use model_kit::{
    canonical_hash, cli_agents, command_list, effective_model, github, http,
    is_provider_error_marker, litellm, ollama, plugin, process, FallbackProvider, LiteLlmProvider,
    OllamaProvider, OllamaSettings, PluginProvider, Provider, ProviderConfig, ProviderRequest,
    ProviderResponse, ToolExecutor, ToolFn, PROVIDER_ERROR_MARKERS,
};

/// Verlato, as `model-kit` sees it.
pub static VERLATO: model_kit::Product = model_kit::Product {
    tasks: &[
        "suggest",
        "infer-conventional",
        "derive-conventional",
        "draft-conventional",
    ],
    system_prompt: default_system_prompt,
    agent_output: |task| {
        match task {
        "classify" => {
            "Return exactly one line in the form kind/area/audience/semver. Do not include prose."
        }
        _ => {
            "Return only the release-note suggestion text. Do not include Markdown fences or commentary."
        }
    }
    },
    other: |name, config| {
        if name == "mock" {
            return Some(Box::new(mock::MockProvider));
        }
        // An unknown name gives the stub, for a fallback too: the rest of the chain still runs.
        Some(match crate::extensions::current().provider_factory(name) {
            Some(factory) => factory(config),
            None => Box::new(StubProvider),
        })
    },
    wrap: crate::extensions::hook_provider,
    ..model_kit::Product::new("Verlato", "verlato")
};

pub fn default_system_prompt(task: &str) -> &'static str {
    match task {
        "summarize" | "suggest" => {
            "You are Verlato. Write a useful release note with enough context for downstream consumers. \
             Use paragraphs or bullet points when they make the change clearer, but stay focused and avoid padding."
        }
        "infer-conventional" | "derive-conventional" | "draft-conventional" => {
            "You are Verlato. Infer or draft a conventional commit from the supplied evidence. \
             Return only strict JSON matching the requested schema."
        }
        _ => "You are Verlato. Return one line: kind/area/audience/semver.",
    }
}

pub fn messages_for_request(request: &ProviderRequest, task: &str) -> Value {
    model_kit::messages_for_request(&VERLATO, request, task)
}

/// Request, prompt, evidence and schema hashes.
pub fn request_audit(
    request: &ProviderRequest,
    provider: &str,
    model: &str,
    messages: &Value,
) -> Map<String, Value> {
    model_kit::request_audit(&VERLATO, request, provider, model, messages)
}

/// The provider `config` names, unless `mode` or `VERLATO_MODEL_PROVIDER` names another. An
/// unknown name gives the stub.
pub fn build_provider(config: &ProviderConfig, mode: Option<&str>) -> Box<dyn Provider> {
    build_provider_with(config, mode, None)
}

/// `build_provider(config, mode=..., suggest_model=...)`: an explicit `suggest_model` (even an
/// empty one) overrides the configured/env suggest model of Ollama, LiteLLM and plugin providers.
pub fn build_provider_with(
    config: &ProviderConfig,
    mode: Option<&str>,
    suggest_model: Option<&str>,
) -> Box<dyn Provider> {
    model_kit::build_provider_with(&VERLATO, config, mode, suggest_model)
        .unwrap_or_else(|_| Box::new(StubProvider))
}

pub struct StubProvider;

impl Provider for StubProvider {
    fn class_name(&self) -> &'static str {
        "StubProvider"
    }

    fn summarize(&self, _request: &ProviderRequest) -> ProviderResponse {
        ProviderResponse {
            content: String::new(),
            confidence: 0.4,
            model: "stub".into(),
            metadata: Map::new(),
            reasoning: String::new(),
        }
    }

    fn classify(&self, _request: &ProviderRequest) -> ProviderResponse {
        ProviderResponse {
            content: "[stub-classification] changed/general/external/patch".into(),
            confidence: 0.4,
            model: "stub".into(),
            metadata: Map::new(),
            reasoning: String::new(),
        }
    }
}

/// The model activity log: `[verlato:model] <body>` on stderr with `VERLATO_TRACE_MODEL_CALLS=1`,
/// and JSONL records at `VERLATO_MODEL_LOG_PATH`. The editor parses the stderr lines into its
/// activity view.
pub mod model_log {
    use super::VERLATO;
    pub use model_kit::model_log::{redact, stderr_lines};

    /// Append one line to `VERLATO_MODEL_LOG_PATH`.
    pub fn append_log_line(line: &str) {
        model_kit::model_log::append_log_line(&VERLATO, line);
    }

    /// `VERLATO_REDACT_MODEL_PAYLOADS`: on unless it is turned off.
    pub fn redaction_enabled() -> bool {
        model_kit::model_log::redaction_enabled(&VERLATO)
    }
}

/// Which source content a model may see (`VERLATO_MODEL_PRIVACY`), and the request record.
pub mod privacy {
    pub use model_kit::privacy::{
        can_send_raw_patches, can_send_raw_patches_for_config, contains_raw_patch_markers,
        estimate_token_count, model_request_record, normalize_model_privacy, DEFAULT_MODEL_PRIVACY,
        OMITTED_PATCH_EVIDENCE,
    };

    /// Remote-patch opt-in > CLI > `VERLATO_MODEL_PRIVACY` > config.
    pub fn resolve_model_privacy(
        configured: Option<&str>,
        requested: Option<&str>,
        allow_remote_patches: bool,
    ) -> String {
        model_kit::privacy::resolve_model_privacy(
            &super::VERLATO,
            configured,
            requested,
            allow_remote_patches,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_unknown_fallback_does_not_replace_the_chain() {
        let config = |fallbacks: Value| {
            ProviderConfig::from_raw(&json!({
                "provider": {"name": "mock", "fallbacks": fallbacks}
            }))
        };
        let request = ProviderRequest::default();
        let alone = build_provider(&config(json!([])), Some("mock")).classify(&request);
        let chain = build_provider(&config(json!([{"name": "no-such-provider"}])), Some("mock"));
        assert_eq!(chain.class_name(), "FallbackProvider");
        assert_eq!(chain.classify(&request).content, alone.content);
    }
}
