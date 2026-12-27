//! Verlato: semantic release notes powered by IntentumDiff.
//!
//! The Rust implementation links the IntentumDiff engine in-process and owns the
//! deterministic release-note pipeline (collection, grouping, semantic evidence,
//! classification, reconciliation, drafts, review state and the editor service), every model
//! provider, suggestions in every strategy, commit intents, the maintenance commands and the
//! MCP server. The `verlato` executable and the `verlato` Python package (PyO3 bindings in
//! `crates/verlato-python`) both run [`cli::run`]; see `docs/technical/rust-migration.md`.
//!
//! Embedding binaries (such as Verlato Enterprise) depend on this crate as a git dependency and
//! run [`cli::run_with`] with their [`extensions::Extensions`]: forge adapters, model providers,
//! a policy hook, event sinks, extra subcommands and service methods. The public API is the
//! modules below; everything an extension needs is re-exported from [`extensions`],
//! [`providers`], [`models`], [`git`] and [`pipeline`]. See `docs/open-core.md`.

pub mod adaptive;
pub mod assist;
pub mod bump;
pub mod changelog;
pub mod classifier;
pub mod cli;
pub mod config;
pub mod drafts;
pub mod engine;
pub mod evidence;
pub mod extensions;
pub mod fragments;
pub mod git;
pub mod grouper;
pub mod handoff;
pub mod history;
pub mod intents;
pub mod maintenance;
pub mod manifest;
pub mod mcp;
pub mod models;
pub mod pipeline;
pub mod prose;
pub mod providers;
pub mod pulls;
pub mod rules;
pub mod semantic;
pub mod service;
pub mod store;
pub mod suggest;
pub mod suggestion_cache;
pub mod suggestion_tools;
pub mod visibility;
pub mod vocab;

pub use model_kit::pyjson;
