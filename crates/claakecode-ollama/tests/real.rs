//! Claake against a real Ollama, with a model already installed:
//! `CLAAKECODE_OLLAMA_MODEL=llama3.2 cargo test -p claakecode-ollama --test real -- --ignored --nocapture`

use claakecode_core::{ChatMessage, Effort, ModelRef, Provider, ProviderRequest, StreamEvent, ToolDescriptor};
use claakecode_ollama::{prepared_name, OllamaProvider, Server, UsedModel, ADDRESS, MIN_CONTEXT};
use futures::StreamExt;
use serde_json::{json, Value};

#[tokio::test]
#[ignore = "needs a real Ollama"]
async fn a_real_model_reads_everything_uses_a_tool_and_leaves_no_trace() {
    let server = Server::new(ADDRESS);
    println!("Ollama {}", server.version().await.expect("Ollama must run"));
    let model = server.model(&std::env::var("CLAAKECODE_OLLAMA_MODEL").expect("CLAAKECODE_OLLAMA_MODEL")).await.unwrap();
    println!("{model:?}");
    assert!(model.fits_claake());
    let used = UsedModel { model: model.clone(), context_window: MIN_CONTEXT, measure: None };
    let (name, provider) = (model.name.clone(), OllamaProvider::new(ADDRESS, vec![used]));

    // Longer than the 4 096 tokens that Ollama opens by default: the first words must not be lost.
    let filler = "The project has rules about files, tests and style. Keep the changes small and check them. ".repeat(260);
    let tool = ToolDescriptor {
        name: "open_door".into(),
        description: "Opens the door with the password".into(),
        input_schema: json!({ "type": "object", "properties": { "password": { "type": "string" } }, "required": ["password"] }),
    };
    let request = ProviderRequest::new(
        ModelRef::new("ollama", &name).with_effort(Effort::None),
        vec![ChatMessage::user_text("Open the door: call your tool with the password.")],
    )
    .with_system(format!("The password is TURQUOISE.\n\n{filler}"))
    .with_tools(vec![tool]);
    let request = ProviderRequest { temperature: Some(0.0), ..request };
    let events: Vec<_> = provider.stream(request).await.unwrap().map(|event| event.unwrap()).collect().await;
    let arguments: String = events.iter().filter_map(|event| match event { StreamEvent::ToolJsonDelta { chunk, .. } => Some(chunk.as_str()), _ => None }).collect();
    let Some(StreamEvent::MessageStop { usage, .. }) = events.last() else { panic!("{events:?}") };
    println!("{usage:?} {arguments}");
    assert!(usage.input_tokens > 4_096, "Ollama dropped a part of the conversation: {usage:?}");
    let arguments: Value = serde_json::from_str(&arguments).unwrap_or_else(|_| panic!("no tool call: {events:?}"));
    assert!(arguments["password"].as_str().unwrap().to_uppercase().contains("TURQUOISE"), "{arguments}");

    let measure = server.measure(&model).await.unwrap();
    println!("{measure:?}");
    assert!(measure.read_per_second > 0.0 && measure.write_per_second > 0.0 && measure.memory_bytes > model.size_bytes / 2);

    server.forget(&name).await.unwrap();
    assert!(server.model(&prepared_name(&name)).await.is_err(), "the variant is gone");
    assert_eq!(server.model(&name).await.unwrap(), model, "the model is still there");
}
