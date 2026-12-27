//! Claake against a played `llama-server`.

mod played;

use claakecode_local::{Builtin, Download, Engine, EngineError, EngineId, LocalModel, UsedModel};
use played::{play, routes};
use serde_json::{json, Value};

const NAME: &str = "maker/Good-4B-GGUF:Q4_K_M";

/// A folder that goes away with the test.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("claake-engine-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn settings(&self) -> String {
        std::fs::read_to_string(self.0.join("models.ini")).unwrap_or_default()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn entry(id: &str, status: Value, source: &str) -> Value {
    let devices = |context: u64| json!([
        { "kind": "device", "name": "MTL0", "model": 2_000, "context": context, "compute": 300 },
        { "kind": "host", "name": "Host", "model": 500, "context": 0, "compute": 100 },
    ]);
    json!({
        "id": id, "status": status, "source": source, "context_length": 131_072,
        "architecture": { "output_modalities": ["text"] },
        // Fifty for the model whatever the length, then ten per token.
        "memory": { "status": "measured", "min": { "n_ctx": 4_096, "devices": devices(41_010) }, "max": { "n_ctx": 65_536, "devices": devices(655_410) },
            "effective": { "n_ctx": 32_768, "devices": devices(327_680) } },
    })
}

fn good() -> Value {
    entry(NAME, json!({ "value": "unloaded" }), "cache")
}

/// The model, and its second name with the setting of Claake.
fn used(status: Value) -> (u16, String) {
    list(vec![good(), entry(&format!("claake/{NAME}"), status, "preset")])
}

fn list(entries: Vec<Value>) -> (u16, String) {
    (200, json!({ "data": entries }).to_string())
}

#[tokio::test]
async fn the_models_of_the_folder_are_described_by_the_engine() {
    let (address, _) = play(|_, _| {
        let mut voice = entry("maker/Voice-GGUF:Q8_0", json!({ "value": "unloaded" }), "cache");
        voice["architecture"]["output_modalities"] = json!(["audio"]);
        let mut damaged = entry("maker/Damaged-GGUF:Q4_K_M", json!({ "value": "unloaded" }), "cache");
        damaged["memory"] = json!({ "status": "failed", "min": null, "max": null });
        list(vec![
            good(), voice, damaged,
            entry("maker/Half-GGUF:Q4_K_M", json!({ "value": "incomplete" }), "cache"),
            entry("claake/maker/Good-4B-GGUF:Q4_K_M", json!({ "value": "unloaded" }), "preset"),
        ])
    })
    .await;
    let folder = Folder::new("list");
    let engine = Builtin::played(&address, folder.0.clone());
    let models = engine.installed(&[]).await.unwrap();
    // The last two can only be removed.
    assert_eq!(models.iter().map(|model| (model.label.as_str(), model.fits_claake())).collect::<Vec<_>>(), [("Good-4B", true), ("Voice Q8_0", false), ("Damaged", false)]);
    let model = &models[0];
    assert_eq!((model.size_bytes, model.base_bytes, model.token_bytes, model.max_context), (2_500, 2_500 + 400 + 50, 10, 131_072));
    assert_eq!((model.label.as_str(), model.memory_bytes(32_768)), ("Good-4B", 2_950 + 327_680));
    assert_eq!(engine.unfinished().await.unwrap(), ["maker/Half-GGUF:Q4_K_M"]);
    // What the model itself said when it was prepared is kept.
    let known = UsedModel { engine: EngineId::Local, model: LocalModel { supports_thinking: true, ..model.clone() }, context_window: 32_768, measure: None };
    assert_eq!(engine.installed(std::slice::from_ref(&known)).await.unwrap()[0], known.model);
    assert_eq!(&engine.model("MAKER/good-4b-gguf").await.unwrap(), model, "the variant may be left out");
    // As `LFM2-350M-Q4_K_M-hip-optimized.gguf`, which the engine names `OPTIMIZED`.
    assert_eq!(&engine.model("maker/Good-4B-GGUF:Q4_0").await.unwrap(), model, "the file may have another variant than asked");
    assert_eq!(engine.model("maker/Half-GGUF").await, Err(EngineError::UnknownModel));
}

