//! Whether a changed symbol is part of a public surface, so that only changes callers can see
//! are reported as possible API breaks.
//!
//! The engine names the definitions that changed (with their node type and position); this
//! module reads the definition's line in the file's source to tell:
//!
//! - `exported`: declared `export` (TypeScript/JavaScript), or named in an `export { … }` /
//!   `export default` of the file; `pub` (Rust);
//! - `public`: a public member of an exported class, a top-level Python name (unless `__all__`
//!   leaves it out), a capitalised Go name;
//! - `private`: a `private`/`protected`/`#` class member, or a member of a class that is not
//!   exported;
//! - `local`: declared inside a function or block (locals, parameters);
//! - `internal`: a module-level name that is not exported;
//! - `data`: a heading or key of a document or data file (Markdown, JSON, YAML, TOML, ...),
//!   which no caller imports;
//! - `addressable`: a declarative definition that other configuration refers to by address: a
//!   Terraform `resource`, `data` source, `module`, `variable` or `output`. Renaming or removing
//!   one breaks its references (and Terraform destroys and recreates a renamed resource);
//! - empty: unknown (another language, or no position), treated as public.
//!
//! Repository-level surfaces (a VS Code extension, `public_api: false`) are applied on top in
//! [`crate::manifest`].

use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

pub const EXPORTED: &str = "exported";
pub const PUBLIC: &str = "public";
pub const PRIVATE: &str = "private";
pub const LOCAL: &str = "local";
pub const INTERNAL: &str = "internal";
pub const DATA: &str = "data";
pub const ADDRESSABLE: &str = "addressable";

/// Visibilities that no caller outside the file (or the package) can depend on.
pub fn is_hidden(visibility: &str) -> bool {
    matches!(visibility, PRIVATE | LOCAL | INTERNAL | DATA)
}

/// Languages whose "symbols" are document headings or data keys.
pub fn is_data_language(language: &str) -> bool {
    matches!(
        language.to_lowercase().as_str(),
        "markdown"
            | "md"
            | "json"
            | "jsonc"
            | "json5"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "html"
            | "css"
            | "scss"
            | "less"
            | "ini"
            | "csv"
            | "rst"
            | "restructuredtext"
            | "asciidoc"
            | "hcl"
            | "terraform"
            | "dockerfile"
            | "properties"
    )
}

/// HCL, the language of Terraform configuration.
pub fn is_hcl(language: &str) -> bool {
    matches!(language.to_lowercase().as_str(), "hcl" | "terraform")
}

/// The Terraform address of a block labelled `<block type> <labels...>`:
/// `resource aws_instance web` is `aws_instance.web`, `data aws_ami base` is
/// `data.aws_ami.base`, `module net` is `module.net`, `variable region` is `var.region` and
/// `output ip` is `output.ip`. `None` for other blocks (`provider`, `locals`, nested blocks).
pub fn terraform_address(label: &str) -> Option<String> {
    let words: Vec<&str> = label
        .split_whitespace()
        .map(|w| w.trim_matches('"'))
        .collect();
    match words.as_slice() {
        ["resource", kind, name] => Some(format!("{kind}.{name}")),
        ["data", kind, name] => Some(format!("data.{kind}.{name}")),
        ["module", name] => Some(format!("module.{name}")),
        ["variable", name] => Some(format!("var.{name}")),
        ["output", name] => Some(format!("output.{name}")),
        _ => None,
    }
}

