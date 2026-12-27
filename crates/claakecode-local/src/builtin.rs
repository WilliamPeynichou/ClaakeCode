//! The engine that ships with Claake: `llama-server`, of llama.cpp. It downloads models from Hugging Face into the folder
//! of Claake, and loads one at a time, when it is asked for.
//!
//! It starts with the first question, on an address and with a key of its own, and ends with Claake.

use std::{
    collections::BTreeMap,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use futures::StreamExt;
use reqwest::Method;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::engine::{
    local_client, questions, uses_the_tool, Download, Engine, EngineError, EngineId, LocalModel, Measure, Result, UsedModel,
    ANSWERS, MEASURE_LIMIT,
};
use crate::machine::Machine;

/// Each model used in Claake, a second time under a name of its own, with the length of conversation chosen: a setting under
/// the name of the model itself would make it impossible to remove. The engine reads this file. It then answers without
/// asking Hugging Face for a newer model each time.
const SETTINGS: &str = "models.ini";
/// Twenty seconds: another conversation may be the one that answers.
const SETTLE_STEPS: u32 = 200;
const VARIANT: &str = "claake/";
const LOG: &str = "engine.log";

/// A template that mentions one of these lets the model think before it answers.
const THINKING: [&str; 5] = ["enable_thinking", "reasoning_effort", "<think>", "[THINK]", "<|channel|>"];

pub struct Builtin {
    /// `None` when a test plays the engine.
    program: Option<PathBuf>,
    folder: PathBuf,
    address: String,
    key: String,
    http: reqwest::Client,
    process: Mutex<Option<Process>>,
    settings: Mutex<()>,
}

impl Builtin {
    /// `folder` keeps the models. Nothing starts yet.
    pub fn new(program: PathBuf, folder: PathBuf) -> std::io::Result<Self> {
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        Ok(Self { program: Some(program), ..Self::played(&format!("http://127.0.0.1:{port}"), folder) })
    }

    /// An engine that runs already.
    pub fn played(address: &str, folder: PathBuf) -> Self {
        Self {
            program: None, folder, address: address.into(), key: uuid::Uuid::new_v4().simple().to_string(), http: local_client(),
            process: Mutex::default(), settings: Mutex::default(),
        }
    }

    async fn start(&self) -> Result<()> {
        let Some(program) = &self.program else { return Ok(()) };
        let mut process = self.process.lock().await;
        if process.as_mut().is_some_and(Process::runs) {
            return Ok(());
        }
        *process = None;
        let graphics = tokio::task::spawn_blocking(|| Machine::detect().graphics.is_some()).await.unwrap_or(false);
        let mut started = self.spawn(program, graphics).map_err(|_| EngineError::NoStart)?;
        let health = format!("{}/health", self.address);
        while started.runs() {
            if self.http.get(&health).send().await.is_ok_and(|answer| answer.status().is_success()) {
                *process = Some(started);
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(EngineError::NoStart)
    }

    fn spawn(&self, program: &Path, graphics: bool) -> std::io::Result<Process> {
        std::fs::create_dir_all(&self.folder)?;
        let settings = self.folder.join(SETTINGS);
        if !settings.exists() {
            std::fs::write(&settings, "version = 1\n")?;
        }
        let log = std::fs::File::create(self.folder.join(LOG))?;
        let port = self.address.rsplit(':').next().unwrap_or_default();
        let mut command = Command::new(program);
        claakecode_core::computer::clean(&mut command)
            .args(["--host", "127.0.0.1", "--port", port, "--no-webui", "--models-max", "1"])
            .arg("--models-preset")
            .arg(settings)
            // The engine says how much memory each model takes.
            .args(["--models-memory-margin", "1"])
            // A title or a summary must not make it forget the conversation it has read. Both share
            // the length chosen, instead of half of it each.
            .args(["--parallel", "2", "--kv-unified", "--cache-ram", &kept_conversations_mib().to_string()])
            .args(["--sleep-idle-seconds", "1800"])
            // It looks for a stop between two batches: ten seconds instead of forty, without a graphics card.
            .args(["--batch-size", "512"])
            // The graphics of an ordinary processor are not always faster, nor always right.
            .args(if graphics { &[][..] } else { &["--device", "none"] })
            .env("LLAMA_API_KEY", &self.key)
            .env("LLAMA_CACHE", self.folder.join("models"))
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        Process::start(command)
    }

    fn contexts(&self) -> BTreeMap<String, u32> {
        let text = std::fs::read_to_string(self.folder.join(SETTINGS)).unwrap_or_default();
        let mut contexts = BTreeMap::new();
        let mut name = "";
        for line in text.lines() {
            if let Some(section) = line.strip_prefix('[').and_then(|rest| rest.strip_prefix(VARIANT)?.strip_suffix(']')) {
                name = section;
            } else if let Some(tokens) = line.strip_prefix("c = ").and_then(|tokens| tokens.parse().ok()) {
                contexts.insert(name.to_string(), tokens);
            }
        }
        contexts
    }

    async fn set_context(&self, name: &str, context: Option<u32>) -> Result<()> {
        let _one = self.settings.lock().await;
        let mut contexts = self.contexts();
        if contexts.get(name).copied() == context {
            return Ok(());
        }
        match context {
            Some(tokens) => contexts.insert(name.to_string(), tokens),
            None => contexts.remove(name),
        };
        let sections: String = contexts.iter().map(|(name, tokens)| format!("\n[{VARIANT}{name}]\nhf-repo = {name}\noffline = true\nc = {tokens}\n")).collect();
        std::fs::create_dir_all(&self.folder)
            .and_then(|()| std::fs::write(self.folder.join(SETTINGS), format!("version = 1\n{sections}")))
            .map_err(|error| EngineError::Refused(error.to_string()))?;
        self.call(Method::GET, "/models?reload=1", None).await.map(drop)
    }

    async fn all(&self) -> Result<Vec<Value>> {
        let mut answer = self.call(Method::GET, "/models", None).await?;
        Ok(answer["data"].as_array_mut().map(std::mem::take).unwrap_or_default())
    }

    /// The models that are here in full.
    async fn entries(&self) -> Result<Vec<Value>> {
        let here = |entry: &Value| entry["source"] == "cache" && !is(entry, &["downloading", "incomplete"]);
        Ok(self.all().await?.into_iter().filter(here).collect())
    }

    /// The same, once the engine has measured the memory of those that `wanted` retains.
    async fn measured(&self, wanted: impl Fn(&str) -> bool) -> Result<Vec<Value>> {
        let start = Instant::now();
        loop {
            let entries = self.entries().await?;
            let waits = |entry: &Value| {
                entry["id"].as_str().is_some_and(&wanted) && ["unmeasured", "measuring"].iter().any(|state| entry["memory"]["status"] == *state)
            };
            if !entries.iter().any(waits) || start.elapsed() > Duration::from_secs(30) {
                return Ok(entries);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// The variant of a model that is here.
    async fn variant(&self, name: &str) -> Result<Value> {
        let mut all = self.all().await?;
        let place = |id: &str| all.iter().position(|entry| entry["id"] == id).ok_or(EngineError::UnknownModel);
        place(name)?;
        let variant = place(&self.wire_name(name))?;
        Ok(all.swap_remove(variant))
    }

    /// Returns once the model can answer. A long wait for a large model on a slow disk.
    async fn load(&self, name: &str) -> Result<()> {
        let ready = |entry: &Value| is(entry, &["loaded", "sleeping"]);
        if ready(&self.variant(name).await?) {
            return Ok(());
        }
        self.call(Method::POST, "/models/load", Some(json!({ "model": self.wire_name(name) }))).await?;
        loop {
            let entry = self.variant(name).await?;
            if ready(&entry) {
                return Ok(());
            }
            if entry["status"]["failed"] == true {
                return Err(self.why_it_failed());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    fn end_of_log(&self, length: usize) -> String {
        let log = std::fs::read(self.folder.join(LOG)).unwrap_or_default();
        String::from_utf8_lossy(&log[log.len().saturating_sub(length)..]).to_lowercase()
    }

    fn why_it_failed(&self) -> EngineError {
        let end = self.end_of_log(8_000);
        if end.contains("alloc") || end.contains("out of memory") || end.contains("outofdevicememory") {
            EngineError::TooBig
        } else {
            EngineError::Refused("this model does not start here".into())
        }
    }

    async fn ask_two_questions(&self, model: &LocalModel) -> Result<Measure> {
        let mut answers = Vec::new();
        for (mut question, most) in questions().into_iter().zip(ANSWERS) {
            question["model"] = json!(self.wire_name(&model.name));
            question["max_tokens"] = json!(most);
            question["temperature"] = json!(0);
            question["reasoning_effort"] = json!("none");
            answers.push(self.call(Method::POST, "/v1/chat/completions", Some(question)).await?);
        }
        let speed = |answer: &Value, step: &str| answer["timings"][step].as_f64().unwrap_or(0.0);
        let entry = self.variant(&model.name).await?;
        let taken = |kind: Option<&str>| -> u64 {
            let devices = entry["memory"]["effective"]["devices"].as_array().into_iter().flatten();
            devices.filter(|device| kind.map_or(true, |kind| device["kind"] == kind)).map(|device| bytes(device, &["model", "context", "compute"])).sum()
        };
        Ok(Measure {
            read_per_second: speed(&answers[0], "prompt_per_second"),
            write_per_second: speed(&answers[1], "predicted_per_second"),
            uses_tools: uses_the_tool(&answers[0]["choices"][0]["message"]),
            memory_bytes: taken(None),
            on_graphics: if taken(None) == 0 { 0.0 } else { taken(Some("device")) as f64 / taken(None) as f64 },
        })
    }

    async fn call(&self, method: Method, route: &str, body: Option<Value>) -> Result<Value> {
        self.send(method, route, body).await?.json().await.map_err(|_| EngineError::NoStart)
    }

    async fn send(&self, method: Method, route: &str, body: Option<Value>) -> Result<reqwest::Response> {
        self.start().await?;
        let mut request = self.http.request(method, format!("{}{route}", self.address)).bearer_auth(&self.key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|_| EngineError::NoStart)?;
        if response.status().is_success() {
            return Ok(response);
        }
        let body: Value = response.json().await.unwrap_or(Value::Null);
        Err(refusal(body["error"]["message"].as_str().unwrap_or("the local engine refused")))
    }
}

#[async_trait]
impl Engine for Builtin {
    fn id(&self) -> EngineId {
        EngineId::Local
    }

    fn address(&self) -> &str {
        &self.address
    }

    fn key(&self) -> &str {
        &self.key
    }

    fn wire_name(&self, name: &str) -> String {
        format!("{VARIANT}{name}")
    }

    async fn installed(&self, used: &[UsedModel]) -> Result<Vec<LocalModel>> {
        let known = |name: &str| used.iter().find(|used| used.engine == EngineId::Local && used.model.name == name);
        let entries = self.measured(|name| known(name).is_none()).await?;
        Ok(entries.iter().filter_map(|entry| known(entry["id"].as_str()?).map_or_else(|| read(entry), |used| Some(used.model.clone()))).collect())
    }

    async fn unfinished(&self) -> Result<Vec<String>> {
        Ok(self.all().await?.iter().filter(|entry| is(entry, &["incomplete"])).filter_map(|entry| entry["id"].as_str().map(str::to_string)).collect())
    }

    /// The compression (`:Q4_K_M`) may be left out, or be written another way in the name of the file: the first one that is here is taken.
    async fn model(&self, name: &str) -> Result<LocalModel> {
        let wanted = name.trim().to_lowercase();
        let source = |id: &str| id.split(':').next().unwrap_or_default().to_lowercase();
        let same_source = |id: &str| source(id) == source(&wanted);
        let entries = self.measured(same_source).await?;
        let find = |named: &dyn Fn(&str) -> bool| entries.iter().find(|entry| entry["id"].as_str().is_some_and(named));
        find(&|id| id.to_lowercase() == wanted).or_else(|| find(&same_source)).and_then(read).ok_or(EngineError::UnknownModel)
    }

    async fn pull(&self, name: &str, progress: &mut (dyn FnMut(Download) + Send)) -> Result<()> {
        /// The engine downloads on its own: it must be told to stop.
        struct Asked<'a>(&'a Builtin, &'a str, bool);
        impl Drop for Asked<'_> {
            fn drop(&mut self) {
                if !self.2 {
                    let Self(engine, name, _) = self;
                    let stop = engine.http.post(format!("{}/models/unload", engine.address)).bearer_auth(&engine.key).json(&json!({ "model": name }));
                    tokio::spawn(stop.send());
                }
            }
        }

        let name = name.trim();
        // The events first, or the end of a small download would be missed.
        let mut events = self.send(Method::GET, "/models/sse", None).await?.bytes_stream();
        self.call(Method::POST, "/models", Some(json!({ "model": name, "sidecars": [] }))).await.map_err(|error| {
            // Without internet, or when Hugging Face is too busy, the engine only says that it finds no file.
            let log = self.end_of_log(800);
            if ["httplib failed", "get failed (429)", "get failed (5"].iter().any(|sign| log.contains(sign)) { EngineError::Cut } else { error }
        })?;
        let mut asked = Asked(self, name, false);
        let mut line = Vec::new();
        while let Some(chunk) = events.next().await {
            for byte in chunk.map_err(|_| EngineError::Cut)? {
                if byte != b'\n' {
                    line.push(byte);
                    continue;
                }
                let event: Value = line.strip_prefix(b"data: ").and_then(|data| serde_json::from_slice(data).ok()).unwrap_or(Value::Null);
                line.clear();
                if !event["model"].as_str().is_some_and(|model| model.eq_ignore_ascii_case(name)) {
                    continue;
                }
                match event["event"].as_str() {
                    Some("download_progress") => {
                        let files = event["data"]["progress"].as_object().into_iter().flat_map(|files| files.values());
                        progress(files.fold(Download::default(), |sum, file| Download {
                            received: sum.received + bytes(file, &["done"]),
                            total: sum.total + bytes(file, &["total"]),
                        }));
                    }
                    Some("download_finished") => {
                        asked.2 = true;
                        return Ok(());
                    }
                    Some("download_failed") => {
                        asked.2 = true;
                        return Err(match event["data"]["error"].as_str().or_else(|| event["data"]["message"].as_str()).map(refusal) {
                            Some(EngineError::DiskFull) => EngineError::DiskFull,
                            _ => EngineError::Cut,
                        });
                    }
                    _ => {}
                }
            }
        }
        Err(EngineError::Cut)
    }

    /// Starts the model once: it is better to know here than with the first message that it does not hold.
    async fn prepare(&self, model: LocalModel, context: u32) -> Result<LocalModel> {
        let before = self.contexts().get(&model.name).copied();
        self.set_context(&model.name, Some(context)).await?;
        if let Err(error) = self.load(&model.name).await {
            self.set_context(&model.name, before).await?;
            return Err(error);
        }
        let props = self.call(Method::GET, &format!("/props?model={}", self.wire_name(&model.name)), None).await?;
        let template = props["chat_template"].as_str().unwrap_or_default();
        Ok(LocalModel {
            supports_tools: props["chat_template_caps"]["supports_tools"] == true,
            supports_thinking: THINKING.iter().any(|mark| template.contains(mark)),
            ..model
        })
    }

    async fn wake(&self, used: &UsedModel) -> Result<()> {
        self.set_context(&used.model.name, Some(used.context_window)).await?;
        self.load(&used.model.name).await
    }

    /// Meanwhile, the next message would go to the other place, where the whole conversation is read
    /// again: minutes without a graphics card.
    async fn settle(&self, used: &UsedModel) {
        let route = format!("/slots?model={}", self.wire_name(&used.model.name));
        for _ in 0..SETTLE_STEPS {
            match self.call(Method::GET, &route, None).await {
                Ok(Value::Array(places)) if places.iter().any(|place| place["is_processing"] == true) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                _ => return,
            }
        }
    }

    async fn forget(&self, name: &str) -> Result<()> {
        self.set_context(name, None).await
    }

    async fn remove(&self, name: &str) -> Result<()> {
        self.forget(name).await?;
        self.call(Method::DELETE, &format!("/models?model={name}"), None).await.map(drop)
    }

    async fn measure(&self, model: &LocalModel) -> Result<Measure> {
        tokio::time::timeout(MEASURE_LIMIT, self.ask_two_questions(model)).await.unwrap_or(Err(EngineError::TooSlow))
    }
}

fn is(entry: &Value, states: &[&str]) -> bool {
    entry["status"]["value"].as_str().is_some_and(|state| states.contains(&state))
}

/// `unsloth/Qwen3.5-4B-GGUF:Q4_K_M` is `Qwen3.5-4B` for the screen. An unusual compression is told.
fn label(name: &str) -> String {
    let file = name.rsplit('/').next().unwrap_or(name);
    let (model, compression) = file.split_once(':').unwrap_or((file, ""));
    let model = model.trim_end_matches("-GGUF").trim_end_matches("-gguf");
    if ["", "Q4_K_M"].contains(&compression) { model.to_string() } else { format!("{model} {compression}") }
}

fn bytes(of: &Value, keys: &[&str]) -> u64 {
    keys.iter().filter_map(|key| of[*key].as_u64()).sum()
}

/// `None` while the engine measures it.
fn read(entry: &Value) -> Option<LocalModel> {
    let name = entry["id"].as_str()?;
    let named = LocalModel { name: name.to_string(), label: label(name), ..LocalModel::default() };
    // A damaged file, or a model newer than the engine.
    if entry["memory"]["status"] == "failed" {
        return Some(named);
    }
    // The memory with a short conversation, then with the longest one that fits.
    let measure = |key: &str| {
        let devices = entry["memory"][key]["devices"].as_array()?;
        let sum = |field: &str| devices.iter().map(|device| bytes(device, &[field])).sum::<u64>();
        Some((entry["memory"][key]["n_ctx"].as_u64()?.max(1), sum("model"), sum("context"), sum("compute")))
    };
    let (short, model, near, compute) = measure("min")?;
    let (long, _, far, more) = measure("max")?;
    let token_bytes = if long > short { far.saturating_sub(near) / (long - short) } else { near / short };
    Some(LocalModel {
        size_bytes: model,
        max_context: entry["context_length"].as_u64().and_then(|tokens| u32::try_from(tokens).ok()).unwrap_or(0),
        base_bytes: model + compute.max(more) + near.saturating_sub(token_bytes * short),
        token_bytes,
        // For the others, `prepare` asks the model itself.
        supports_tools: entry["architecture"]["output_modalities"].as_array().is_some_and(|list| list.iter().any(|kind| kind == "text")),
        ..named
    })
}

fn refusal(message: &str) -> EngineError {
    if ["resolves no file", "invalid HF repo", "not found", "validation failed"].iter().any(|known| message.contains(known)) {
        EngineError::UnknownModel
    } else if message.contains("No space left") || message.contains("not enough space") {
        EngineError::DiskFull
    } else {
        EngineError::Refused(message.to_string())
    }
}

/// Conversations put aside in memory while another one is answered: a sixteenth of that of the computer.
fn kept_conversations_mib() -> u64 {
    let memory = sysinfo::System::new().map_or(0, |mut system| {
        system.refresh_memory();
        system.total_memory()
    });
    (memory >> 20) / 16
}

/// The engine, which ends with Claake even if Claake is killed.
struct Process {
    child: Child,
    _guard: guard::Guard,
}

impl Process {
    fn start(mut command: Command) -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        match guard::Guard::over(&child) {
            Ok(guard) => Ok(Self { child, _guard: guard }),
            Err(error) => {
                let _ = child.kill();
                Err(error)
            }
        }
    }

    fn runs(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
mod guard {
    use std::process::{Child, Command, Stdio};

    /// A shell that waits on a pipe held by Claake. The system closes the pipe with Claake, however it ends.
    pub struct Guard(Child);

    impl Guard {
        pub fn over(engine: &Child) -> std::io::Result<Self> {
            Command::new("/bin/sh")
                .args(["-c", "read -r _; kill \"$0\"", &engine.id().to_string()])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(Self)
        }
    }

    impl Drop for Guard {
        /// The engine is gone: later, its number may be that of another program.
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(windows)]
mod guard {
    use std::{
        mem::{size_of, zeroed},
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::Child,
        ptr::{from_ref, null},
    };

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// A job of Windows. The system closes it with Claake, however it ends, and what it holds with it.
    pub struct Guard(#[allow(dead_code)] OwnedHandle);

    impl Guard {
        pub fn over(engine: &Child) -> std::io::Result<Self> {
            // SAFETY: the job is new and owned by the guard; the limits are a plain structure, valid when zeroed.
            unsafe {
                let job = CreateJobObjectW(null(), null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = OwnedHandle::from_raw_handle(job);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
                if SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, from_ref(&limits).cast(), size) == 0
                    || AssignProcessToJobObject(job.as_raw_handle(), engine.as_raw_handle()) == 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(Self(job))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_named_without_its_maker_nor_the_usual_variant() {
        assert_eq!(label("unsloth/Qwen3.5-4B-GGUF:Q4_K_M"), "Qwen3.5-4B");
        assert_eq!(label("ggml-org/gemma-3-4b-it-GGUF:Q8_0"), "gemma-3-4b-it Q8_0");
        assert_eq!(label("maker/Model"), "Model");
    }
}
