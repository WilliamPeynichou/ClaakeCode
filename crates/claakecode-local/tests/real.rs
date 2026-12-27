//! Claake against real engines and real models. Not run with the others:
//!
//! - Ollama, with a model already installed: `CLAAKECODE_OLLAMA_MODEL=llama3.2`;
//! - the engine that ships with Claake, prepared by `npm run prepare-sidecars`: `CLAAKECODE_ENGINE=<path of llama-server>`.
//!   It downloads `CLAAKECODE_ENGINE_MODEL`, by default a very small one.
//!
//! `cargo test -p claakecode-local --test real -- --ignored --nocapture <ollama or builtin>`

use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

use claakecode_core::{ChatMessage, Effort, Part, Provider, ProviderRequest, Role, StreamEvent, ToolDescriptor};
use claakecode_local::{Builtin, Engine, EngineError, LocalModel, LocalProvider, Ollama, UsedModel, MIN_CONTEXT, OLLAMA_ADDRESS};
use futures::StreamExt;
use serde_json::{json, Value};

/// More than half of the conversation, and than the 4 096 tokens that Ollama opens by default: the first words must not be lost.
async fn reads_everything_and_uses_a_tool(engine: Arc<dyn Engine>, model: &LocalModel) {
    let (provider, request) = a_long_conversation(engine.clone(), model);
    let events: Vec<_> = provider.stream(request).await.unwrap().map(|event| event.unwrap()).collect().await;
    let arguments: String = events.iter().filter_map(|event| match event { StreamEvent::ToolJsonDelta { chunk, .. } => Some(chunk.as_str()), _ => None }).collect();
    let Some(StreamEvent::MessageStop { usage, .. }) = events.last() else { panic!("{events:?}") };
    println!("{usage:?} {arguments}");
    assert!(usage.input_tokens > MIN_CONTEXT / 2, "a part of the conversation was dropped: {usage:?}");
    let arguments: Value = serde_json::from_str(&arguments).unwrap_or_else(|_| panic!("no tool call: {events:?}"));
    assert!(arguments["password"].as_str().unwrap().to_uppercase().contains("TURQUOISE"), "{arguments}");

    let measure = engine.measure(model).await.unwrap();
    println!("{measure:?}");
    assert!(measure.read_per_second > 0.0 && measure.write_per_second > 0.0 && measure.memory_bytes > model.size_bytes / 2);
}

/// Claake cuts an answer whose tool call it refuses, then goes on at once. Minutes without a graphics
/// card if the engine reads the conversation again.
async fn goes_on_after_a_cut(engine: Arc<dyn Engine>, model: &LocalModel) {
    let (provider, mut request) = a_long_conversation(engine, model);
    for question in ["Tell me a long story.", "Tell me another one."] {
        request.transcript.extend([ChatMessage::assistant_text("Yes."), ChatMessage::user_text(question)]);
        // Its first events only, then it is dropped.
        let _: Vec<_> = provider.stream(request.clone()).await.unwrap().take(3).collect().await;
        request.transcript.extend([ChatMessage::assistant_text("No."), ChatMessage::user_text("Say yes.")]);
        let events: Vec<_> = provider.stream(request.clone()).await.unwrap().map(|event| event.unwrap()).collect().await;
        let Some(StreamEvent::MessageStop { usage, .. }) = events.last() else { panic!("{events:?}") };
        println!("after a cut: {usage:?}");
        assert!(usage.cache_read_tokens > MIN_CONTEXT / 2, "it reads everything again: {usage:?}");
    }
}

fn a_long_conversation(engine: Arc<dyn Engine>, model: &LocalModel) -> (LocalProvider, ProviderRequest) {
    let used = UsedModel { engine: engine.id(), model: model.clone(), context_window: MIN_CONTEXT, measure: None };
    let reference = used.reference();
    let provider = LocalProvider::new(engine, vec![used]);
    let filler = "The project has rules about files, tests and style. Keep the changes small and check them. ".repeat(440);
    let tool = ToolDescriptor {
        name: "open_door".into(),
        description: "Opens the door with the password".into(),
        input_schema: json!({ "type": "object", "properties": { "password": { "type": "string" } }, "required": ["password"] }),
    };
    let request = ProviderRequest::new(
        reference.with_effort(Effort::None),
        vec![
            ChatMessage::user_text("Where are you?"),
            // Stopped before it said a word.
            ChatMessage { role: Role::Assistant, parts: vec![Part::Thinking { text: "Well,".into(), meta: None }] },
            ChatMessage::user_text("Open the door: call your tool with the password."),
        ],
    )
    .with_system(format!("The password is TURQUOISE.\n\n{filler}"))
    .with_tools(vec![tool]);
    (provider, ProviderRequest { temperature: Some(0.0), ..request })
}