/// The visibility of a definition in a data language: `addressable` for a Terraform block
/// named by address, `data` otherwise.
pub fn of_data(language: &str, node: Option<&Value>) -> &'static str {
    let label = node
        .and_then(|n| n.get("label"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if is_hcl(language) && terraform_address(label).is_some() {
        ADDRESSABLE
    } else {
        DATA
    }
}

fn script_language(language: &str) -> bool {
    matches!(
        language.to_lowercase().as_str(),
        "typescript" | "tsx" | "javascript" | "jsx" | "js" | "ts"
    )
}

/// The visibility of the symbol `name`, defined by `node` (an engine node with a `position`)
/// in `source`, a file in `language`.
pub fn of(language: &str, name: &str, node: Option<&Value>, source: &str) -> &'static str {
    if is_data_language(language) {
        return of_data(language, node);
    }
    let Some(line_index) = node
        .and_then(|n| n.get("position"))
        .and_then(|p| p.get("start_line"))
        .and_then(Value::as_u64)
        .map(|v| v as usize)
    else {
        return "";
    };
    let column = node
        .and_then(|n| n.get("position"))
        .and_then(|p| p.get("start_col"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let node_type = node
        .and_then(|n| n.get("node_type"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let lines: Vec<&str> = source.lines().collect();
    let Some(line) = lines.get(line_index) else {
        return "";
    };
    let language = language.to_lowercase();
    if script_language(&language) {
        script(name, node_type, &lines, line_index, line, column, source)
    } else if language == "python" {
        python(name, &lines, line_index, line, source)
    } else if language == "rust" {
        rust(&lines, line_index, line)
    } else if language == "go" {
        go(name, line)
    } else {
        ""
    }
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The nearest line above `index` that is indented less than `indent` and is not blank or a
/// comment: the line that opens the enclosing block.
fn enclosing<'a>(lines: &[&'a str], index: usize, indent: usize) -> Option<&'a str> {
    lines[..index].iter().rev().copied().find(|l| {
        let trimmed = l.trim_start();
        !trimmed.is_empty()
            && !trimmed.starts_with("//")
            && !trimmed.starts_with('*')
            && !trimmed.starts_with("/*")
            && !trimmed.starts_with('#')
            && indentation(l) < indent
            && !trimmed.starts_with('}')
            && !trimmed.starts_with(')')
    })
}

fn word(name: &str) -> String {
    regex::escape(name.rsplit('.').next().unwrap_or(name))
}

/// Whether `source` exports `name` in an export list or as its default export.
fn exported_elsewhere(name: &str, source: &str) -> bool {
    let name = word(name);
    let list = Regex::new(&format!(r"export\s*(type\s*)?\{{[^}}]*\b{name}\b[^}}]*\}}")).ok();
    let default = Regex::new(&format!(r"export\s+default\s+{name}\b")).ok();
    let commonjs = Regex::new(&format!(
        r"(module\.)?exports\.{name}\s*=|module\.exports\s*=\s*\{{[^}}]*\b{name}\b"
    ))
    .ok();
    [list, default, commonjs]
        .into_iter()
        .flatten()
        .any(|re| re.is_match(source))
}

fn class_line() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^\s*(export\s+)?(default\s+)?(declare\s+)?(abstract\s+)?class\s+(?P<name>[\w$]+)",
        )
        .unwrap()
    })
}

fn script(
    name: &str,
    node_type: &str,
    lines: &[&str],
    index: usize,
    line: &str,
    column: usize,
    source: &str,
) -> &'static str {
    let before = line.get(..column.min(line.len())).unwrap_or(line).trim();
    let trimmed = line.trim_start();
    // A parameter: inside an unclosed parameter list on its line.
    if before.matches('(').count() > before.matches(')').count() {
        return LOCAL;
    }
    if before.starts_with("export") || (before.is_empty() && trimmed.starts_with("export ")) {
        return EXPORTED;
    }
    let member = node_type.contains("method")
        || node_type.contains("field")
        || node_type.contains("property")
        || name == "constructor";
    let indent = indentation(line);
    if member {
        // The modifiers written before the member's name (not its parameters' modifiers).
        let bare = name.trim_start_matches('#');
        let head = trimmed.find(bare).map_or(trimmed, |at| &trimmed[..at]);
        let modifiers = format!("{before} {head}");
        if name.starts_with('#')
            || head.ends_with('#')
            || modifiers
                .split_whitespace()
                .any(|w| w == "private" || w == "protected")
        {
            return PRIVATE;
        }
        return match enclosing(lines, index, indent).and_then(|l| class_line().captures(l)) {
            Some(class) => {
                let exported = class.get(1).is_some() || exported_elsewhere(&class["name"], source);
                if exported {
                    PUBLIC
                } else {
                    PRIVATE
                }
            }
            // A method of an object literal or a nested class.
            None => INTERNAL,
        };
    }
    if indent > 0 {
        // Inside a function or block.
        return LOCAL;
    }
    if exported_elsewhere(name, source) {
        EXPORTED
    } else {
        INTERNAL
    }
}

