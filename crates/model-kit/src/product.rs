use crate::{Provider, ProviderConfig};

/// The program that calls the models. Everything a user or a model reads about the caller, and
/// every setting name, comes from here.
pub struct Product {
    /// The name models are told, such as `Sorter`.
    pub name: &'static str,
    /// The lower-case name in logs, audit records and, in capitals, environment variables.
    pub id: &'static str,
    /// Tasks that keep their own name in prompts and logs. Any other task given to
    /// [`Provider::summarize`] is called `summarize`.
    pub tasks: &'static [&'static str],
    /// The system prompt for a task.
    pub system_prompt: fn(task: &str) -> &'static str,
    /// Tells a coding agent what to answer with. Not used for a request that has a schema.
    pub agent_output: fn(task: &str) -> &'static str,
    /// Builds a provider that this crate does not know, by its lower-case name.
    pub other: fn(name: &str, config: &ProviderConfig) -> Option<Box<dyn Provider>>,
    /// Wraps each provider as it is built, for example to check a policy before each call.
    pub wrap: fn(name: &str, provider: Box<dyn Provider>) -> Box<dyn Provider>,
}

impl Product {
    /// A product with no prompts, tasks or providers of its own.
    pub const fn new(name: &'static str, id: &'static str) -> Product {
        Product {
            name,
            id,
            tasks: &[],
            system_prompt: |_| "",
            agent_output: |_| "Return only the answer. Do not include commentary.",
            other: |_, _| None,
            wrap: |_, provider| provider,
        }
    }

    /// The value of one of the product's settings: `OLLAMA_MODEL` is `SORTER_OLLAMA_MODEL` for
    /// a product with the id `sorter`.
    pub fn env(&self, name: &str) -> Option<String> {
        let prefix = self.id.to_uppercase().replace('-', "_");
        std::env::var(format!("{prefix}_{name}")).ok()
    }

    /// The name `summarize` gives a task.
    pub(crate) fn task<'a>(&self, task: &'a str) -> &'a str {
        if self.tasks.contains(&task) {
            task
        } else {
            "summarize"
        }
    }

    /// The same for coding agents and GitHub Models, which have no separate model for `suggest`.
    pub(crate) fn agent_task<'a>(&self, task: &'a str) -> &'a str {
        match task {
            "suggest" => "summarize",
            task => self.task(task),
        }
    }
}
