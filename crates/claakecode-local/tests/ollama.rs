//! Claake against a played Ollama.

mod played;

use std::sync::{Arc, Mutex};

use claakecode_core::{ChatMessage, Effort, ModelRef, Part, Provider, ProviderRequest, Role, StreamEvent, ToolDescriptor};
use claakecode_local::{default_context, Download, Engine, EngineError, EngineId, LocalModel, LocalProvider, Ollama, UsedModel};
use futures::StreamExt;
use played::{play, routes};
use serde_json::json;

fn show(capabilities: &[&str]) -> String {
    json!({
        "capabilities": capabilities,
        "details": { "parameter_size": "8.9B" },
        "model_info": {
            "general.architecture": "mistral3", "mistral3.context_length": 262_144, "mistral3.block_count": 34,
            "mistral3.embedding_length": 4096, "mistral3.attention.head_count": 32, "mistral3.attention.head_count_kv": 8,
            "mistral3.attention.key_length": 128, "mistral3.attention.value_length": 128,
        },
    })
    .to_string()
}

fn used(name: &str) -> UsedModel {
    let model = LocalModel {
        name: name.into(), label: name.into(), size_bytes: 6_000_000_000, parameters: None, max_context: 262_144,
        base_bytes: 6_600_000_000, token_bytes: 139_264,
        supports_tools: true, supports_images: false, supports_thinking: true,
    };
    UsedModel { engine: EngineId::Ollama, model, context_window: 32_768, measure: None }
}

fn provider(address: &str, models: Vec<UsedModel>) -> LocalProvider {
    LocalProvider::new(Arc::new(Ollama::new(address)), models)
}

#[tokio::test]
async fn only_the_models_of_this_computer_are_listed() {
    let (address, _) = play(|route, body| match route {
        "GET /api/tags" => (200, json!({ "models": [
            { "name": "ministral-3:8b", "size": 6_022_236_616_u64 },
            { "name": "claake/ministral-3:8b", "size": 6_022_236_616_u64 },
            { "name": "gpt-oss:120b-cloud", "size": 384, "remote_host": "https://ollama.com:443" },
            { "name": "old-cloud:latest", "size": 384 },
            { "name": "damaged:1b", "size": 384 },
            { "name": "llama2:latest", "size": 3_826_793_677_u64 },
        ] }).to_string()),
        _ if body["model"] == "old-cloud:latest" => (200, json!({ "remote_model": "x", "remote_host": "https://ollama.com" }).to_string()),
        _ if body["model"] == "damaged:1b" => (500, json!({ "error": "invalid file" }).to_string()),
        _ if body["model"] == "llama2:latest" => (200, json!({ "capabilities": ["completion"], "model_info": {} }).to_string()),
        _ => (200, show(&["completion", "vision", "tools"])),
    })
    .await;
    let models = Ollama::new(&address).installed(&[]).await.unwrap();
    assert_eq!(models.iter().map(|model| (model.name.as_str(), model.fits_claake())).collect::<Vec<_>>(), [("ministral-3:8b", true), ("llama2:latest", false)]);
    // Used in Claake, a model that Ollama cannot describe any more stays in the list.
    let known = Ollama::new(&address).installed(&[used("damaged:1b"), used("gone:1b")]).await.unwrap();
    assert_eq!(known.iter().map(|model| model.name.as_str()).collect::<Vec<_>>(), ["ministral-3:8b", "damaged:1b", "llama2:latest"]);
    let ministral = &models[0];
    assert_eq!((ministral.max_context, ministral.token_bytes, ministral.parameters.as_deref()), (262_144, 139_264, Some("8.9B")));
    assert!(ministral.supports_images && !ministral.supports_thinking);
}

#[test]
fn the_conversation_is_as_long_as_the_memory_allows() {
    const GB: u64 = 1_000_000_000;
    let model = used("m:8b").model;
    // Six and a half gigabytes for the model, then 139 kB per token.
    assert_eq!(default_context(&model, 48 * GB), 131_072);
    assert_eq!(default_context(&model, 12 * GB), 32_768);
    assert_eq!(default_context(&model, 4 * GB), 16_384, "never too short for Claake");
    assert_eq!(default_context(&LocalModel { max_context: 40_000, ..model }, 48 * GB), 32_768);
}

