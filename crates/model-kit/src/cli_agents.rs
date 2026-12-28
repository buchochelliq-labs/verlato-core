//! Locally authenticated CLI agents as providers:
//! Codex CLI (`codex exec`) and Claude Code (`claude --print`).

use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

use crate::model_log;
use crate::plugin::format_g;
use crate::process::{run_command, which, Env, Output, RunError};
use crate::pyjson::{self, py_len};
use crate::{Product, Provider, ProviderRequest, ProviderResponse};

const DEFAULT_CLI_AGENT_TIMEOUT_SECONDS: f64 = 120.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Agent {
    Codex,
    ClaudeCode,
}

impl Agent {
    fn provider(self) -> &'static str {
        match self {
            Agent::Codex => "codex-cli",
            Agent::ClaudeCode => "claude-code",
        }
    }

    fn display(self) -> &'static str {
        match self {
            Agent::Codex => "Codex CLI",
            Agent::ClaudeCode => "Claude Code",
        }
    }

    fn event(self) -> &'static str {
        match self {
            Agent::Codex => "codex_cli",
            Agent::ClaudeCode => "claude_code",
        }
    }
}

pub struct CliAgentProvider {
    product: &'static Product,
    agent: Agent,
    command: String,
    model: String,
    timeout_seconds: f64,
}

