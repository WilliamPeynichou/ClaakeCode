//! Ollama's own API.

use std::{collections::HashMap, time::Duration};

use futures::StreamExt;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Where Ollama listens on this computer.
pub const ADDRESS: &str = "http://127.0.0.1:11434";

/// Lengths of conversation offered for a model, in tokens.
pub const CONTEXTS: [u32; 5] = [16_384, 32_768, 65_536, 131_072, 262_144];

/// The instructions and the tools of Claake take about 7 000 tokens: a shorter conversation would
/// be full after a few exchanges.
pub const MIN_CONTEXT: u32 = CONTEXTS[0];

/// Longest conversation chosen without asking: room for a chat with the RLM engine.
const LONGEST_DEFAULT: u32 = 131_072;

/// Memory of one token of conversation, for a model that does not describe itself.
const UNKNOWN_TOKEN_BYTES: u64 = 200_000;

/// The names of the variants that Claake prepares. Ollama lists them as models of their own.
const PREPARED: &str = "claake/";

/// A question must be answered within this time, or the model is of no use here.
const MEASURE_LIMIT: Duration = Duration::from_secs(300);

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ServerError {
    #[error("Ollama is not running")]
    Stopped,
    #[error("this model does not exist")]
    UnknownModel,
    #[error("this model runs on the servers of Ollama, not on this computer")]
    Remote,
    #[error("the disk is full")]
    DiskFull,
    #[error("not enough memory for this model")]
    TooBig,
    #[error("no answer within {} minutes", MEASURE_LIMIT.as_secs() / 60)]
    TooSlow,
    #[error("{0}")]
    Refused(String),
}

type Result<T> = std::result::Result<T, ServerError>;

/// A model installed on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    /// Its name in Ollama, such as `ministral-3:8b`.
    pub name: String,
    pub size_bytes: u64,
    /// Number of parameters, as Ollama writes it: `8.9B`.
    pub parameters: Option<String>,
    /// The longest conversation the model accepts, in tokens.
    pub max_context: u32,
    /// Memory that each token of conversation takes.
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
        self.size_bytes + self.size_bytes / 10 + u64::from(context) * self.token_bytes
    }

    fn read(name: &str, size_bytes: u64, show: &Value) -> Result<Self> {
        let remote = |key: &str| show[key].as_str().is_some_and(|value| !value.is_empty());
        if remote("remote_host") || remote("remote_model") {
            return Err(ServerError::Remote);
        }
        let empty = Map::new();
        let info = show["model_info"].as_object().unwrap_or(&empty);
        let can = |capability: &str| {
            show["capabilities"].as_array().is_some_and(|list| list.iter().any(|value| value == capability))
        };
        Ok(Self {
            name: name.to_string(),
            size_bytes,
            parameters: show["details"]["parameter_size"].as_str().filter(|size| !size.is_empty()).map(str::to_string),
            max_context: architecture(info, "context_length")
                .and_then(Value::as_u64)
                .or_else(|| show["details"]["context_length"].as_u64())
                .and_then(|context| u32::try_from(context).ok())
                .unwrap_or(0),
            token_bytes: token_bytes(info),
            supports_tools: can("tools"),
            supports_images: can("vision"),
            supports_thinking: can("thinking"),
        })
    }
}

/// Ollama prefixes what it knows of a model with the name of its architecture.
fn architecture<'a>(info: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    let family = info.get("general.architecture")?.as_str()?;
    info.get(&format!("{family}.{key}"))
}

/// Two vectors per layer, in 16 bits. An upper bound: some models keep less for the older tokens.
fn token_bytes(info: &Map<String, Value>) -> u64 {
    let number = |key: &str| architecture(info, key).and_then(Value::as_u64);
    let layers = number("block_count").unwrap_or(0);
    let heads = number("attention.head_count").unwrap_or(1).max(1);
    let shared_heads = match architecture(info, "attention.head_count_kv") {
        Some(Value::Array(per_layer)) => per_layer.iter().filter_map(Value::as_u64).sum(),
        Some(value) => value.as_u64().unwrap_or(heads) * layers,
        None => heads * layers,
    };
    let head = number("embedding_length").unwrap_or(0) / heads;
    let vectors = number("attention.key_length").unwrap_or(head) + number("attention.value_length").unwrap_or(head);
    match shared_heads * vectors * 2 {
        0 => UNKNOWN_TOKEN_BYTES,
        bytes => bytes,
    }
}

/// A model that the user chose for Claake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsedModel {
    #[serde(flatten)]
    pub model: LocalModel,
    /// Length of conversation that Claake asks Ollama to open.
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

/// The variant of a model with the length of conversation chosen in Claake. Ollama opens a short
/// one on most computers and silently drops what is beyond it; its chat API has no field for that.
/// The variant only holds the setting: the files of the model are shared.
pub fn prepared_name(name: &str) -> String {
    format!("{PREPARED}{}", name.replace('/', "-"))
}

/// Ollama adds `latest` to a name without a tag.
fn full_name(name: &str) -> String {
    let name = name.trim();
    if name.rsplit('/').next().is_some_and(|last| last.contains(':')) {
        name.to_string()
    } else {
        format!("{name}:latest")
    }
}