#[tokio::test]
#[ignore = "needs a real Ollama"]
async fn ollama_leaves_no_trace() {
    let ollama = Ollama::new(OLLAMA_ADDRESS);
    println!("Ollama {}", ollama.version().await.expect("Ollama must run"));
    let model = ollama.model(&std::env::var("CLAAKECODE_OLLAMA_MODEL").expect("CLAAKECODE_OLLAMA_MODEL")).await.unwrap();
    println!("{model:?}");
    assert!(model.fits_claake());
    reads_everything_and_uses_a_tool(Arc::new(ollama.clone()), &model).await;
    ollama.forget(&model.name).await.unwrap();
    assert!(ollama.model(&ollama.wire_name(&model.name)).await.is_err(), "the variant is gone");
    assert_eq!(ollama.model(&model.name).await.unwrap(), model, "the model is still there");
}

fn engine_here(folder: &str) -> Builtin {
    let program = PathBuf::from(std::env::var_os("CLAAKECODE_ENGINE").expect("CLAAKECODE_ENGINE"));
    Builtin::new(program, std::env::temp_dir().join(folder)).unwrap()
}

#[tokio::test]
#[ignore = "needs the engine, and downloads a model"]
async fn builtin_downloads_a_model_uses_it_and_removes_it() {
    /// One megabyte: only good to take the place of another one.
    const TINY: &str = "ggml-org/test-model-stories260K";

    let engine = Arc::new(engine_here("claake-engine-real"));
    let name = std::env::var("CLAAKECODE_ENGINE_MODEL").unwrap_or_else(|_| "unsloth/Qwen3-0.6B-GGUF:Q4_K_M".into());
    let mut last = None;
    engine.pull(&name, &mut |step| last = Some(step)).await.unwrap();
    println!("{last:?}");
    engine.pull(&name, &mut |_| {}).await.expect("it is here already");
    let model = engine.model(&name).await.unwrap();
    println!("{model:?}");
    assert!(model.max_context >= MIN_CONTEXT && model.size_bytes > 100_000_000 && model.token_bytes > 0);
    let start = Instant::now();
    let model = engine.prepare(model, MIN_CONTEXT).await.unwrap();
    println!("started in {:?}", start.elapsed());
    assert!(model.fits_claake() && model.supports_thinking);
    reads_everything_and_uses_a_tool(engine.clone(), &model).await;
    goes_on_after_a_cut(engine.clone(), &model).await;

    // One model in memory at a time: the other one leaves its place, then takes it back.
    engine.pull(TINY, &mut |_| {}).await.unwrap();
    let tiny = engine.model(TINY).await.unwrap();
    engine.prepare(tiny.clone(), 1_024).await.unwrap();
    engine.wake(&UsedModel { engine: engine.id(), model: model.clone(), context_window: MIN_CONTEXT, measure: None }).await.unwrap();
    assert_eq!(engine.pull("claake-does-not-exist/nothing-GGUF", &mut |_| {}).await, Err(EngineError::UnknownModel));

    // Claake opened again: the models are still there, with their settings.
    drop(engine);
    let engine = engine_here("claake-engine-real");
    let mut names: Vec<_> = engine.installed(&[]).await.unwrap().into_iter().map(|model| model.name).collect();
    names.sort();
    assert_eq!(names, [tiny.name.clone(), model.name.clone()]);
    engine.prepare(model.clone(), 2 * MIN_CONTEXT).await.unwrap();

    for model in [&tiny, &model] {
        engine.remove(&model.name).await.unwrap();
        assert_eq!(engine.model(&model.name).await, Err(EngineError::UnknownModel));
    }
}

/// Claake cannot always say goodbye. Here, a second process starts the engine, then is killed.
#[test]
#[ignore = "needs the engine"]
fn builtin_ends_with_claake_even_when_it_is_killed() {
    let mut claake = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "a_process_that_holds_an_engine", "--nocapture"])
        .env("CLAAKE_HOLDS", "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let address = BufReader::new(claake.stdout.take().unwrap()).lines().map_while(Result::ok).find(|line| line.starts_with("http")).expect("the engine starts");
    let answers = || std::net::TcpStream::connect(address.trim_start_matches("http://")).is_ok();
    assert!(answers());
    claake.kill().unwrap();
    claake.wait().unwrap();
    let start = Instant::now();
    while answers() {
        assert!(start.elapsed() < Duration::from_secs(20), "the engine outlives Claake");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[tokio::test]
#[ignore = "only for the test above"]
async fn a_process_that_holds_an_engine() {
    if std::env::var_os("CLAAKE_HOLDS").is_some() {
        let engine = engine_here("claake-engine-held");
        engine.installed(&[]).await.unwrap();
        println!("\n{}", engine.address());
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
