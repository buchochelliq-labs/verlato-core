//! How much source content a model may see, and the audit record of each request.
//!
//! | Mode | Source content goes to |
//! |---|---|
//! | `metadata-only` (the default) | no model |
//! | `local-summary-then-ai` | local models only, fallbacks included |
//! | `trusted-provider-patch` | the configured model, wherever it runs |

use serde_json::{json, Value};

use crate::pyjson::{self, py_len};
use crate::{sha256_hex, Product};

pub const DEFAULT_MODEL_PRIVACY: &str = "metadata-only";
const MODEL_PRIVACY_CHOICES: &[&str] = &[
    "metadata-only",
    "local-summary-then-ai",
    "trusted-provider-patch",
];
pub const OMITTED_PATCH_EVIDENCE: &[&str] = &[
    "raw patch text",
    "patch excerpts",
    "representative diff hunks",
];
const RAW_PATCH_FIELDS: &[&str] = &[
    "patch",
    "patch_excerpt",
    "representative_hunks",
    "hunks",
    "diff_hunks",
];
const RAW_PATCH_MARKERS: &[&str] = &["diff --git", "\n@@", "@@ ", "\n+++", "\n---"];

pub fn normalize_model_privacy(value: &str) -> String {
    let normalized = value.trim().to_lowercase();
    if MODEL_PRIVACY_CHOICES.contains(&normalized.as_str()) {
        normalized
    } else {
        DEFAULT_MODEL_PRIVACY.into()
    }
}

/// The mode to use: the opt-in to remote patches, then what the user asked for, then the
/// product's `MODEL_PRIVACY` setting, then its settings file.
pub fn resolve_model_privacy(
    product: &Product,
    configured: Option<&str>,
    requested: Option<&str>,
    allow_remote_patches: bool,
) -> String {
    if allow_remote_patches {
        return "trusted-provider-patch".into();
    }
    let env = product.env("MODEL_PRIVACY");
    let chosen = [requested, env.as_deref(), configured]
        .into_iter()
        .flatten()
        .find(|v| !v.is_empty())
        .unwrap_or(DEFAULT_MODEL_PRIVACY);
    normalize_model_privacy(chosen)
}

fn stable_json_hash(value: &Value) -> String {
    sha256_hex(&pyjson::dumps(value, pyjson::COMPACT_SORTED_ASCII))
}

/// A rough count: four characters to a token.
pub fn estimate_token_count(chars: usize) -> usize {
    chars.div_ceil(4)
}

/// Whether any field or text in `value` looks like source content.
pub fn contains_raw_patch_markers(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(key, item)| {
            RAW_PATCH_FIELDS.contains(&key.as_str()) || contains_raw_patch_markers(item)
        }),
        Value::Array(items) => items.iter().any(contains_raw_patch_markers),
        Value::String(text) => RAW_PATCH_MARKERS.iter().any(|marker| text.contains(marker)),
        _ => false,
    }
}

fn sorted_unique(values: &[&str]) -> Vec<String> {
    let mut values: Vec<String> = values.iter().map(|v| (*v).to_owned()).collect();
    values.sort();
    values.dedup();
    values
}

/// The audit record of a request: what was sent, by hash and size, and what was left out.
#[allow(clippy::too_many_arguments)]
pub fn model_request_record(
    task: &str,
    provider: Option<&str>,
    privacy_mode: &str,
    prompt: &str,
    evidence: &Value,
    raw_patch_chars_available: usize,
    raw_patch_chars_sent: usize,
    omitted_fields: &[&str],
    omission_reasons: &[&str],
) -> Value {
    let privacy = normalize_model_privacy(privacy_mode);
    let prompt_hash = sha256_hex(prompt);
    let evidence_hash = stable_json_hash(evidence);
    let evidence_chars = py_len(&pyjson::dumps(evidence, pyjson::DEFAULT_SORTED));
    let prompt_chars = py_len(prompt);
    json!({
        "task": task,
        "provider": provider.filter(|p| !p.is_empty()).unwrap_or("configured"),
        "model": null,
        "privacy_mode": privacy,
        "request_hash": stable_json_hash(&json!({
            "task": task,
            "provider": provider,
            "model": null,
            "privacy_mode": privacy,
            "prompt_hash": prompt_hash,
            "evidence_hash": evidence_hash,
        })),
        "prompt_hash": prompt_hash,
        "evidence_hash": evidence_hash,
        "prompt_chars": prompt_chars,
        "evidence_chars": evidence_chars,
        "estimated_tokens": estimate_token_count(prompt_chars + evidence_chars),
        "raw_patch_chars_available": raw_patch_chars_available,
        "raw_patch_chars_sent": raw_patch_chars_sent,
        "omitted_fields": sorted_unique(omitted_fields),
        "omission_reasons": sorted_unique(omission_reasons),
        "contains_raw_patch_markers": contains_raw_patch_markers(&json!({"prompt": prompt, "evidence": evidence})),
    })
}

const LOCAL_PATCH_PROVIDERS: &[&str] = &["ollama", "local", "stub", "mock"];

/// `can_send_raw_patches`: whether a privacy mode lets this provider see source content.
pub fn can_send_raw_patches(provider_mode: &str, privacy_mode: &str) -> bool {
    match normalize_model_privacy(privacy_mode).as_str() {
        "local-summary-then-ai" => {
            LOCAL_PATCH_PROVIDERS.contains(&provider_mode.trim().to_lowercase().as_str())
        }
        "trusted-provider-patch" => true,
        _ => false,
    }
}

/// `_can_send_raw_patches_for_config`: local-only modes require every provider in the chain
/// (fallbacks included) to be local.
pub fn can_send_raw_patches_for_config(
    config: &crate::ProviderConfig,
    provider_mode: Option<&str>,
    privacy_mode: &str,
) -> bool {
    let mode = provider_mode
        .filter(|m| !m.is_empty())
        .unwrap_or(&config.name)
        .to_owned();
    if !can_send_raw_patches(&mode, privacy_mode) {
        return false;
    }
    if normalize_model_privacy(privacy_mode) != "local-summary-then-ai" {
        return true;
    }
    config.fallbacks.iter().all(|fallback| {
        let name = fallback
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        can_send_raw_patches(&name, privacy_mode)
    })
}