fn first_text(value: Option<String>, configured: Option<String>) -> Option<String> {
    value
        .or(configured)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

impl CliAgentProvider {
    pub fn new(
        product: &'static Product,
        agent: Agent,
        model: Option<String>,
        timeout_seconds: Option<f64>,
    ) -> Self {
        let (command_env, model_env, timeout_env, default_command) = match agent {
            Agent::Codex => (
                "CODEX_COMMAND",
                "CODEX_MODEL",
                "CODEX_TIMEOUT_SECONDS",
                "codex",
            ),
            Agent::ClaudeCode => (
                "CLAUDE_COMMAND",
                "CLAUDE_MODEL",
                "CLAUDE_TIMEOUT_SECONDS",
                "claude",
            ),
        };
        let timeout_seconds = match product.env(timeout_env) {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse().ok(),
            _ => None,
        }
        .or(timeout_seconds)
        .unwrap_or(DEFAULT_CLI_AGENT_TIMEOUT_SECONDS);
        CliAgentProvider {
            product,
            agent,
            command: product
                .env(command_env)
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| default_command.into()),
            model: first_text(product.env(model_env), model).unwrap_or_else(|| "default".into()),
            timeout_seconds,
        }
    }

    fn trace(&self, message: &str) {
        model_log::emit(
            self.product,
            message,
            self.agent.event(),
            Map::from_iter([
                ("provider".to_owned(), json!(self.agent.provider())),
                ("model".to_owned(), json!(self.model)),
            ]),
            false,
        );
    }

    fn prompt(&self, task: &str, request: &ProviderRequest) -> String {
        let output = if !request.response_format.is_null() {
            "Return only JSON matching the requested schema. Do not include Markdown fences or commentary."
        } else {
            (self.product.agent_output)(task)
        };
        format!(
            "You are {} running through {}. Use only the supplied prompt and evidence. \
             Do not edit files or run tools.\n{output}\n\n\
             Task: {task}\n\
             Prompt:\n{}\n\n\
             Evidence JSON:\n{}",
            self.product.name,
            self.agent.display(),
            request.prompt,
            pyjson::dumps(&request.evidence, pyjson::DEFAULT_SORTED),
        )
    }

    fn run(
        &self,
        args: &[String],
        input: Option<&str>,
        prompt_chars: Option<usize>,
    ) -> Result<(Output, i64), RunError> {
        let prompt_detail = prompt_chars
            .map(|chars| format!(" prompt_chars={chars}"))
            .unwrap_or_default();
        self.trace(&format!(
            "post provider={} task=agent command={} model={}{prompt_detail} timeout_seconds={}",
            self.agent.provider(),
            self.command,
            self.model,
            format_g(self.timeout_seconds),
        ));
        let start = Instant::now();
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
        let output = run_command(
            args,
            input,
            &cwd,
            Env::Inherit,
            Duration::from_secs_f64(self.timeout_seconds),
        )?;
        let elapsed_ms = start.elapsed().as_millis() as i64;
        self.trace(&format!(
            "response provider={} returncode={} stdout_chars={} stderr_chars={} elapsed_ms={elapsed_ms}",
            self.agent.provider(),
            output.code,
            py_len(&output.stdout),
            py_len(&output.stderr),
        ));
        Ok((output, elapsed_ms))
    }

    fn invoke(&self, task: &str, request: &ProviderRequest) -> ProviderResponse {
        let provider = self.agent.provider();
        let label = format!("{provider}:{}", self.model);
        let Some(executable) = which(&self.command) else {
            return ProviderResponse::error(
                format!(
                    "[{provider}-unavailable] command not found: {}",
                    self.command
                ),
                label,
                Map::new(),
            );
        };
        let executable = executable.to_string_lossy().into_owned();
        let prompt = self.prompt(task, request);
        let model_args = |args: &mut Vec<String>| {
            if self.model != "default" {
                args.extend(["--model".to_owned(), self.model.clone()]);
            }
        };
        let (result, output_file) = match self.agent {
            Agent::Codex => {
                let dir = match temp_dir(self.product.id) {
                    Ok(dir) => dir,
                    Err(error) => {
                        return ProviderResponse::error(
                            format!("[{provider}-error] command failed (-1): {error}"),
                            label,
                            Map::new(),
                        )
                    }
                };
                let output_path = dir.join("last-message.txt");
                let mut args: Vec<String> = [
                    executable.as_str(),
                    "exec",
                    "--sandbox",
                    "read-only",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    // Its events are the only place where it says how many tokens it used.
                    "--json",
                    "--output-last-message",
                ]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
                args.push(output_path.to_string_lossy().into_owned());
                model_args(&mut args);
                args.push("-".into());
                let result = self.run(&args, Some(&prompt), Some(py_len(&prompt)));
                let content = std::fs::read_to_string(&output_path).ok();
                let _ = std::fs::remove_dir_all(&dir);
                (result, content)
            }
            Agent::ClaudeCode => {
                let mut args: Vec<String> = [
                    executable.as_str(),
                    // A question needs no tools, and describing them takes most of the tokens.
                    // `--tools` takes all that follows it up to the next option, so the prompt
                    // must not come straight after it.
                    "--tools",
                    "",
                    // Without this it connects to every MCP server that the person has set up.
                    "--strict-mcp-config",
                    "--print",
                    "--output-format",
                    "json",
                    "--max-turns",
                    "1",
                    "--permission-mode",
                    "plan",
                ]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
                model_args(&mut args);
                args.push(prompt.clone());
                (self.run(&args, None, None), None)
            }
        };
        let (output, elapsed_ms) = match result {
            Ok(result) => result,
            Err(RunError::Timeout(_)) => {
                return ProviderResponse::error(
                    format!(
                        "[{provider}-timeout] command exceeded {}s",
                        format_g(self.timeout_seconds)
                    ),
                    label,
                    Map::from_iter([
                        (
                            "elapsed_ms".to_owned(),
                            json!((self.timeout_seconds * 1000.0) as i64),
                        ),
                        ("task".to_owned(), json!(task)),
                        ("timeout".to_owned(), json!(true)),
                    ]),
                )
            }
            Err(RunError::Start(error)) => {
                return ProviderResponse::error(
                    format!("[{provider}-error] command failed (-1): {error}"),
                    label,
                    Map::new(),
                )
            }
        };
        if output.code != 0 {
            // With `--json`, Codex writes the reason to stdout, and only hints to stderr.
            let reason = match self.agent {
                Agent::Codex => codex_error(&output.stdout),
                Agent::ClaudeCode => None,
            };
            let raw = match &reason {
                Some(reason) => reason,
                None if output.stderr.is_empty() => &output.stdout,
                None => &output.stderr,
            };
            let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let compact = if compact.is_empty() {
                "no error output".to_owned()
            } else {
                compact.chars().take(500).collect()
            };
            let hint = match self.agent {
                Agent::ClaudeCode if is_too_old(raw) => {
                    ". Update Claude Code: this version cannot turn off its tools and MCP servers"
                }
                _ => "",
            };
            return ProviderResponse::error(
                format!(
                    "[{provider}-error] command failed ({}): {compact}{hint}",
                    output.code
                ),
                label,
                Map::from_iter([
                    ("elapsed_ms".to_owned(), json!(elapsed_ms)),
                    ("task".to_owned(), json!(task)),
                    ("returncode".to_owned(), json!(output.code)),
                ]),
            );
        }
        let content = match self.agent {
            Agent::Codex => output_file
                .or_else(|| codex_message(&output.stdout))
                .unwrap_or_else(|| output.stdout.clone()),
            Agent::ClaudeCode => Some(parse_claude_json_result(&output.stdout))
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| output.stdout.trim().to_owned()),
        };
        let content = content.trim().to_owned();
        let mut metadata = Map::from_iter([
            ("elapsed_ms".to_owned(), json!(elapsed_ms)),
            ("task".to_owned(), json!(task)),
        ]);
        metadata.extend(match self.agent {
            Agent::Codex => codex_tokens(&output.stdout),
            Agent::ClaudeCode => claude_tokens(&output.stdout),
        });
        if content.is_empty() {
            return ProviderResponse::error(
                format!("[{provider}-empty] no content"),
                label,
                metadata,
            );
        }
        ProviderResponse {
            content,
            confidence: 0.75,
            model: label,
            metadata,
            reasoning: String::new(),
        }
    }
}

