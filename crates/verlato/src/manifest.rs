//! Repository-level knowledge the semantic diff can't have: what the project's public surface
//! is, and which manifest edits are release mechanics rather than behaviour.
//!
//! - **The public surface.** `public_api` in `verlato.json` says whether code symbols are an
//!   API at all (`false` for applications). A VS Code extension (a root `package.json` with
//!   `engines.vscode`) exports nothing to callers: its API is its manifest. There, removing or
//!   renaming a contributed command, setting or view is the breaking change, and code symbols
//!   are not.
//! - **Release mechanics.** A root `package.json` whose only changes are its `version` (and, for
//!   an extension, `activationEvents` VS Code derives from the contributions on its own, or
//!   menu entries reordered or moved between overflow `group`s), and a `package-lock.json` whose only changes are
//!   the package's own version. A change made of those, changelogs and tests is internal.
//!
//! Applied to the collected commits in `Context::collect_groups`, after the semantic review
//! (the per-commit cache keeps the engine's own findings).

use serde_json::Value;
use std::collections::BTreeSet;

use crate::history::History;
use crate::models::Commit;
use crate::semantic::{FileSemantics, SymbolChange};
use crate::visibility;

pub const MANIFEST: &str = "package.json";
pub const LOCKFILE: &str = "package-lock.json";

/// What counts as API in this repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Profile {
    /// A VS Code extension: its manifest contributions are its API.
    pub vscode_extension: bool,
    /// Whether code symbols can be API (`public_api`; `false` for extensions unless set).
    pub code_api: bool,
}

impl Profile {
    /// From `public_api` in the config and the manifest at `head`.
    pub fn detect(history: &History, head: &str, config: &Value) -> Profile {
        let vscode_extension = read_json(history, head, MANIFEST)
            .is_some_and(|m| m.get("engines").and_then(|e| e.get("vscode")).is_some());
        let configured = config.get("public_api").and_then(Value::as_bool);
        Profile {
            vscode_extension,
            code_api: configured.unwrap_or(!vscode_extension),
        }
    }
}

fn read_json(history: &History, rev: &str, path: &str) -> Option<Value> {
    let text = history.read_text(rev, path)?;
    serde_json::from_str(&text).ok()
}

/// Apply `profile` to the commits' semantic digests, and record which manifest files each
/// commit changed only mechanically (`Commit::mechanical_files`).
pub fn apply(history: &History, profile: Profile, commits: &mut [Commit]) {
    for commit in commits.iter_mut() {
        let touches = |path: &str| commit.files.iter().any(|f| f.path == path);
        let (manifest_touched, lock_touched) = (touches(MANIFEST), touches(LOCKFILE));
        let parent = commit.parent_sha.clone();
        let read =
            |rev: Option<&str>, path: &str| rev.and_then(|rev| read_json(history, rev, path));
        let mut mechanical = Vec::new();
        let manifests = manifest_touched.then(|| {
            (
                read(parent.as_deref(), MANIFEST),
                read(Some(&commit.sha), MANIFEST),
            )
        });
        if let Some((Some(old), Some(new))) = &manifests {
            if mechanical_manifest_change(old, new, profile.vscode_extension) {
                mechanical.push(MANIFEST.to_owned());
            }
        }
        if lock_touched {
            if let (Some(old), Some(new)) = (
                read(parent.as_deref(), LOCKFILE),
                read(Some(&commit.sha), LOCKFILE),
            ) {
                if strip_lock_version(old) == strip_lock_version(new) {
                    mechanical.push(LOCKFILE.to_owned());
                }
            }
        }
        commit.mechanical_files = mechanical;

        let Some(semantics) = commit.semantics.as_mut() else {
            continue;
        };
        if !profile.code_api {
            for file in &mut semantics.files {
                for symbol in &mut file.symbols {
                    if !visibility::is_hidden(&symbol.visibility) {
                        symbol.visibility = visibility::INTERNAL.into();
                    }
                }
            }
        }
        if profile.vscode_extension {
            if let Some((Some(old), Some(new))) = &manifests {
                if let Some(file) = semantics.files.iter_mut().find(|f| f.path == MANIFEST) {
                    add_contribution_changes(file, old, new);
                }
            }
        }
    }
}