#[derive(Deserialize)]
struct Tags {
    #[serde(default)]
    models: Vec<Tag>,
}

#[derive(Deserialize)]
struct Tag {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    remote_host: Option<String>,
}

#[derive(Clone)]
pub struct Server {
    address: String,
    http: reqwest::Client,
}

impl Server {
    pub fn new(address: impl Into<String>) -> Self {
        Self { address: address.into().trim_end_matches('/').to_string(), http: local_client() }
    }

    /// `None` when nothing answers.
    pub async fn version(&self) -> Option<String> {
        let answer = self.http.get(format!("{}/api/version", self.address)).timeout(Duration::from_secs(2)).send().await.ok()?;
        answer.json::<Value>().await.ok()?["version"].as_str().map(str::to_string)
    }

    /// The models on this computer, without those that Ollama runs elsewhere nor our variants.
    /// `used` are those that Claake knows already.
    pub async fn installed(&self, used: &[UsedModel]) -> Result<Vec<LocalModel>> {
        let mut models = Vec::new();
        for tag in self.tags().await? {
            if tag.name.starts_with(PREPARED) || tag.remote_host.is_some_and(|host| !host.is_empty()) {
                continue;
            }
            match self.describe(&tag.name, tag.size).await {
                Ok(model) => models.push(model),
                Err(ServerError::Stopped) => return Err(ServerError::Stopped),
                // Not on this computer, or removed in the meantime.
                Err(ServerError::UnknownModel | ServerError::Remote) => {}
                // Damaged, or a passing failure: the others still count, and a model used in Claake
                // stays in its list.
                Err(_) => models.extend(used.iter().find(|used| used.model.name == tag.name).map(|used| used.model.clone())),
            }
        }
        Ok(models)
    }

    /// One installed model, whatever the way its name is written.
    pub async fn model(&self, name: &str) -> Result<LocalModel> {
        let wanted = full_name(name);
        let tag = self.tags().await?.into_iter().find(|tag| tag.name.eq_ignore_ascii_case(&wanted));
        let tag = tag.ok_or(ServerError::UnknownModel)?;
        self.describe(&tag.name, tag.size).await
    }

    async fn tags(&self) -> Result<Vec<Tag>> {
        let tags: Tags = serde_json::from_value(self.call(Method::GET, "/api/tags", None).await?)
            .map_err(|error| ServerError::Refused(error.to_string()))?;
        Ok(tags.models)
    }

    async fn describe(&self, name: &str, size_bytes: u64) -> Result<LocalModel> {
        LocalModel::read(name, size_bytes, &self.call(Method::POST, "/api/show", Some(json!({ "model": name }))).await?)
    }

    /// Downloads a model, or its newer version. Dropping the future stops the download; Ollama
    /// goes on from there the next time.
    pub async fn pull(&self, name: &str, mut progress: impl FnMut(Download)) -> Result<()> {
        if name.trim().ends_with("cloud") {
            return Err(ServerError::Remote);
        }
        let response = self.send(Method::POST, "/api/pull", Some(json!({ "model": name.trim(), "stream": true }))).await?;
        let mut body = response.bytes_stream();
        let mut layers: HashMap<String, Download> = HashMap::new();
        let mut line = Vec::new();
        let mut finished = false;
        while let Some(chunk) = body.next().await {
            for byte in chunk.map_err(|_| ServerError::Stopped)? {
                if byte != b'\n' {
                    line.push(byte);
                    continue;
                }
                let step: Value = serde_json::from_slice(&line).unwrap_or(Value::Null);
                line.clear();
                if let Some(message) = step["error"].as_str() {
                    return Err(refusal(message));
                }
                finished |= step["status"] == "success";
                if let (Some(digest), Some(total)) = (step["digest"].as_str(), step["total"].as_u64()) {
                    let received = step["completed"].as_u64().unwrap_or(0);
                    layers.insert(digest.to_string(), Download { received, total });
                    progress(layers.values().fold(Download::default(), |sum, layer| Download {
                        received: sum.received + layer.received,
                        total: sum.total + layer.total,
                    }));
                }
            }
        }
        if finished { Ok(()) } else { Err(ServerError::Stopped) }
    }

    /// Sets the length of conversation of a model for Claake (see `prepared_name`).
    pub async fn prepare(&self, name: &str, context: u32) -> Result<()> {
        let variant = json!({
            "model": prepared_name(name), "from": name, "parameters": { "num_ctx": context }, "stream": false,
        });
        self.call(Method::POST, "/api/create", Some(variant)).await.map(drop)
    }

    /// Loads the model before a message, with the length of conversation of Claake. It then stays in
    /// memory while the user reads and thinks: Ollama alone drops it after five minutes, and would
    /// have to read the whole conversation again.
    pub async fn wake(&self, used: &UsedModel) -> Result<()> {
        let load = || self.call(Method::POST, "/api/generate", Some(json!({ "model": prepared_name(&used.model.name), "keep_alive": "30m" })));
        match load().await {
            // Our variant is gone, for instance after a new installation of Ollama.
            Err(ServerError::UnknownModel) => {
                self.prepare(&used.model.name, used.context_window).await?;
                load().await.map(drop)
            }
            loaded => loaded.map(drop),
        }
    }