#[tokio::test]
async fn a_download_adds_its_parts_up_and_reports_a_refusal() {
    let (address, _) = play(|_, body| {
        let lines = match body["model"].as_str().unwrap() {
            "good" => vec![
                json!({ "status": "pulling manifest" }),
                json!({ "status": "pulling a", "digest": "a", "total": 100, "completed": 40 }),
                json!({ "status": "pulling b", "digest": "b", "total": 10 }),
                json!({ "status": "pulling a", "digest": "a", "total": 100, "completed": 100 }),
                json!({ "status": "success" }),
            ],
            "cut" => vec![json!({ "status": "pulling a", "digest": "a", "total": 100, "completed": 40 })],
            _ => vec![json!({ "status": "pulling manifest" }), json!({ "error": "pull model manifest: file does not exist" })],
        };
        (200, lines.iter().map(|line| format!("{line}\n")).collect())
    })
    .await;
    let server = Ollama::new(&address);
    let mut steps = Vec::new();
    server.pull(" good ", &mut |step| steps.push(step)).await.unwrap();
    assert_eq!(steps.last(), Some(&Download { received: 100, total: 110 }));
    assert_eq!(server.pull("cut", &mut |_| {}).await, Err(EngineError::Stopped), "an unfinished download is not a success");
    assert_eq!(server.pull("nope", &mut |_| {}).await, Err(EngineError::UnknownModel));
    assert_eq!(server.pull("gpt-oss:120b-cloud", &mut |_| {}).await, Err(EngineError::Remote));
}

#[tokio::test]
async fn a_message_opens_the_conversation_length_of_claake_and_costs_nothing() {
    let missing = Arc::new(Mutex::new(true));
    let (address, seen) = play(move |route, _| match route {
        // The variant does not exist the first time.
        "POST /api/generate" if std::mem::take(&mut *missing.lock().unwrap()) => (404, json!({ "error": "model 'claake/x' not found" }).to_string()),
        "POST /v1/chat/completions" => (200, [
            json!({ "model": "claake/org-m:8b", "choices": [{ "delta": { "content": "Bonjour" } }] }),
            json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }] }),
            json!({ "choices": [], "usage": { "prompt_tokens": 7, "completion_tokens": 2 } }),
        ].iter().map(|chunk| format!("data: {chunk}\n\n")).collect::<String>() + "data: [DONE]\n\n"),
        _ => (200, "{}".into()),
    })
    .await;
    let provider = provider(&address, vec![used("org/m:8b")]);
    let model = ModelRef::new("ollama", "org/m:8b").with_effort(Effort::Max);
    let caps = provider.capabilities(&model).unwrap();
    assert_eq!((caps.context_window, caps.max_output_tokens), (32_768, 8_192));
    let tool = ToolDescriptor { name: "read".into(), description: "Reads".into(), input_schema: json!({ "type": "object" }) };
    let request = ProviderRequest::new(model, vec![ChatMessage::user_text("Salut")]).with_system("Rules").with_tools(vec![tool]);
    let events: Vec<_> = provider.stream(request).await.unwrap().map(|event| event.unwrap()).collect().await;

    assert!(matches!(&events[0], StreamEvent::MessageStart { model } if model == "org/m:8b"));
    let Some(StreamEvent::MessageStop { usage, .. }) = events.last() else { panic!("{events:?}") };
    assert_eq!((usage.input_tokens, usage.output_tokens, usage.cost_usd), (7, 2, Some(0.0)));
    assert_eq!(routes(&seen), ["POST /api/generate", "POST /api/create", "POST /api/generate", "POST /v1/chat/completions"]);
    let seen = seen.lock().unwrap();
    assert_eq!(seen[1].1, json!({ "model": "claake/org-m:8b", "from": "org/m:8b", "parameters": { "num_ctx": 32_768 }, "stream": false }));
    let chat = &seen[3].1;
    assert_eq!((&chat["model"], &chat["reasoning_effort"], &chat["max_tokens"]), (&json!("claake/org-m:8b"), &json!("high"), &json!(8_192)));
    assert_eq!(chat["tools"][0]["function"]["name"], "read");
    assert!(chat.get("reasoning").is_none() && chat.get("cache_control").is_none());
}

#[tokio::test]
async fn a_conversation_too_long_for_the_model_is_refused_before_ollama_cuts_it() {
    let (address, seen) = play(|_, _| (200, "{}".into())).await;
    let provider = provider(&address, vec![used("m:8b")]);
    let request = |chars: usize| ProviderRequest::new(ModelRef::new("ollama", "m:8b"), vec![ChatMessage::user_text("a".repeat(chars))]);
    // 8 192 of the 32 768 tokens are for the answer.
    let refused = provider.stream(request(24_576 * 7 / 2 + 100)).await.err().unwrap();
    assert!(matches!(refused, claakecode_core::AppError::ContextLength(_)), "{refused}");
    assert!(routes(&seen).is_empty());
    assert!(provider.stream(request(24_576 * 7 / 2 - 100)).await.is_ok());
    assert_eq!(provider.estimate_tokens(request(3_500)).await.unwrap().input_tokens, 1_000);
}

