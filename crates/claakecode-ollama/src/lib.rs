//! Models that run on this computer. Ollama runs them; Claake never contains one.
//!
//! - `server`: Ollama's own API (what is installed, adding, preparing, measuring, removing);
//! - `provider`: the chat of Claake Code and Claake Taff;
//! - `machine`: what this computer offers to a model;
//! - `suggested`: the list of advised models, kept on GitHub.

mod machine;
mod provider;
mod server;
mod suggested;

pub use machine::{Graphics, Machine};
pub use provider::OllamaProvider;
pub use server::{
    default_context, prepared_name, Download, LocalModel, Measure, Server, ServerError, UsedModel, ADDRESS, CONTEXTS,
    MIN_CONTEXT,
};
pub use suggested::{parse as parse_suggested, Suggestion};

pub const PROVIDER_ID: &str = "ollama";