fn python(name: &str, lines: &[&str], index: usize, line: &str, source: &str) -> &'static str {
    let indent = indentation(line);
    let bare = name.rsplit('.').next().unwrap_or(name);
    if indent > 0 {
        return match enclosing(lines, index, indent) {
            Some(l) if l.trim_start().starts_with("class ") => {
                if bare.starts_with('_') && !bare.ends_with("__") {
                    PRIVATE
                } else {
                    PUBLIC
                }
            }
            _ => LOCAL,
        };
    }
    if bare.starts_with('_') {
        return INTERNAL;
    }
    static ALL: OnceLock<Regex> = OnceLock::new();
    let all =
        ALL.get_or_init(|| Regex::new(r"(?ms)^__all__\s*=\s*[\[(](?P<names>.*?)[\])]").unwrap());
    match all.captures(source) {
        Some(c)
            if !c["names"].contains(&format!("'{bare}'"))
                && !c["names"].contains(&format!("\"{bare}\"")) =>
        {
            INTERNAL
        }
        _ => PUBLIC,
    }
}

fn rust(lines: &[&str], index: usize, line: &str) -> &'static str {
    let trimmed = line.trim_start();
    if trimmed.starts_with("pub ") || trimmed.starts_with("pub(") {
        return if trimmed.starts_with("pub(crate)") || trimmed.starts_with("pub(super)") {
            INTERNAL
        } else {
            EXPORTED
        };
    }
    // A method in a trait implementation is as public as the trait.
    match enclosing(lines, index, indentation(line)) {
        Some(l) if l.trim_start().starts_with("impl") && l.contains(" for ") => PUBLIC,
        _ if indentation(line) > 0
            && !lines[..index]
                .iter()
                .any(|l| l.trim_start().starts_with("impl")) =>
        {
            LOCAL
        }
        _ => INTERNAL,
    }
}

fn go(name: &str, line: &str) -> &'static str {
    if indentation(line) > 0 && !line.trim_start().starts_with("func") {
        return LOCAL;
    }
    let bare = name.rsplit('.').next().unwrap_or(name);
    if bare.chars().next().is_some_and(char::is_uppercase) {
        EXPORTED
    } else {
        INTERNAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The visibility of `name` in `source`, at the first line containing `at`.
    fn vis(language: &str, source: &str, name: &str, at: &str, node_type: &str) -> &'static str {
        let (line, text) = source
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains(at))
            .unwrap_or_else(|| panic!("{at} not in source"));
        let column = text.find(at).unwrap();
        let node = json!({
            "node_type": node_type,
            "position": {"start_line": line, "start_col": column, "end_line": line, "end_col": column + at.len()},
        });
        of(language, name, Some(&node), source)
    }

    const TS: &str = "\
import * as vscode from 'vscode';

export function activate(context: vscode.ExtensionContext) {
  const option = pick();
  register(context, option);
}

function helper(value: string): string {
  return value;
}

export class Explainer {
  private ensureConsent(): void {}
  #secret(): void {}
  explain(text: string): string {
    return text;
  }
}

class Hidden {
  constructor(private readonly host: string) {}
  run(): void {}
}

export class Shown {
  constructor(private readonly host: string) {}
}