    /// Forgets the setting of Claake; the model stays installed.
    pub async fn forget(&self, name: &str) -> Result<()> {
        self.delete(&prepared_name(name)).await
    }

    /// Removes a model from the computer, with the setting of Claake.
    pub async fn remove(&self, name: &str) -> Result<()> {
        self.forget(name).await?;
        self.delete(name).await
    }

    async fn delete(&self, name: &str) -> Result<()> {
        match self.call(Method::DELETE, "/api/delete", Some(json!({ "model": name }))).await {
            Ok(_) | Err(ServerError::UnknownModel) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Speed and use of tools, on two short questions asked for real.
    pub async fn measure(&self, model: &LocalModel) -> Result<Measure> {
        tokio::time::timeout(MEASURE_LIMIT, self.ask_two_questions(model)).await.unwrap_or(Err(ServerError::TooSlow))
    }

    async fn ask_two_questions(&self, model: &LocalModel) -> Result<Measure> {
        // A new start each time: Ollama keeps what it has already read, and the speed would be false.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let rules = "The project has rules about its files, its tests and its style. Keep each change small and check it. ".repeat(30);
        let mut read = json!({
            "messages": [
                { "role": "system", "content": format!("Session {now}. You are an assistant with tools. {rules}") },
                { "role": "user", "content": "What does the file notes/plan.txt say? Read it with your tool." },
            ],
            "tools": [{ "type": "function", "function": {
                "name": "read_file",
                "description": "Reads a file of the project",
                "parameters": { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] },
            } }],
            "options": { "num_predict": 300, "temperature": 0 },
        });
        let mut write = json!({
            "messages": [{ "role": "user", "content": "Write the numbers from 1 to 60 in digits, separated by spaces." }],
            "options": { "num_predict": 80, "temperature": 0 },
        });
        for question in [&mut read, &mut write] {
            question["model"] = json!(prepared_name(&model.name));
            question["stream"] = json!(false);
            if model.supports_thinking {
                question["think"] = json!(false);
            }
        }
        let read = self.call(Method::POST, "/api/chat", Some(read)).await?;
        let write = self.call(Method::POST, "/api/chat", Some(write)).await?;
        let loaded = self.call(Method::GET, "/api/ps", None).await?;
        let wanted = full_name(&prepared_name(&model.name));
        let loaded = loaded["models"].as_array().and_then(|list| list.iter().find(|entry| entry["name"] == wanted.as_str()).cloned());
        let memory = |key: &str| loaded.as_ref().and_then(|entry| entry[key].as_u64()).unwrap_or(0);
        Ok(Measure {
            read_per_second: per_second(&read, "prompt_eval"),
            write_per_second: per_second(&write, "eval"),
            uses_tools: read["message"]["tool_calls"].as_array().is_some_and(|calls| {
                calls.iter().any(|call| {
                    call["function"]["name"] == "read_file"
                        && call["function"]["arguments"]["path"].as_str().is_some_and(|path| path.contains("plan.txt"))
                })
            }),
            memory_bytes: memory("size"),
            on_graphics: if memory("size") == 0 { 0.0 } else { memory("size_vram") as f64 / memory("size") as f64 },
        })
    }

    async fn call(&self, method: Method, route: &str, body: Option<Value>) -> Result<Value> {
        let bytes = self.send(method, route, body).await?.bytes().await.map_err(|_| ServerError::Stopped)?;
        // Some answers have no body.
        let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        match value["error"].as_str() {
            Some(message) => Err(refusal(message)),
            None => Ok(value),
        }
    }

    async fn send(&self, method: Method, route: &str, body: Option<Value>) -> Result<reqwest::Response> {
        let mut request = self.http.request(method, format!("{}{route}", self.address));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|_| ServerError::Stopped)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let message = body["error"].as_str().map_or_else(|| format!("HTTP {status}"), str::to_string);
        Err(if status == reqwest::StatusCode::NOT_FOUND { ServerError::UnknownModel } else { refusal(&message) })
    }
}

/// A proxy set for the internet must not stand between Claake and this same computer.
pub(crate) fn local_client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap_or_default()
}

fn refusal(message: &str) -> ServerError {
    if message.contains("file does not exist") || message.contains("not found") {
        ServerError::UnknownModel
    } else if message.contains("no space left") || message.contains("not enough space") {
        ServerError::DiskFull
    } else if message.contains("system memory") || message.contains("out of memory") {
        ServerError::TooBig
    } else {
        ServerError::Refused(message.to_string())
    }
}

fn per_second(answer: &Value, step: &str) -> f64 {
    let tokens = answer[format!("{step}_count")].as_f64().unwrap_or(0.0);
    let seconds = answer[format!("{step}_duration")].as_f64().unwrap_or(0.0) / 1e9;
    if seconds > 0.0 { tokens / seconds } else { 0.0 }
}
