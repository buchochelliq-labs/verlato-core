//! Calls local and remote models for a product: Ollama, LiteLLM and anything that speaks the
//! OpenAI chat format, GitHub Models, the Claude Code and Codex CLIs, an external command, and
//! fallback chains of those. It also holds the [`privacy`] modes, the audit record of each
//! request and the model activity log ([`model_log`]).
//!
//! It has no prompts of its own. A [`Product`] says who is calling and what to tell the model.
//!
//! ```no_run
//! use model_kit::{build_provider, Product, ProviderConfig, ProviderRequest};
//!
//! static PRODUCT: Product = Product {
//!     system_prompt: |_task| "You sort letters. Answer with one word.",
//!     agent_output: |_task| "Answer with one word.",
//!     ..Product::new("Sorter", "sorter")
//! };
//!
//! let config = ProviderConfig {
//!     name: "ollama".into(),
//!     model: Some("gemma4:latest".into()),
//!     ..Default::default()
//! };
//! let provider = build_provider(&PRODUCT, &config, None)?;
//! let answer = provider.summarize(&ProviderRequest {
//!     task: "sort".into(),
//!     prompt: "Dear Sir or Madam".into(),
//!     ..Default::default()
//! });
//! if answer.failed() {
//!     eprintln!("{}", answer.content);
//! }
//! # Ok::<(), model_kit::UnknownProvider>(())
//! ```

pub mod cli_agents;
mod config;
pub mod github;
pub mod http;
pub mod litellm;
pub mod model_log;
pub mod ollama;
pub mod plugin;
pub mod privacy;
pub mod process;
mod product;
pub mod pyjson;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub use config::{
    build_provider, build_provider_with, command_list, ProviderConfig, UnknownProvider,
};
pub use litellm::LiteLlmProvider;
pub use ollama::{OllamaProvider, OllamaSettings};
pub use plugin::PluginProvider;
pub use product::Product;

#[derive(Debug, Clone, Default)]
pub struct ProviderRequest {
    pub task: String,
    pub prompt: String,
    pub evidence: Value,
    pub response_format: Value,
    pub metadata: Map<String, Value>,
    /// Ollama-format tool definitions the model may call (tool-retrieval suggestions).
    pub tools: Vec<Value>,
    /// Runs a tool call: `Ok(result)` or `Err(str(exception))`.
    pub tool_executor: Option<ToolExecutor>,
    pub max_tool_rounds: usize,
}

/// A tool call handler: `Ok(result)` or `Err(str(exception))`.
pub type ToolFn = dyn Fn(&str, &Map<String, Value>) -> Result<Value, String> + Send + Sync;

/// Executes one model tool call (Python `ProviderRequest.tool_executor`).
#[derive(Clone)]
pub struct ToolExecutor(pub std::sync::Arc<ToolFn>);

impl std::fmt::Debug for ToolExecutor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ToolExecutor")
    }
}

#[derive(Debug, Clone)]
pub struct ProviderResponse {
    pub content: String,
    pub confidence: f64,
    pub model: String,
    pub metadata: Map<String, Value>,
    pub reasoning: String,
}

impl ProviderResponse {
    pub fn error(content: String, model: String, metadata: Map<String, Value>) -> Self {
        ProviderResponse {
            content,
            confidence: 0.0,
            model,
            metadata,
            reasoning: String::new(),
        }
    }

    /// Whether this is a failure rather than an answer. The reason is in `content`.
    pub fn failed(&self) -> bool {
        self.confidence == 0.0
            && (self.content.is_empty() || is_provider_error_marker(&self.content, false))
    }
}

/// A model that can be called. `summarize` asks for text and `classify` for a label.
pub trait Provider: Send + Sync {
    fn summarize(&self, request: &ProviderRequest) -> ProviderResponse;
    fn classify(&self, request: &ProviderRequest) -> ProviderResponse;

    /// The provider's `model` attribute, when it has one (Python `getattr(provider, "model")`).
    fn model(&self) -> Option<String> {
        None
    }

    /// The provider's `suggest_model` attribute, when it has one.
    fn suggest_model(&self) -> Option<String> {
        None
    }

    /// `provider.model_for_task(task)`, for providers that route tasks to models.
    fn model_for_task(&self, _task: &str) -> Option<String> {
        None
    }

    /// The Python class name, used where Python falls back to `provider.__class__.__name__`.
    fn class_name(&self) -> &'static str;

    /// The Ollama connection and option attributes, for health checks
    /// (`endpoint`, `timeout_seconds`, `num_ctx`, ... and the effective suggest `num_predict`
    /// for `request`). Only the Ollama provider has them.
    fn ollama_attributes(&self, _request: &ProviderRequest) -> Option<Map<String, Value>> {
        None
    }
}

/// `_provider_effective_model`: the model a task would use.
pub fn effective_model(provider: &dyn Provider, task: &str) -> String {
    provider
        .model_for_task(task)
        .filter(|m| !m.is_empty())
        .or_else(|| provider.model().map(|m| m.trim().to_owned()))
        .unwrap_or_default()
}