const shared = 1;
export { shared };
export default helper;
";

    #[test]
    fn typescript() {
        let ts = |name, at, node_type| vis("typescript", TS, name, at, node_type);
        assert_eq!(
            ts("activate", "function activate", "function_declaration"),
            EXPORTED
        );
        assert_eq!(ts("option", "option = pick", "identifier"), LOCAL);
        assert_eq!(ts("context", "context: vscode", "identifier"), LOCAL);
        // Not exported where it is declared, but the default export.
        assert_eq!(
            ts("helper", "function helper", "function_declaration"),
            EXPORTED
        );
        assert_eq!(
            ts(
                "ensureConsent",
                "private ensureConsent",
                "method_definition"
            ),
            PRIVATE
        );
        assert_eq!(ts("#secret", "#secret", "method_definition"), PRIVATE);
        assert_eq!(ts("explain", "explain(text", "method_definition"), PUBLIC);
        // The constructor of a class that is not exported; an exported class's constructor is
        // public even when it declares private parameter properties.
        assert_eq!(
            ts("constructor", "constructor(", "method_definition"),
            PRIVATE
        );
        let shown = TS.find("export class Shown").unwrap();
        assert_eq!(
            vis(
                "typescript",
                &TS[shown..],
                "constructor",
                "constructor(",
                "method_definition"
            ),
            PUBLIC
        );
        assert_eq!(ts("run", "run()", "method_definition"), PRIVATE);
        assert_eq!(
            ts("shared", "const shared", "lexical_declaration"),
            EXPORTED
        );
        let plain = "function lensTitle(): string {\n  return '';\n}\n";
        assert_eq!(
            vis(
                "typescript",
                plain,
                "lensTitle",
                "function lensTitle",
                "function_declaration"
            ),
            INTERNAL
        );
    }

    #[test]
    fn python_rust_and_go() {
        let py = "\
__all__ = ['greet']

def greet(name):
    punct = '!'
    return name + punct

def helper():
    pass

class Box:
    def open(self):
        pass
    def _seal(self):
        pass
";
        assert_eq!(
            vis("python", py, "greet", "def greet", "function_definition"),
            PUBLIC
        );
        assert_eq!(
            vis("python", py, "helper", "def helper", "function_definition"),
            INTERNAL
        );
        assert_eq!(
            vis("python", py, "punct", "punct = '!'", "identifier"),
            LOCAL
        );
        assert_eq!(
            vis("python", py, "open", "def open", "function_definition"),
            PUBLIC
        );
        assert_eq!(
            vis("python", py, "_seal", "def _seal", "function_definition"),
            PRIVATE
        );
        let no_all = "def gone(x):\n    return x\n";
        assert_eq!(
            vis("python", no_all, "gone", "def gone", "function_definition"),
            PUBLIC
        );

        let rs = "pub fn run() {}\nfn helper() {}\npub(crate) fn inner() {}\n";
        assert_eq!(
            vis("rust", rs, "run", "pub fn run", "function_item"),
            EXPORTED
        );
        assert_eq!(
            vis("rust", rs, "helper", "fn helper", "function_item"),
            INTERNAL
        );
        assert_eq!(
            vis("rust", rs, "inner", "pub(crate)", "function_item"),
            INTERNAL
        );

        let go_src = "func Serve() {}\nfunc helper() {}\n";
        assert_eq!(
            vis("go", go_src, "Serve", "func Serve", "function_declaration"),
            EXPORTED
        );
        assert_eq!(
            vis(
                "go",
                go_src,
                "helper",
                "func helper",
                "function_declaration"
            ),
            INTERNAL
        );
    }

    #[test]
    fn documents_and_unknowns() {
        assert_eq!(
            vis(
                "markdown",
                "## Unreleased\n",
                "Unreleased",
                "Unreleased",
                "section"
            ),
            DATA
        );
        assert_eq!(
            vis("json", "{\"title\": 1}\n", "title", "\"title\"", "pair"),
            DATA
        );
        assert_eq!(of("typescript", "x", None, "x"), "");
        assert_eq!(
            vis("java", "class A {}\n", "A", "class A", "class_declaration"),
            ""
        );
        assert!(is_hidden(LOCAL) && is_hidden(DATA) && !is_hidden(EXPORTED) && !is_hidden(""));
    }
}
