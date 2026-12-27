//! What Claake asks of a program that runs models on this computer.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Lengths of conversation offered for a model, in tokens.
pub const CONTEXTS: [u32; 5] = [16_384, 32_768, 65_536, 131_072, 262_144];

/// The instructions and the tools of Claake take about 7 000 tokens: a shorter conversation would
/// be full after a few exchanges.
pub const MIN_CONTEXT: u32 = CONTEXTS[0];

/// Longest conversation chosen without asking: room for a chat with the RLM engine.
const LONGEST_DEFAULT: u32 = 131_072;

/// A question must be answered within this time, or the model is of no use here.
pub(crate) const MEASURE_LIMIT: Duration = Duration::from_secs(300);

/// The two programs that Claake knows. The name is also that of their provider, in the chat and in RLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineId {
    /// The one that ships with Claake.
    Local,
    Ollama,
}

impl EngineId {
    pub const ALL: [Self; 2] = [Self::Local, Self::Ollama];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Ollama => "ollama",
        }
    }

    pub fn of(provider: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|engine| engine.as_str() == provider)
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum EngineError {
    #[error("Ollama is not running")]
    Stopped,
    #[error("the local engine does not start")]
    NoStart,
    #[error("this model does not exist")]
    UnknownModel,
    #[error("this model runs on the servers of Ollama, not on this computer")]
    Remote,
    #[error("the disk is full")]
    DiskFull,
    #[error("the download was cut")]
    Cut,
    #[error("not enough memory for this model")]
    TooBig,
    #[error("no answer within {} minutes", MEASURE_LIMIT.as_secs() / 60)]
    TooSlow,
    #[error("{0}")]
    Refused(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

#[async_trait]
pub trait Engine: Send + Sync {
    fn id(&self) -> EngineId;

    /// Where it answers on this computer, and its key. The chat adds `/v1`, like RLM.
    fn address(&self) -> &str;
    fn key(&self) -> &str;

    /// The name under which it knows a model used in Claake.
    fn wire_name(&self, name: &str) -> String;

    /// The models on this computer. `used` are those that Claake knows already.
    async fn installed(&self, used: &[UsedModel]) -> Result<Vec<LocalModel>>;

    /// The names of those whose download was cut or stopped.
    async fn unfinished(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// One of them, whatever the way its name is written.
    async fn model(&self, name: &str) -> Result<LocalModel>;

    /// Downloads a model, or its newer version. Dropping the future stops the download; it goes on
    /// from there the next time.
    async fn pull(&self, name: &str, progress: &mut (dyn FnMut(Download) + Send)) -> Result<()>;

    /// Sets the length of conversation of a model for Claake. Returns what is known of it since.
    async fn prepare(&self, model: LocalModel, context: u32) -> Result<LocalModel>;

    /// Loads the model before a message. It stays in memory while the user reads and thinks.
    async fn wake(&self, used: &UsedModel) -> Result<()>;

    /// Waits until the engine lets go of an answer that Claake has cut.
    async fn settle(&self, _used: &UsedModel) {}

    /// Forgets the setting of Claake; the model stays on the computer.
    async fn forget(&self, name: &str) -> Result<()>;

    /// Removes a model from the computer, with the setting of Claake.
    async fn remove(&self, name: &str) -> Result<()>;

    /// Speed and use of tools, on two short questions asked for real.
    async fn measure(&self, model: &LocalModel) -> Result<Measure>;
}

/// A model installed on this computer. Only its names are known when the engine cannot read it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    /// Its name in its engine, such as `ministral-3:8b` or `unsloth/Qwen3.5-4B-GGUF:Q4_K_M`.
    pub name: String,
    /// The same, for the screen.
    pub label: String,
    pub size_bytes: u64,
    /// Number of parameters, when the engine says it: `8.9B`.
    pub parameters: Option<String>,
    /// The longest conversation the model accepts, in tokens.
    pub max_context: u32,
    /// Memory of the model alone, then of each token of conversation.
    pub base_bytes: u64,
    pub token_bytes: u64,
    pub supports_tools: bool,
    pub supports_images: bool,
    pub supports_thinking: bool,
}

impl LocalModel {
    /// Everything Claake does goes through tools, and its instructions need some room.
    pub fn fits_claake(&self) -> bool {
        self.supports_tools && self.max_context >= MIN_CONTEXT
    }

    /// Memory taken by the model with a conversation of this length.
    pub fn memory_bytes(&self, context: u32) -> u64 {
        self.base_bytes + u64::from(context) * self.token_bytes
    }
}

/// A model that the user chose for Claake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsedModel {
    pub engine: EngineId,
    #[serde(flatten)]
    pub model: LocalModel,
    /// Length of conversation that Claake asks the engine to open.
    pub context_window: u32,
    #[serde(default)]
    pub measure: Option<Measure>,
}

/// What the model really does on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Measure {
    pub read_per_second: f64,
    pub write_per_second: f64,
    pub uses_tools: bool,
    pub memory_bytes: u64,
    /// Part of that memory on the graphics card, from 0 to 1.
    pub on_graphics: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub received: u64,
    pub total: u64,
}

/// The longest usual conversation that fits in `room`, next to the model itself.
pub fn default_context(model: &LocalModel, room: u64) -> u32 {
    CONTEXTS
        .into_iter()
        .filter(|context| *context <= model.max_context.min(LONGEST_DEFAULT) && model.memory_bytes(*context) <= room)
        .max()
        .unwrap_or(MIN_CONTEXT)
}

/// Two questions that show the speed of a model: one to read, with a tool to use, and one to write.
pub(crate) fn questions() -> [Value; 2] {
    // A new start each time: an engine keeps what it has already read, and the speed would be false.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let rules = "The project has rules about its files, its tests and its style. Keep each change small and check it. ".repeat(30);
    let read = json!({
        "messages": [
            { "role": "system", "content": format!("Session {now}. You are an assistant with tools. {rules}") },
            { "role": "user", "content": "What does the file notes/plan.txt say? Read it with your tool." },
        ],
        "tools": [{ "type": "function", "function": {
            "name": "read_file",
            "description": "Reads a file of the project",
            "parameters": { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] },
        } }],
    });
    let write = json!({
        "messages": [{ "role": "user", "content": "Write the numbers from 1 to 60 in digits, separated by spaces." }],
    });
    [read, write]
}

/// The most that each answer may take, in tokens.
pub(crate) const ANSWERS: [u32; 2] = [300, 80];

/// Whether the first question was answered with the tool. Its arguments come as an object, or written in JSON.
pub(crate) fn uses_the_tool(message: &Value) -> bool {
    message["tool_calls"].as_array().is_some_and(|calls| {
        calls.iter().map(|call| &call["function"]).any(|call| {
            call["name"] == "read_file" && call["arguments"].to_string().contains("plan.txt")
        })
    })
}

/// A proxy set for the internet must not stand between Claake and this same computer.
pub(crate) fn local_client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tool_is_recognised_in_both_forms() {
        let call = |arguments: Value| json!({ "tool_calls": [{ "function": { "name": "read_file", "arguments": arguments } }] });
        assert!(uses_the_tool(&call(json!({ "path": "notes/plan.txt" }))));
        assert!(uses_the_tool(&call(json!("{\"path\": \"notes/plan.txt\"}"))));
        assert!(!uses_the_tool(&call(json!({ "path": "other.txt" }))));
        assert!(!uses_the_tool(&json!({ "content": "The file says…" })));
    }
}
