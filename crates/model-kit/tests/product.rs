//! `model-kit` used by a product that is not Verlato, through its public API only.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;

use model_kit::privacy::{can_send_raw_patches, model_request_record, resolve_model_privacy};
use model_kit::{
    build_provider, Product, Provider, ProviderConfig, ProviderRequest, ProviderResponse,
    UnknownProvider,
};
use serde_json::{json, Value};

static SORTER: Product = Product {
    tasks: &["sort"],
    system_prompt: |_| "You sort letters.",
    agent_output: |_| "Answer with one word.",
    ..Product::new("Sorter", "letter-sorter")
};

/// Environment variables belong to the whole process, so these tests run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn alone() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Answers one request with `reply`, and gives back the headers and the body it received.
fn server(reply: Value) -> (String, std::thread::JoinHandle<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            reader.read_line(&mut head).unwrap();
        }
        let length = head
            .lines()
            .find_map(|l| {
                l.to_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse()
                    .ok()
            })
            .unwrap();
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let reply = reply.to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
            reply.len()
        )
        .unwrap();
        (head, serde_json::from_slice(&body).unwrap())
    });
    (url, seen)
}

fn request() -> ProviderRequest {
    ProviderRequest {
        task: "sort".into(),
        prompt: "Dear Sir or Madam".into(),
        evidence: json!({"letters": 1}),
        ..Default::default()
    }
}

fn config(name: &str, endpoint: String) -> ProviderConfig {
    ProviderConfig {
        name: name.into(),
        model: Some("m1".into()),
        endpoint: Some(endpoint),
        ..Default::default()
    }
}

#[test]
fn a_local_model_gets_the_products_own_prompt() {
    let _alone = alone();
    let (url, seen) = server(json!({"message": {"content": " formal "}}));
    let provider = build_provider(&SORTER, &config("ollama", format!("{url}/api/chat")), None);
    let answer = provider.unwrap().summarize(&request());
    assert_eq!(answer.content, "formal");
    assert_eq!(answer.model, "ollama:m1");
    assert!(!answer.failed());
    let (_, body) = seen.join().unwrap();
    assert_eq!(
        body["messages"],
        json!([
            {"role": "system", "content": "You sort letters."},
            {"role": "user", "content": "Dear Sir or Madam"},
        ])
    );
}

#[test]
fn a_remote_model_gets_the_key_and_the_audit_hashes() {
    let _alone = alone();
    std::env::set_var("LETTER_SORTER_LITELLM_API_KEY", "not-a-real-key");
    let (url, seen) = server(json!({"choices": [{"message": {"content": "formal"}}]}));
    let provider = build_provider(&SORTER, &config("litellm", url), None);
    let answer = provider.unwrap().summarize(&request());
    std::env::remove_var("LETTER_SORTER_LITELLM_API_KEY");
    assert_eq!(answer.content, "formal");
    let (head, body) = seen.join().unwrap();
    assert!(head.contains("Authorization: Bearer not-a-real-key"));
    assert_eq!(
        body["metadata"]["letter-sorter_request_hash"],
        answer.metadata["audit"]["request_hash"]
    );
    assert!(!format!("{head}{body}").to_lowercase().contains("verlato"));
}

#[test]
fn a_failed_call_is_not_an_answer() {
    let _alone = alone();
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let config = config("ollama", format!("http://{closed}/api/chat"));
    let answer = build_provider(&SORTER, &config, None)
        .unwrap()
        .summarize(&request());
    assert!(answer.failed(), "{}", answer.content);
    assert!(answer.content.starts_with("[ollama-unavailable]"));
}

#[test]
fn a_provider_nobody_knows_is_refused() {
    let _alone = alone();
    let refused = build_provider(&SORTER, &config("oracle", String::new()), None).err();
    assert_eq!(refused, Some(UnknownProvider("oracle".into())));
    let mut chain = config("ollama", String::new());
    chain.fallbacks = vec![json!({"name": "oracle"}).as_object().cloned().unwrap()];
    let refused = build_provider(&SORTER, &chain, None).err();
    assert_eq!(refused, Some(UnknownProvider("oracle".into())));
}