/// Error markers the providers put at the start of `content` when a call failed.
pub const PROVIDER_ERROR_MARKERS: &[&str] = &[
    "[github-copilot-",
    "[ollama-",
    "[codex-cli-",
    "[claude-code-",
    "[litellm-",
    "[plugin-",
    "[fallback-",
];

pub fn is_provider_error_marker(content: &str, include_stub: bool) -> bool {
    let lowered = content.trim().to_lowercase();
    PROVIDER_ERROR_MARKERS
        .iter()
        .any(|marker| lowered.starts_with(marker))
        || (include_stub && lowered.starts_with("[stub-"))
}

fn sha256_hex(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// The SHA-256 of the value as canonical JSON (sorted keys, no spaces).
pub fn canonical_hash(value: &Value) -> String {
    sha256_hex(&pyjson::dumps(value, pyjson::CANONICAL))
}

/// The system prompt of `product` for `task`, then the request's prompt.
pub fn messages_for_request(product: &Product, request: &ProviderRequest, task: &str) -> Value {
    json!([
        {"role": "system", "content": (product.system_prompt)(task)},
        {"role": "user", "content": request.prompt},
    ])
}

/// Ports `provider_request_audit`: request, prompt, evidence and schema hashes.
pub fn request_audit(
    product: &Product,
    request: &ProviderRequest,
    provider: &str,
    model: &str,
    messages: &Value,
) -> Map<String, Value> {
    let prompt_hash = canonical_hash(&json!({"prompt": request.prompt, "messages": messages}));
    let evidence_hash = canonical_hash(&request.evidence);
    let schema_hash = canonical_hash(&request.response_format);
    let request_hash = canonical_hash(&json!({
        "schema": format!("{}.model_request.v1", product.id),
        "provider": provider,
        "model": model,
        "task": request.task,
        "prompt_hash": prompt_hash,
        "evidence_hash": evidence_hash,
        "schema_hash": schema_hash,
    }));
    let mut audit = Map::new();
    audit.insert("request_hash".into(), json!(request_hash));
    audit.insert("prompt_hash".into(), json!(prompt_hash));
    audit.insert("evidence_hash".into(), json!(evidence_hash));
    audit.insert("schema_hash".into(), json!(schema_hash));
    audit
}

/// Explicit provider chain (ports `FallbackProvider`).
pub struct FallbackProvider {
    pub(crate) providers: Vec<Box<dyn Provider>>,
}

impl FallbackProvider {
    fn invoke(&self, call: impl Fn(&dyn Provider) -> ProviderResponse) -> ProviderResponse {
        let mut attempts = Vec::new();
        let mut last: Option<ProviderResponse> = None;
        for (index, provider) in self.providers.iter().enumerate() {
            let response = call(provider.as_ref());
            let failed = is_fallback_failure(&response.content);
            attempts.push(json!({"index": index + 1, "model": response.model, "failed": failed}));
            if !response.content.trim().is_empty() && !failed {
                let mut response = response;
                response
                    .metadata
                    .insert("fallback_attempts".into(), json!(attempts));
                response
                    .metadata
                    .insert("fallback_selected_index".into(), json!(index + 1));
                return response;
            }
            last = Some(response);
        }
        match last {
            Some(mut response) => {
                response
                    .metadata
                    .insert("fallback_attempts".into(), json!(attempts));
                response
            }
            None => ProviderResponse::error(
                "[fallback-unavailable] no providers configured".into(),
                "fallback-chain".into(),
                Map::from_iter([("fallback_attempts".to_owned(), json!(attempts))]),
            ),
        }
    }
}

fn is_fallback_failure(content: &str) -> bool {
    is_provider_error_marker(content, true)
}

impl Provider for FallbackProvider {
    fn class_name(&self) -> &'static str {
        "FallbackProvider"
    }

    fn model(&self) -> Option<String> {
        Some("fallback-chain".into())
    }

    fn summarize(&self, request: &ProviderRequest) -> ProviderResponse {
        self.invoke(|p| p.summarize(request))
    }

    fn classify(&self, request: &ProviderRequest) -> ProviderResponse {
        self.invoke(|p| p.classify(request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST: Product = Product::new("Test", "test");

    #[test]
    fn audit_hashes_use_python_canonical_json() {
        let request = ProviderRequest {
            task: "summarize".into(),
            prompt: "Prompt é".into(),
            evidence: json!({"b": 1, "a": [0.5]}),
            ..Default::default()
        };
        let messages = messages_for_request(&TEST, &request, "summarize");
        let audit = request_audit(&TEST, &request, "litellm", "m", &messages);
        // sha256('{"a":[0.5],"b":1}'), as computed by Python's canonical_json.
        assert_eq!(
            audit["evidence_hash"],
            json!(sha256_hex("{\"a\":[0.5],\"b\":1}"))
        );
        assert_eq!(audit["schema_hash"], json!(sha256_hex("null")));
    }
}
