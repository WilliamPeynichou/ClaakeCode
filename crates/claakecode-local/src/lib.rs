//! Models that run on this computer. Claake ships an engine but no model, and can also use Ollama.
//!
//! - `engine`: what Claake asks of either;
//! - `builtin`: the engine that ships with Claake;
//! - `ollama`: Ollama's own API;
//! - `provider`: the chat of Claake Code and Claake Taff;
//! - `machine`: what this computer offers to a model;
//! - `suggested`: the list of advised models, kept on GitHub.

mod builtin;
mod engine;
mod machine;
mod ollama;
mod provider;
mod suggested;

pub use builtin::Builtin;
pub use engine::{
    default_context, Download, Engine, EngineError, EngineId, LocalModel, Measure, UsedModel, CONTEXTS, MIN_CONTEXT,
};
pub use machine::{Graphics, Machine};
pub use ollama::{Ollama, OLLAMA_ADDRESS};
pub use provider::LocalProvider;
pub use suggested::{parse as parse_suggested, Suggestion};