#[test]
fn a_product_can_add_and_wrap_providers() {
    struct Fixed(&'static str);
    impl Provider for Fixed {
        fn summarize(&self, _: &ProviderRequest) -> ProviderResponse {
            ProviderResponse {
                content: self.0.into(),
                confidence: 1.0,
                model: "fixed".into(),
                metadata: Default::default(),
                reasoning: String::new(),
            }
        }
        fn classify(&self, request: &ProviderRequest) -> ProviderResponse {
            self.summarize(request)
        }
        fn class_name(&self) -> &'static str {
            "Fixed"
        }
    }
    static WITH_POLICY: Product = Product {
        other: |name, _| (name == "fixed").then(|| Box::new(Fixed("yes")) as Box<dyn Provider>),
        wrap: |name, provider| match name {
            "ollama" => Box::new(Fixed("refused by policy")),
            _ => provider,
        },
        ..Product::new("Policy", "policy")
    };
    let _alone = alone();
    let ask = |name| {
        let provider = build_provider(&WITH_POLICY, &config(name, String::new()), None);
        provider.unwrap().summarize(&request()).content
    };
    assert_eq!(ask("fixed"), "yes");
    assert_eq!(ask("ollama"), "refused by policy");
}

#[test]
fn source_content_stays_local_unless_the_product_says_otherwise() {
    let _alone = alone();
    assert_eq!(
        resolve_model_privacy(&SORTER, None, None, false),
        "metadata-only"
    );
    std::env::set_var("LETTER_SORTER_MODEL_PRIVACY", "local-summary-then-ai");
    let mode = resolve_model_privacy(&SORTER, None, None, false);
    std::env::remove_var("LETTER_SORTER_MODEL_PRIVACY");
    assert!(can_send_raw_patches("ollama", &mode));
    assert!(!can_send_raw_patches("litellm", &mode));
    let record = model_request_record(
        "sort",
        Some("litellm"),
        &mode,
        "p",
        &json!({}),
        10,
        0,
        &["body"],
        &["privacy"],
    );
    assert_eq!(record["raw_patch_chars_sent"], 0);
    assert_eq!(record["omitted_fields"], json!(["body"]));
}

#[test]
fn the_crate_has_no_product_wording() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for file in std::fs::read_dir(source).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
        for word in [
            "verlato",
            "release note",
            "release-note",
            "changelog",
            "semver",
        ] {
            assert!(!text.contains(word), "{} says {word}", path.display());
        }
    }
}

/// Asks a command-line agent, and removes it.
#[cfg(unix)]
fn ask(provider: &str, variable: &str, path: &std::path::Path) -> ProviderResponse {
    std::env::set_var(variable, path);
    let provider = build_provider(&SORTER, &config(provider, String::new()), None);
    let answer = provider.unwrap().summarize(&request());
    std::env::remove_var(variable);
    std::fs::remove_file(path).unwrap();
    answer
}

