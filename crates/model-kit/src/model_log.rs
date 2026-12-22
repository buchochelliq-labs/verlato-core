//! OpenTelemetry-style model activity logs for a [`Product`]:
//! `[<product>:model] <body>` on stderr when its `TRACE_MODEL_CALLS` setting is `1`, and JSONL
//! records at its `MODEL_LOG_PATH`.

use regex::{Captures, Regex};
use serde_json::{json, Map, Value};
use std::io::Write as _;
use std::sync::{Mutex, OnceLock};

use crate::{pyjson, Product};

const REDACTION_TEXT: &str = "[REDACTED]";

fn lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn timestamp() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.6f+00:00")
        .to_string()
}

/// Emit one model log record to the configured sinks. `event` becomes `<product>.model.<event>`.
pub fn emit(
    product: &Product,
    body: &str,
    event: &str,
    attributes: Map<String, Value>,
    error: bool,
) {
    let to_stderr = product.env("TRACE_MODEL_CALLS").as_deref() == Some("1");
    let path = product.env("MODEL_LOG_PATH").filter(|p| !p.is_empty());
    if !to_stderr && path.is_none() {
        return;
    }
    let _guard = lock().lock().unwrap_or_else(|e| e.into_inner());
    if to_stderr {
        eprintln!("[{}:model] {body}", product.id);
    }
    if let Some(path) = path {
        let now = timestamp();
        let record = json!({
            "Timestamp": now,
            "ObservedTimestamp": now,
            "SeverityText": if error { "ERROR" } else { "INFO" },
            "SeverityNumber": if error { 17 } else { 9 },
            "Body": body,
            "Resource": {"service.name": product.id},
            "InstrumentationScope": {"name": format!("{}.providers", product.id), "version": "0.1.0"},
            "Attributes": attributes,
            "EventName": format!("{}.model.{event}", product.id),
        });
        let path = std::path::PathBuf::from(path);
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "{}", pyjson::dumps(&record, pyjson::DEFAULT_SORTED));
        }
    }
}

fn patterns() -> &'static Vec<Regex> {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9_]{20,}\b",
            r"\bgithub_pat_[A-Za-z0-9_]{20,}\b",
            r"(?i)\b(bearer\s+)[A-Za-z0-9._~+/=-]{16,}",
            r#"(?i)\b(api[_-]?key|token|secret|password|authorization)\s*[:=]\s*['"]?[^'"\s]+"#,
            r"(?m)^([A-Z0-9_]*(?:TOKEN|SECRET|PASSWORD|API_KEY|AUTH)[A-Z0-9_]*\s*=\s*).+$",
            r"\b[A-Fa-f0-9]{40,}\b",
            r"\b[A-Za-z0-9+/]{48,}={0,2}\b",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("redaction pattern"))
        .collect()
    })
}

fn replacement(found: &Captures) -> String {
    if let Some(prefix) = found.get(1).filter(|m| !m.as_str().is_empty()) {
        return format!("{}{REDACTION_TEXT}", prefix.as_str());
    }
    let text = &found[0];
    if let Some((key, _)) = text.split_once(':') {
        return format!("{key}: {REDACTION_TEXT}");
    }
    if let Some((key, _)) = text.split_once('=') {
        return format!("{key}={REDACTION_TEXT}");
    }
    REDACTION_TEXT.into()
}

/// Write lines to stderr together (Python `print_stderr_lines`).
pub fn stderr_lines(lines: &[String]) {
    let _guard = lock().lock().unwrap_or_else(|e| e.into_inner());
    let stderr = std::io::stderr();
    let mut handle = stderr.lock();
    for line in lines {
        let _ = writeln!(handle, "{line}");
    }
}

/// Append one line to the product's `MODEL_LOG_PATH`.
pub fn append_log_line(product: &Product, line: &str) {
    let Some(path) = product.env("MODEL_LOG_PATH").filter(|p| !p.is_empty()) else {
        return;
    };
    let _guard = lock().lock().unwrap_or_else(|e| e.into_inner());
    let path = std::path::PathBuf::from(path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// Redact secrets from a model payload (ports `redact_model_payload`).
pub fn redact(value: &str) -> (String, bool) {
    let mut redacted = value.to_owned();
    for pattern in patterns() {
        redacted = pattern.replace_all(&redacted, replacement).into_owned();
    }
    let changed = redacted != value;
    (redacted, changed)
}

/// Whether secrets are taken out of logged payloads: yes, unless `REDACT_MODEL_PAYLOADS` is off.
pub fn redaction_enabled(product: &Product) -> bool {
    match product.env("REDACT_MODEL_PAYLOADS") {
        None => true,
        Some(raw) => !matches!(
            raw.trim().to_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_like_python() {
        // Expected values are the Python implementation's output.
        assert_eq!(redact("token=abc123").0, "token[REDACTED]");
        assert_eq!(
            redact("Authorization: Bearer abcdefghijklmnopqrstuvwxyz").0,
            "Authorization[REDACTED] [REDACTED]"
        );
        assert_eq!(
            redact(&format!("GH_TOKEN=ghp_{}", "a".repeat(30))).0,
            "GH_TOKEN=[REDACTED]"
        );
        assert!(!redact("plain words").1);
    }
}
