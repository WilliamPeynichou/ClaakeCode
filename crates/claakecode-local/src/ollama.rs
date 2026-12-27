//! Ollama, for those who have it. Its own API; the chat goes through `provider`.

use std::{collections::HashMap, time::Duration};

use async_trait::async_trait;
use futures::StreamExt;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::engine::{
    local_client, questions, uses_the_tool, Download, Engine, EngineError, EngineId, LocalModel, Measure, Result, UsedModel,
    ANSWERS, MEASURE_LIMIT,
};

/// Where it listens on this computer.
pub const OLLAMA_ADDRESS: &str = "http://127.0.0.1:11434";

/// Memory of one token of conversation, for a model that does not describe itself.
const UNKNOWN_TOKEN_BYTES: u64 = 200_000;

/// The names of the variants that Claake prepares. Ollama lists them as models of their own.
const PREPARED: &str = "claake/";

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

fn read(name: &str, size_bytes: u64, show: &Value) -> Result<LocalModel> {
    let remote = |key: &str| show[key].as_str().is_some_and(|value| !value.is_empty());
    if remote("remote_host") || remote("remote_model") {
        return Err(EngineError::Remote);
    }
    let empty = Map::new();
    let info = show["model_info"].as_object().unwrap_or(&empty);
    let can = |capability: &str| {
        show["capabilities"].as_array().is_some_and(|list| list.iter().any(|value| value == capability))
    };
    Ok(LocalModel {
        name: name.to_string(),
        label: name.trim_end_matches(":latest").to_string(),
        size_bytes,
        // The rest is what it computes with.
        base_bytes: size_bytes + size_bytes / 10,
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

/// The variant of a model with the length of conversation chosen in Claake. Ollama opens a short
/// one on most computers and silently drops what is beyond it; its chat API has no field for that.
/// The variant only holds the setting: the files of the model are shared.
pub(crate) fn prepared_name(name: &str) -> String {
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
pub struct Ollama {
    address: String,
    http: reqwest::Client,
}

impl Ollama {
    pub fn new(address: impl Into<String>) -> Self {
        Self { address: address.into().trim_end_matches('/').to_string(), http: local_client() }
    }

    /// `None` when nothing answers.
    pub async fn version(&self) -> Option<String> {
        let answer = self.http.get(format!("{}/api/version", self.address)).timeout(Duration::from_secs(2)).send().await.ok()?;
        answer.json::<Value>().await.ok()?["version"].as_str().map(str::to_string)
    }

    async fn tags(&self) -> Result<Vec<Tag>> {
        let tags: Tags = serde_json::from_value(self.call(Method::GET, "/api/tags", None).await?)
            .map_err(|error| EngineError::Refused(error.to_string()))?;
        Ok(tags.models)
    }

    async fn describe(&self, name: &str, size_bytes: u64) -> Result<LocalModel> {
        read(name, size_bytes, &self.call(Method::POST, "/api/show", Some(json!({ "model": name }))).await?)
    }

    async fn create(&self, name: &str, context: u32) -> Result<()> {
        let variant = json!({
            "model": prepared_name(name), "from": name, "parameters": { "num_ctx": context }, "stream": false,
        });
        self.call(Method::POST, "/api/create", Some(variant)).await.map(drop)
    }

    async fn delete(&self, name: &str) -> Result<()> {
        match self.call(Method::DELETE, "/api/delete", Some(json!({ "model": name }))).await {
            Ok(_) | Err(EngineError::UnknownModel) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn ask_two_questions(&self, model: &LocalModel) -> Result<Measure> {
        let mut answers = Vec::new();
        for (mut question, most) in questions().into_iter().zip(ANSWERS) {
            question["model"] = json!(prepared_name(&model.name));
            question["stream"] = json!(false);
            question["options"] = json!({ "num_predict": most, "temperature": 0 });
            if model.supports_thinking {
                question["think"] = json!(false);
            }
            answers.push(self.call(Method::POST, "/api/chat", Some(question)).await?);
        }
        let loaded = self.call(Method::GET, "/api/ps", None).await?;
        let wanted = full_name(&prepared_name(&model.name));
        let loaded = loaded["models"].as_array().and_then(|list| list.iter().find(|entry| entry["name"] == wanted.as_str()).cloned());
        let memory = |key: &str| loaded.as_ref().and_then(|entry| entry[key].as_u64()).unwrap_or(0);
        Ok(Measure {
            read_per_second: per_second(&answers[0], "prompt_eval"),
            write_per_second: per_second(&answers[1], "eval"),
            uses_tools: uses_the_tool(&answers[0]["message"]),
            memory_bytes: memory("size"),
            on_graphics: if memory("size") == 0 { 0.0 } else { memory("size_vram") as f64 / memory("size") as f64 },
        })
    }

    async fn call(&self, method: Method, route: &str, body: Option<Value>) -> Result<Value> {
        let bytes = self.send(method, route, body).await?.bytes().await.map_err(|_| EngineError::Stopped)?;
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
        let response = request.send().await.map_err(|_| EngineError::Stopped)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let message = body["error"].as_str().map_or_else(|| format!("HTTP {status}"), str::to_string);
        Err(if status == reqwest::StatusCode::NOT_FOUND { EngineError::UnknownModel } else { refusal(&message) })
    }
}

#[async_trait]
impl Engine for Ollama {
    fn id(&self) -> EngineId {
        EngineId::Ollama
    }

    fn address(&self) -> &str {
        &self.address
    }

    /// It has none, but RLM wants one for every provider.
    fn key(&self) -> &str {
        "local"
    }

    fn wire_name(&self, name: &str) -> String {
        prepared_name(name)
    }

    /// Without those that Ollama runs elsewhere, nor our variants.
    async fn installed(&self, used: &[UsedModel]) -> Result<Vec<LocalModel>> {
        let mut models = Vec::new();
        for tag in self.tags().await? {
            if tag.name.starts_with(PREPARED) || tag.remote_host.is_some_and(|host| !host.is_empty()) {
                continue;
            }
            match self.describe(&tag.name, tag.size).await {
                Ok(model) => models.push(model),
                Err(EngineError::Stopped) => return Err(EngineError::Stopped),
                // Not on this computer, or removed in the meantime.
                Err(EngineError::UnknownModel | EngineError::Remote) => {}
                // Damaged, or a passing failure: the others still count, and a model used in Claake
                // stays in its list.
                Err(_) => models.extend(used.iter().find(|used| used.model.name == tag.name).map(|used| used.model.clone())),
            }
        }
        Ok(models)
    }

    async fn model(&self, name: &str) -> Result<LocalModel> {
        let wanted = full_name(name);
        let tag = self.tags().await?.into_iter().find(|tag| tag.name.eq_ignore_ascii_case(&wanted));
        let tag = tag.ok_or(EngineError::UnknownModel)?;
        self.describe(&tag.name, tag.size).await
    }

    async fn pull(&self, name: &str, progress: &mut (dyn FnMut(Download) + Send)) -> Result<()> {
        if name.trim().ends_with("cloud") {
            return Err(EngineError::Remote);
        }
        let response = self.send(Method::POST, "/api/pull", Some(json!({ "model": name.trim(), "stream": true }))).await?;
        let mut body = response.bytes_stream();
        let mut layers: HashMap<String, Download> = HashMap::new();
        let mut line = Vec::new();
        let mut finished = false;
        while let Some(chunk) = body.next().await {
            for byte in chunk.map_err(|_| EngineError::Stopped)? {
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
        if finished { Ok(()) } else { Err(EngineError::Stopped) }
    }

    async fn prepare(&self, model: LocalModel, context: u32) -> Result<LocalModel> {
        self.create(&model.name, context).await.map(|()| model)
    }

    /// Ollama alone drops a model after five minutes, and would then read the whole conversation again.
    async fn wake(&self, used: &UsedModel) -> Result<()> {
        let load = || self.call(Method::POST, "/api/generate", Some(json!({ "model": prepared_name(&used.model.name), "keep_alive": "30m" })));
        match load().await {
            // Our variant is gone, for instance after a new installation of Ollama.
            Err(EngineError::UnknownModel) => {
                self.create(&used.model.name, used.context_window).await?;
                load().await.map(drop)
            }
            loaded => loaded.map(drop),
        }
    }

    async fn forget(&self, name: &str) -> Result<()> {
        self.delete(&prepared_name(name)).await
    }

    async fn remove(&self, name: &str) -> Result<()> {
        self.forget(name).await?;
        self.delete(name).await
    }

    async fn measure(&self, model: &LocalModel) -> Result<Measure> {
        tokio::time::timeout(MEASURE_LIMIT, self.ask_two_questions(model)).await.unwrap_or(Err(EngineError::TooSlow))
    }
}

fn refusal(message: &str) -> EngineError {
    if message.contains("file does not exist") || message.contains("not found") {
        EngineError::UnknownModel
    } else if message.contains("no space left") || message.contains("not enough space") {
        EngineError::DiskFull
    } else if message.contains("system memory") || message.contains("out of memory") {
        EngineError::TooBig
    } else {
        EngineError::Refused(message.to_string())
    }
}

fn per_second(answer: &Value, step: &str) -> f64 {
    let tokens = answer[format!("{step}_count")].as_f64().unwrap_or(0.0);
    let seconds = answer[format!("{step}_duration")].as_f64().unwrap_or(0.0) / 1e9;
    if seconds > 0.0 { tokens / seconds } else { 0.0 }
}