/// A command-line agent that writes `stdout` and `stderr`, and ends with `code`.
#[cfg(unix)]
fn agent(name: &str, stdout: &str, stderr: &str, code: i32) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("model-kit-{name}-{}", std::process::id()));
    let script = format!(
        "#!/bin/sh\ncat > /dev/null\ncat <<'END'\n{stdout}\nEND\necho '{stderr}' >&2\nexit {code}\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn command_line_agents_say_how_many_tokens_they_used() {
    let _alone = alone();
    let (codex, claude) = (
        "LETTER_SORTER_CODEX_COMMAND",
        "LETTER_SORTER_CLAUDE_COMMAND",
    );

    let events = concat!(
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"formal"}}"#,
        "\n",
        r#"{"type":"turn.completed","usage":{"input_tokens":1200,"cached_input_tokens":1000,"output_tokens":30}}"#
    );
    let answer = ask("codex-cli", codex, &agent("codex", events, "a hint", 0));
    assert_eq!(answer.content, "formal");
    assert_eq!(answer.metadata["prompt_tokens"], 1200);
    assert_eq!(answer.metadata["cached_tokens"], 1000);
    assert_eq!(answer.metadata["completion_tokens"], 30);

    let failed = r#"{"type":"turn.failed","error":{"message":"no such model"}}"#;
    let answer = ask("codex-cli", codex, &agent("failed", failed, "a hint", 1));
    assert!(answer.failed());
    assert_eq!(
        answer.content,
        "[codex-cli-error] command failed (1): no such model"
    );

    let result = r#"{"result":"formal","usage":{"input_tokens":2,"cache_read_input_tokens":600,"output_tokens":4}}"#;
    let answer = ask("claude-code", claude, &agent("claude", result, "", 0));
    assert_eq!(answer.content, "formal");
    assert_eq!(answer.metadata["prompt_tokens"], 602);
    assert_eq!(answer.metadata["cached_tokens"], 600);

    let answer = ask(
        "claude-code",
        claude,
        &agent("silent", r#"{"result":"formal"}"#, "", 0),
    );
    assert_eq!(answer.metadata.get("prompt_tokens"), None);
}

/// Writes each argument that it was given on a line of its own, and answers.
#[cfg(unix)]
fn listener(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let path = agent(name, "", "", 0);
    let heard = path.with_extension("heard");
    let script = format!(
        "#!/bin/sh\nfor a in \"$@\"; do echo \"[$a]\" >> '{}'; done\necho '{{\"result\":\"formal\"}}'\n",
        heard.display()
    );
    std::fs::write(&path, script).unwrap();
    (path, heard)
}

#[cfg(unix)]
#[test]
fn claude_code_gets_no_tools_and_no_mcp_servers() {
    let _alone = alone();
    let claude = "LETTER_SORTER_CLAUDE_COMMAND";
    let (path, heard) = listener("listener");
    assert_eq!(ask("claude-code", claude, &path).content, "formal");
    let said = std::fs::read_to_string(&heard).unwrap();
    std::fs::remove_file(heard).unwrap();
    // The empty value turns off every tool. An option has to follow it, or the prompt would be
    // taken for the name of a tool.
    assert!(
        said.contains("[--tools]\n[]\n[--strict-mcp-config]\n"),
        "{said}"
    );
    assert!(
        said.contains("[plan]\n") && said.contains("\n[You are "),
        "{said}"
    );
}

#[cfg(unix)]
#[test]
fn a_claude_code_that_cannot_turn_off_its_tools_is_an_error() {
    let _alone = alone();
    let claude = "LETTER_SORTER_CLAUDE_COMMAND";
    let refuse = |name: &str, said: &str| {
        let count = std::env::temp_dir().join(format!("model-kit-{name}-count"));
        let path = agent(name, "", "", 1);
        let script = format!(
            "#!/bin/sh\necho once >> '{}'\necho \"{said}\" >&2\nexit 1\n",
            count.display()
        );
        std::fs::write(&path, script).unwrap();
        let answer = ask("claude-code", claude, &path);
        assert!(answer.failed());
        // It is not tried again with the tools on.
        assert_eq!(std::fs::read_to_string(&count).unwrap(), "once\n");
        std::fs::remove_file(count).unwrap();
        answer.content
    };
    for option in ["--tools", "--strict-mcp-config"] {
        assert_eq!(
            refuse("old", &format!("error: unknown option '{option}'")),
            format!(
                "[claude-code-error] command failed (1): error: unknown option '{option}'. \
                 Update Claude Code: this version cannot turn off its tools and MCP servers"
            )
        );
    }
    assert_eq!(
        refuse("signed-out", "Not logged in"),
        "[claude-code-error] command failed (1): Not logged in"
    );
}