#[tokio::test]
async fn a_download_is_followed_by_its_events() {
    let events = |last: Value| {
        let mut events = vec![json!({ "model": "another/one", "event": "download_finished" })];
        for done in [10, 90] {
            events.push(json!({ "model": NAME, "event": "download_progress", "data": { "progress": { "a.gguf": { "done": done, "total": 90 }, "b.gguf": { "done": 5, "total": 10 } } } }));
        }
        events.push(last);
        (200, events.iter().map(|event| format!("data: {event}\n\n")).collect::<String>())
    };
    let (address, seen) = play(move |route, body| match route {
        "GET /models/sse" => events(json!({ "model": NAME, "event": "download_finished" })),
        "POST /models" if body["model"] == NAME => (200, json!({ "success": true }).to_string()),
        "POST /models" => (400, json!({ "error": { "message": "model 'x' resolves no file to download" } }).to_string()),
        _ => (200, "{}".into()),
    })
    .await;
    let folder = Folder::new("pull");
    let engine = Builtin::played(&address, folder.0.clone());
    let mut steps = Vec::new();
    engine.pull(NAME, &mut |step| steps.push(step)).await.unwrap();
    assert_eq!(steps, [Download { received: 15, total: 100 }, Download { received: 95, total: 100 }]);
    assert_eq!(engine.pull("nobody/nothing", &mut |_| {}).await, Err(EngineError::UnknownModel));
    assert_eq!(seen.lock().unwrap().last().unwrap().1, json!({ "model": "nobody/nothing", "sidecars": [] }));

    let (address, seen) = play(move |route, _| match route {
        "GET /models/sse" => events(json!({ "model": NAME, "event": "download_failed", "data": {} })),
        _ => (200, "{}".into()),
    })
    .await;
    let engine = Builtin::played(&address, folder.0.clone());
    assert_eq!(engine.pull(NAME, &mut |_| {}).await, Err(EngineError::Cut));
    assert!(!routes(&seen).contains(&"POST /models/unload".to_string()), "it has stopped by itself");
}

#[tokio::test]
async fn a_length_of_conversation_is_tried_before_it_is_kept() {
    let folder = Folder::new("prepare");
    let settings = folder.0.join("models.ini");
    // This engine does not hold more than 40 000 tokens.
    let (address, seen) = play(move |route, _| {
        let long = std::fs::read_to_string(&settings).is_ok_and(|text| text.contains("65536"));
        match route {
            "GET /models" if long => used(json!({ "value": "unloaded", "failed": true })),
            "GET /models" => used(json!({ "value": "loaded" })),
            "GET /props?model=claake/maker/Good-4B-GGUF:Q4_K_M" => (200, json!({
                "chat_template": "{% if enable_thinking %}", "chat_template_caps": { "supports_tools": true },
            }).to_string()),
            _ => (200, "{}".into()),
        }
    })
    .await;
    let engine = Builtin::played(&address, folder.0.clone());
    let model = engine.model(NAME).await.unwrap();
    let known = engine.prepare(model.clone(), 32_768).await.unwrap();
    assert!(known.supports_tools && known.supports_thinking);
    assert_eq!(folder.settings(), format!("version = 1\n\n[claake/{NAME}]\nhf-repo = {NAME}\noffline = true\nc = 32768\n"));
    assert!(routes(&seen).contains(&"GET /models?reload=1".to_string()));

    std::fs::write(folder.0.join("engine.log"), "failed to allocate buffer of size 9000000000").unwrap();
    assert_eq!(engine.prepare(model, 65_536).await, Err(EngineError::TooBig));
    assert!(folder.settings().contains("c = 32768"), "the length that works is back");
    engine.forget(NAME).await.unwrap();
    assert_eq!(folder.settings(), "version = 1\n");
}

#[tokio::test]
async fn the_measure_reads_the_speed_the_tool_and_the_memory() {
    let (address, seen) = play(|route, body| match route {
        "GET /models" => used(json!({ "value": "loaded" })),
        _ if body["tools"].is_array() => (200, json!({
            "choices": [{ "message": { "tool_calls": [{ "function": { "name": "read_file", "arguments": "{\"path\":\"notes/plan.txt\"}" } }] } }],
            "timings": { "prompt_per_second": 400.5, "predicted_per_second": 1.0 },
        }).to_string()),
        _ => (200, json!({ "choices": [{ "message": { "content": "1 2 3" } }], "timings": { "prompt_per_second": 9.0, "predicted_per_second": 25.5 } }).to_string()),
    })
    .await;
    let folder = Folder::new("measure");
    let engine = Builtin::played(&address, folder.0.clone());
    let measure = engine.measure(&engine.model(NAME).await.unwrap()).await.unwrap();
    assert_eq!((measure.read_per_second, measure.write_per_second, measure.uses_tools), (400.5, 25.5, true));
    assert_eq!(measure.memory_bytes, 2_900 + 327_680);
    assert!(measure.on_graphics > 0.99 && measure.on_graphics < 1.0);
    assert!(seen.lock().unwrap().iter().filter(|(route, _)| route.starts_with("POST")).all(|(_, body)| body["reasoning_effort"] == "none" && body["model"] == format!("claake/{NAME}")));
}