#[tokio::test]
async fn a_model_that_repeats_itself_without_end_is_stopped() {
    let (address, _) = play(|route, body| {
        // An empty table repeats itself too, but it ends.
        let (text, times) = if body["model"] == "claake/lost:1b" { ("\"type_id\":\"\",", 500) } else { ("|   |   |   |\n", 60) };
        let chunk = json!({ "choices": [{ "delta": { "content": text } }] });
        let stop = json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }] });
        match route {
            "POST /v1/chat/completions" => (200, format!("{}data: {stop}\n\ndata: [DONE]\n\n", format!("data: {chunk}\n\n").repeat(times))),
            _ => (200, "{}".into()),
        }
    })
    .await;
    let provider = provider(&address, vec![used("lost:1b"), used("fine:8b")]);
    let answer = async |name: &str| {
        let request = ProviderRequest::new(ModelRef::new("ollama", name), vec![ChatMessage::user_text("Salut")]);
        provider.stream(request).await.unwrap().collect::<Vec<_>>().await
    };
    assert!(answer("fine:8b").await.iter().all(|event| event.is_ok()));
    let lost = answer("lost:1b").await;
    let at = lost.iter().position(|event| event.is_err()).expect("the answer goes on and on");
    assert_eq!(lost[at].as_ref().unwrap_err().to_string(), "provider error: this model repeats the same words without end");
    assert!(at < 330, "stopped long before the end: {at}");
}

#[tokio::test]
async fn a_model_that_makes_the_same_failing_call_without_end_is_stopped() {
    let (address, _) = play(|_, _| (200, "data: [DONE]\n\n".into())).await;
    let provider = provider(&address, vec![used("lost:1b")]);
    let round = |script: &str, is_error: bool| {
        let call = Part::ToolCall { id: "1".into(), name: "python".into(), input: json!({ "code": script }), meta: None };
        let result = Part::ToolResult { tool_call_id: "1".into(), content: "SyntaxError".into(), images: Vec::new(), is_error, meta: None };
        [ChatMessage { role: Role::Assistant, parts: vec![call] }, ChatMessage { role: Role::User, parts: vec![result] }]
    };
    let goes_on = async |rounds: Vec<[ChatMessage; 2]>, end: Option<ChatMessage>| {
        let transcript = [ChatMessage::user_text("Salut")].into_iter().chain(rounds.into_iter().flatten()).chain(end).collect();
        provider.stream(ProviderRequest::new(ModelRef::new("ollama", "lost:1b"), transcript)).await.map(|_| ()).map_err(|error| error.to_string())
    };
    let failures = |count| vec![round("print(", true); count];
    assert_eq!(goes_on(failures(5), None).await.unwrap_err(), "provider error: this model repeats the same words without end");
    assert!(goes_on(failures(4), None).await.is_ok());
    let among_others = |count| [vec![[round("print(", true), round("1", false)]; count].concat(), failures(1)].concat();
    assert!(goes_on(among_others(4), None).await.is_err(), "other calls between them change nothing");
    assert!(goes_on(among_others(3), None).await.is_ok());
    assert!(goes_on(vec![round("print(1)", false); 9], None).await.is_ok(), "the same call may wait for something");
    assert!(goes_on([failures(4), vec![round("print()", true)]].concat(), None).await.is_ok(), "it tried something else");
    assert!(goes_on(failures(5), Some(ChatMessage::user_text("Continue"))).await.is_ok(), "a new message is another try");
}

#[tokio::test]
async fn a_stopped_ollama_is_said_and_not_tried_again() {
    let address = "http://127.0.0.1:9";
    assert_eq!(Ollama::new(address).version().await, None);
    let provider = provider(address, vec![used("m:8b")]);
    let error = provider.stream(ProviderRequest::new(ModelRef::new("ollama", "m:8b"), vec![])).await.err().unwrap();
    assert_eq!(error.to_string(), "provider error: Ollama is not running");
}

#[tokio::test]
async fn the_measure_reports_speed_tools_and_memory() {
    let (address, seen) = play(|route, body| match route {
        "GET /api/ps" => (200, json!({ "models": [{ "name": "claake/m:8b", "size": 8_000, "size_vram": 6_000 }] }).to_string()),
        _ if body["tools"].is_array() => (200, json!({
            "message": { "tool_calls": [{ "function": { "name": "read_file", "arguments": { "path": "notes/plan.txt" } } }] },
            "prompt_eval_count": 600, "prompt_eval_duration": 2_000_000_000_u64,
        }).to_string()),
        _ => (200, json!({ "message": { "content": "1 2 3" }, "eval_count": 80, "eval_duration": 4_000_000_000_u64 }).to_string()),
    })
    .await;
    let measure = Ollama::new(&address).measure(&used("m:8b").model).await.unwrap();
    assert_eq!((measure.read_per_second, measure.write_per_second, measure.uses_tools), (300.0, 20.0, true));
    assert_eq!((measure.memory_bytes, measure.on_graphics), (8_000, 0.75));
    assert!(seen.lock().unwrap()[..2].iter().all(|(_, body)| body["model"] == "claake/m:8b" && body["think"] == false));
}

#[tokio::test]
async fn removing_a_model_also_removes_its_variant_even_if_it_is_already_gone() {
    let (address, seen) = play(|_, body| {
        if body["model"] == "claake/m:8b" { (404, json!({ "error": "model 'claake/m:8b' not found" }).to_string()) } else { (200, String::new()) }
    })
    .await;
    Ollama::new(&address).remove("m:8b").await.unwrap();
    assert_eq!(routes(&seen), ["DELETE /api/delete", "DELETE /api/delete"]);
}