fn temp_dir(id: &str) -> std::io::Result<std::path::PathBuf> {
    let base = std::env::temp_dir();
    for attempt in 0..100u32 {
        let dir = base.join(format!(
            "{id}-codex-{}-{}-{attempt}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::other(
        "unable to create a temporary directory",
    ))
}

/// Whether Claude Code refused an option that turns off its tools or MCP servers.
fn is_too_old(error: &str) -> bool {
    error.contains("unknown option")
        && ["--tools", "--strict-mcp-config"]
            .iter()
            .any(|option| error.contains(option))
}

fn parse_claude_json_result(stdout: &str) -> String {
    let Ok(Value::Object(parsed)) = serde_json::from_str::<Value>(stdout) else {
        return String::new();
    };
    ["result", "response", "content", "message"]
        .iter()
        .find_map(|key| {
            parsed
                .get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

/// The token counts as metadata. `cached` is the part of `sent` that was read from or
/// written to a cache. If the program did not give both `sent` and `received`, the counts
/// are left out, so that nobody takes them for zero.
fn token_metadata(
    sent: Option<u64>,
    cached: Option<u64>,
    received: Option<u64>,
) -> Map<String, Value> {
    let (Some(sent), Some(received)) = (sent, received) else {
        return Map::new();
    };
    let mut counts = Map::from_iter([
        ("prompt_tokens".to_owned(), json!(sent)),
        ("completion_tokens".to_owned(), json!(received)),
    ]);
    if let Some(cached) = cached {
        counts.insert("cached_tokens".to_owned(), json!(cached));
    }
    counts
}

/// The sum of the counts that are there, or none if there is none.
fn sum(usage: &Value, names: [&str; 2]) -> Option<u64> {
    let counts = names.iter().filter_map(|name| usage[*name].as_u64());
    counts.reduce(u64::saturating_add)
}

/// Claude Code counts cached tokens apart from `input_tokens`.
fn claude_tokens(stdout: &str) -> Map<String, Value> {
    let parsed: Value = serde_json::from_str(stdout).unwrap_or_default();
    let usage = &parsed["usage"];
    let cached = sum(
        usage,
        ["cache_read_input_tokens", "cache_creation_input_tokens"],
    );
    let sent = usage["input_tokens"].as_u64();
    let sent = sent.map(|sent| sent.saturating_add(cached.unwrap_or(0)));
    token_metadata(sent, cached, usage["output_tokens"].as_u64())
}

/// Codex counts cached tokens in `input_tokens` too.
fn codex_tokens(stdout: &str) -> Map<String, Value> {
    let events = codex_events(stdout);
    let usage = events
        .iter()
        .rev()
        .find(|event| event["type"] == "turn.completed")
        .map(|event| &event["usage"]);
    let Some(usage) = usage else {
        return Map::new();
    };
    let cached = sum(usage, ["cached_input_tokens", "cache_write_input_tokens"]);
    token_metadata(
        usage["input_tokens"].as_u64(),
        cached,
        usage["output_tokens"].as_u64(),
    )
}

/// The events that `codex exec --json` writes, one on each line.
fn codex_events(stdout: &str) -> Vec<Value> {
    let events = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok());
    events.filter(Value::is_object).collect()
}

/// Codex's last message, if it wrote no file with it.
fn codex_message(stdout: &str) -> Option<String> {
    let events = codex_events(stdout);
    let mut items = events.iter().rev().map(|event| &event["item"]);
    let message = items.find(|item| item["type"] == "agent_message")?;
    message["text"].as_str().map(str::to_owned)
}

/// Why Codex failed. Its warnings are items, so they are not taken for the reason.
fn codex_error(stdout: &str) -> Option<String> {
    let events = codex_events(stdout);
    let reason = |event: &Value| {
        let message = match event["type"].as_str()? {
            "turn.failed" => &event["error"]["message"],
            "error" => &event["message"],
            _ => return None,
        };
        message.as_str().map(str::to_owned)
    };
    let mut reasons = events.iter().rev().filter_map(reason);
    reasons.find(|reason| !reason.trim().is_empty())
}

impl Provider for CliAgentProvider {
    fn class_name(&self) -> &'static str {
        match self.agent {
            Agent::Codex => "CodexCliProvider",
            Agent::ClaudeCode => "ClaudeCodeProvider",
        }
    }

    fn model(&self) -> Option<String> {
        Some(self.model.clone())
    }

    fn summarize(&self, request: &ProviderRequest) -> ProviderResponse {
        self.invoke(self.product.agent_task(&request.task), request)
    }

    fn classify(&self, request: &ProviderRequest) -> ProviderResponse {
        self.invoke("classify", request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_json_results() {
        assert_eq!(
            parse_claude_json_result(r#"{"result": " Fixes paging. "}"#),
            "Fixes paging."
        );
        assert_eq!(parse_claude_json_result("not json"), "");
    }

    fn counts(sent: u64, cached: u64, received: u64) -> Map<String, Value> {
        token_metadata(Some(sent), Some(cached), Some(received))
    }

    #[test]
    fn claude_s_cached_tokens_are_added_to_what_was_sent() {
        let said = r#"{"result": "ok", "usage": {"input_tokens": 2, "output_tokens": 4,
            "cache_read_input_tokens": 649, "cache_creation_input_tokens": 2447}}"#;
        assert_eq!(claude_tokens(said), counts(3098, 3096, 4));
        let plain = r#"{"usage": {"input_tokens": 2, "output_tokens": 4}}"#;
        assert_eq!(claude_tokens(plain), token_metadata(Some(2), None, Some(4)));
        for unknown in [
            "not json",
            r#"{"result": "ok"}"#,
            r#"{"usage": {"input_tokens": 2}}"#,
        ] {
            assert!(claude_tokens(unknown).is_empty(), "{unknown}");
        }
    }

    // As `codex exec --json` 0.180.0 wrote it.
    const EVENTS: &str = r#"{"type":"thread.started","thread_id":"t"}
{"type":"item.completed","item":{"id":"item_0","type":"error","message":"A warning."}}
{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Fixes paging."}}
{"type":"turn.completed","usage":{"input_tokens":1200,"cached_input_tokens":1000,"cache_write_input_tokens":0,"output_tokens":30,"reasoning_output_tokens":10}}
"#;

    #[test]
    fn codex_s_events_give_its_tokens_and_its_message() {
        assert_eq!(codex_tokens(EVENTS), counts(1200, 1000, 30));
        assert_eq!(codex_message(EVENTS).as_deref(), Some("Fixes paging."));
        assert_eq!(codex_error(EVENTS), None);
        for other in ["", "Fixes paging.", r#"{"type":"turn.completed"}"#] {
            assert!(codex_tokens(other).is_empty(), "{other}");
            assert_eq!(codex_message(other), None);
        }
    }

    #[test]
    fn codex_s_reason_is_read_from_its_events() {
        let failed = r#"{"type":"item.completed","item":{"type":"error","message":"A warning."}}
{"type":"error","message":"no such model"}
{"type":"turn.failed","error":{"message":"no such model"}}"#;
        assert_eq!(codex_error(failed).as_deref(), Some("no such model"));
        assert_eq!(codex_error("error: unexpected argument"), None);
    }
}