/// The kinds of contribution a VS Code extension's users and other extensions depend on, with
/// their ids.
fn contributions(manifest: &Value) -> Vec<(&'static str, BTreeSet<String>)> {
    let contributes = manifest.get("contributes");
    let ids = |list: Option<&Value>, key: &str| -> BTreeSet<String> {
        list.and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get(key).and_then(Value::as_str).map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let commands = ids(contributes.and_then(|c| c.get("commands")), "command");
    let mut settings = BTreeSet::new();
    match contributes.and_then(|c| c.get("configuration")) {
        Some(Value::Array(sections)) => {
            for section in sections {
                settings.extend(property_keys(section));
            }
        }
        Some(section) => settings.extend(property_keys(section)),
        None => {}
    }
    let mut views = BTreeSet::new();
    if let Some(Value::Object(containers)) = contributes.and_then(|c| c.get("views")) {
        for list in containers.values() {
            views.extend(ids(Some(list), "id"));
        }
    }
    vec![
        ("command", commands),
        ("setting", settings),
        ("view", views),
    ]
}

fn property_keys(section: &Value) -> Vec<String> {
    section
        .get("properties")
        .and_then(Value::as_object)
        .map(|p| p.keys().cloned().collect())
        .unwrap_or_default()
}

/// Removed contributed ids become removed symbols (renamed, when exactly one id of a kind was
/// removed and one added), visible to every user of the extension.
fn add_contribution_changes(file: &mut FileSemantics, old: &Value, new: &Value) {
    let (before, after) = (contributions(old), contributions(new));
    for ((kind, old_ids), (_, new_ids)) in before.iter().zip(&after) {
        let removed: Vec<&String> = old_ids.difference(new_ids).collect();
        if removed.is_empty() {
            continue;
        }
        let added: Vec<&String> = new_ids.difference(old_ids).collect();
        let symbol = |name: &str, change: &str, old_name: Option<&str>| SymbolChange {
            name: name.to_owned(),
            change: change.into(),
            file: MANIFEST.into(),
            node_type: format!("vscode_{kind}"),
            old_name: old_name.map(str::to_owned),
            refactoring_kind: None,
            visibility: visibility::EXPORTED.into(),
        };
        if let ([old_id], [new_id]) = (removed.as_slice(), added.as_slice()) {
            file.symbols.push(symbol(new_id, "renamed", Some(old_id)));
        } else {
            file.symbols
                .extend(removed.iter().map(|id| symbol(id, "removed", None)));
        }
    }
}

/// The activation events VS Code 1.74+ derives from a manifest's contributions on its own.
fn implied_activation_events(manifest: &Value) -> BTreeSet<String> {
    let contributes = manifest.get("contributes");
    let list = |key: &str, field: &str, prefix: &str| -> Vec<String> {
        contributes
            .and_then(|c| c.get(key))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i.get(field).and_then(Value::as_str))
                    .map(|id| format!("{prefix}:{id}"))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut events: BTreeSet<String> = BTreeSet::new();
    events.extend(list("commands", "command", "onCommand"));
    events.extend(list("customEditors", "viewType", "onCustomEditor"));
    events.extend(list("languages", "id", "onLanguage"));
    events.extend(list("notebooks", "type", "onNotebook"));
    events.extend(list("taskDefinitions", "type", "onTaskType"));
    if let Some(Value::Object(containers)) = contributes.and_then(|c| c.get("views")) {
        for views in containers.values().filter_map(Value::as_array) {
            for id in views
                .iter()
                .filter_map(|v| v.get("id").and_then(Value::as_str))
            {
                events.insert(format!("onView:{id}"));
            }
        }
    }
    if let Some(providers) = contributes
        .and_then(|c| c.get("authentication"))
        .and_then(Value::as_array)
    {
        for id in providers
            .iter()
            .filter_map(|p| p.get("id").and_then(Value::as_str))
        {
            events.insert(format!("onAuthenticationRequest:{id}"));
        }
    }
    events
}

/// Whether `old` → `new` changes nothing but release mechanics (see the module docs).
pub fn mechanical_manifest_change(old: &Value, new: &Value, vscode_extension: bool) -> bool {
    if old == new {
        return false;
    }
    let implied: BTreeSet<String> = if vscode_extension {
        implied_activation_events(old)
            .union(&implied_activation_events(new))
            .cloned()
            .collect()
    } else {
        BTreeSet::new()
    };
    let normalise = |manifest: &Value| -> Value {
        let mut manifest = manifest.clone();
        let Some(object) = manifest.as_object_mut() else {
            return manifest;
        };
        object.remove("version");
        if vscode_extension {
            if let Some(Value::Array(events)) = object.get_mut("activationEvents") {
                events.retain(|e| e.as_str().is_none_or(|e| !implied.contains(e)));
                if events.is_empty() {
                    object.remove("activationEvents");
                }
            }
            if let Some(Value::Object(menus)) = object
                .get_mut("contributes")
                .and_then(|c| c.get_mut("menus"))
            {
                // Order and overflow groups don't matter; the `navigation` group is the inline
                // row of icons (an editor's title bar), so moving in or out of it does.
                for entries in menus.values_mut().filter_map(Value::as_array_mut) {
                    for entry in entries.iter_mut().filter_map(Value::as_object_mut) {
                        let inline = entry
                            .remove("group")
                            .and_then(|g| g.as_str().map(|g| g.starts_with("navigation")))
                            .unwrap_or(false);
                        entry.insert("inline".into(), Value::Bool(inline));
                    }
                }
            }
        }
        manifest
    };
    normalise(old) == normalise(new)
}

/// A lockfile without the locked package's own version.
fn strip_lock_version(mut lock: Value) -> Value {
    if let Some(object) = lock.as_object_mut() {
        object.remove("version");
        if let Some(root) = object
            .get_mut("packages")
            .and_then(|p| p.get_mut(""))
            .and_then(Value::as_object_mut)
        {
            root.remove("version");
        }
    }
    lock
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn extension(extra: Value) -> Value {
        let mut manifest = json!({
            "name": "demo",
            "version": "0.0.5",
            "engines": {"vscode": "^1.74.0"},
            "activationEvents": ["onCommand:demo.run", "onView:demo.tree", "onStartupFinished"],
            "contributes": {
                "commands": [{"command": "demo.run", "title": "Run"}],
                "views": {"explorer": [{"id": "demo.tree", "name": "Tree"}]},
                "menus": {"editor/title": [{"command": "demo.run", "group": "navigation"}]},
                "configuration": {"title": "Demo", "properties": {"demo.mode": {"type": "string"}}}
            }
        });
        if let (Some(target), Value::Object(extra)) = (manifest.as_object_mut(), extra) {
            target.extend(extra);
        }
        manifest
    }

    #[test]
    fn mechanical_manifest_changes() {
        let old = extension(json!({}));
        // A version bump.
        let bumped = extension(json!({"version": "0.0.6"}));
        assert!(mechanical_manifest_change(&old, &bumped, true));
        assert!(mechanical_manifest_change(&old, &bumped, false));
        // Dropping the activation events VS Code derives on its own.
        let derived = extension(json!({"activationEvents": ["onStartupFinished"]}));
        assert!(mechanical_manifest_change(&old, &derived, true));
        assert!(!mechanical_manifest_change(&old, &derived, false));
        // Dropping one it does not derive changes when the extension starts.
        let startup = extension(json!({"activationEvents": ["onCommand:demo.run"]}));
        assert!(!mechanical_manifest_change(&old, &startup, true));
        // Reordering a menu entry in its group, or moving it between overflow groups.
        let mut reordered = old.clone();
        reordered["contributes"]["menus"]["editor/title"][0]["group"] = json!("navigation@2");
        assert!(mechanical_manifest_change(&old, &reordered, true));
        let mut overflow = old.clone();
        overflow["contributes"]["menus"]["editor/title"][0]["group"] = json!("1_run@0");
        let mut regrouped = overflow.clone();
        regrouped["contributes"]["menus"]["editor/title"][0]["group"] = json!("2_more@1");
        assert!(mechanical_manifest_change(&overflow, &regrouped, true));
        // Moving it out of the title bar's inline icons is visible.
        assert!(!mechanical_manifest_change(&old, &overflow, true));
        // A new setting is not mechanical.
        let mut setting = old.clone();
        setting["contributes"]["configuration"]["properties"]["demo.extra"] = json!({});
        assert!(!mechanical_manifest_change(&old, &setting, true));
        assert!(!mechanical_manifest_change(&old, &old, true));
    }

    #[test]
    fn lockfile_versions() {
        let old = json!({"name": "demo", "version": "0.0.5", "packages": {"": {"version": "0.0.5"}, "node_modules/x": {"version": "1.0.0"}}});
        let mut bumped = old.clone();
        bumped["version"] = json!("0.0.6");
        bumped["packages"][""]["version"] = json!("0.0.6");
        assert_eq!(strip_lock_version(old.clone()), strip_lock_version(bumped));
        let mut dependency = old.clone();
        dependency["packages"]["node_modules/x"]["version"] = json!("1.0.1");
        assert_ne!(strip_lock_version(old), strip_lock_version(dependency));
    }

    fn manifest_file() -> FileSemantics {
        FileSemantics {
            path: MANIFEST.into(),
            language: "json".into(),
            ..FileSemantics::default()
        }
    }

    #[test]
    fn removed_and_renamed_contributions_are_breaks() {
        let old = extension(json!({}));
        let mut new = old.clone();
        new["contributes"]["commands"][0]["command"] = json!("demo.start");
        new["contributes"]["configuration"] = json!([
            {"title": "General", "properties": {"demo.mode": {"type": "string"}}},
            {"title": "Advanced", "properties": {}}
        ]);
        new["contributes"]["views"] = json!({});
        let mut file = manifest_file();
        add_contribution_changes(&mut file, &old, &new);
        let found: Vec<(String, String, Option<String>)> = file
            .symbols
            .iter()
            .map(|s| (s.change.clone(), s.name.clone(), s.old_name.clone()))
            .collect();
        // The setting regrouped into sections is unchanged: no break.
        assert_eq!(
            found,
            [
                (
                    "renamed".into(),
                    "demo.start".into(),
                    Some("demo.run".into())
                ),
                ("removed".into(), "demo.tree".into(), None),
            ]
        );
        assert!(file
            .symbols
            .iter()
            .all(|s| s.visibility == visibility::EXPORTED));
    }
}
