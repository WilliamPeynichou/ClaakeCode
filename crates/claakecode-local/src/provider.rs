//! The chat with a model of this computer. Same format as OpenRouter, without account nor cost.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use async_trait::async_trait;
use claakecode_core::{
    AppError, ChatMessage, EffortMode, ModelCapabilities, ModelRef, Part, Provider, ProviderRequest, ProviderStream, Result, StreamEvent,
    TokenEstimate, Usage,
};
use claakecode_openrouter::{map_stream, plain_chat_request, read_http_error, rough_token_estimate};
use futures::StreamExt;
use serde_json::Value;

use crate::engine::{local_client, Engine, EngineError, UsedModel};

/// How many times a model may make the same failing calls for one request. One of them did it 51 times.
const SAME_FAILURES: usize = 5;

fn lost() -> AppError {
    AppError::Provider("this model repeats the same words without end".into())
}

/// The end of an answer that is watched, in bytes.
const WATCHED: usize = 4_000;

pub struct LocalProvider {
    engine: Arc<dyn Engine>,
    http: reqwest::Client,
    models: Vec<UsedModel>,
    /// True once an answer was left before its end.
    cut: Arc<AtomicBool>,
}

impl LocalProvider {
    /// `models`: those of this engine.
    pub fn new(engine: Arc<dyn Engine>, models: Vec<UsedModel>) -> Self {
        Self { engine, http: local_client(), models, cut: Arc::default() }
    }

    /// Three and a half characters per token: right for code and French, a little high for English.
    /// Counting too little would let the engine drop the beginning of the conversation.
    fn count(request: &ProviderRequest) -> u32 {
        (u64::from(rough_token_estimate(request)) * 8 / 7) as u32
    }

    fn find(&self, model: &ModelRef) -> Option<&UsedModel> {
        self.models.iter().find(|used| model.provider == self.engine.id().as_str() && used.model.name == model.name)
    }
}

/// An answer being read. Claake may leave it: the user stops it, or a tool call is refused at once.
struct Reading(Option<Arc<AtomicBool>>);

impl Reading {
    fn finish(&mut self) {
        self.0 = None;
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        if let Some(cut) = &self.0 {
            cut.store(true, Ordering::Relaxed);
        }
    }
}

/// True when the last calls failed as often as allowed since the user wrote, in a row or not: so would the next ones.
fn stuck(transcript: &[ChatMessage]) -> bool {
    let has_result = |round: &&[ChatMessage]| round[1].parts.iter().any(|part| matches!(part, Part::ToolResult { .. }));
    let mut rounds = transcript.rchunks_exact(2).take_while(has_result).map(failed_calls);
    let last = rounds.next().unwrap_or_default();
    !last.is_empty() && rounds.filter(|calls| *calls == last).count() + 1 >= SAME_FAILURES
}

/// The calls of an answer when no result is a success, or else nothing.
fn failed_calls(round: &[ChatMessage]) -> Vec<(&str, &Value)> {
    if round[1].parts.iter().any(|part| matches!(part, Part::ToolResult { is_error: false, .. })) {
        return Vec::new();
    }
    let calls = round[0].parts.iter().filter_map(|part| match part {
        Part::ToolCall { name, input, .. } => Some((name.as_str(), input)),
        _ => None,
    });
    calls.collect()
}

/// A small model that is lost writes the same few words without end, at the cost of a long wait.
#[derive(Default)]
struct End(Vec<u8>);

impl End {
    /// Adds what the model just wrote. True once the end is a single piece, at least ten times over.
    fn repeats(&mut self, delta: &str) -> bool {
        self.0.extend_from_slice(delta.as_bytes());
        let old = self.0.len().saturating_sub(WATCHED);
        self.0.drain(..old);
        self.0.len() == WATCHED && (1..=WATCHED / 10).any(|piece| self.0[piece..] == self.0[..WATCHED - piece])
    }
}

impl UsedModel {
    pub fn reference(&self) -> ModelRef {
        ModelRef::new(self.engine.as_str(), &self.model.name)
    }

    /// Room kept for one answer.
    pub fn max_output(&self) -> u32 {
        (self.context_window / 4).clamp(2_048, 8_192)
    }

    pub fn capabilities(&self) -> ModelCapabilities {
        ModelCapabilities {
            model: self.reference(),
            context_window: self.context_window,
            preferred_window: self.context_window / 10 * 9,
            max_output_tokens: self.max_output(),
            supports_thinking: self.model.supports_thinking,
            visible_thinking: self.model.supports_thinking,
            supports_tools: self.model.supports_tools,
            supports_images: self.model.supports_images,
            effort_mode: if self.model.supports_thinking { EffortMode::Tier } else { EffortMode::None },
        }
    }
}

#[async_trait]
impl Provider for LocalProvider {
    fn name(&self) -> &str {
        self.engine.id().as_str()
    }

    fn capabilities(&self, model: &ModelRef) -> Option<ModelCapabilities> {
        self.find(model).map(UsedModel::capabilities)
    }

    async fn estimate_tokens(&self, request: ProviderRequest) -> Result<TokenEstimate> {
        Ok(TokenEstimate { input_tokens: Self::count(&request), exact: false })
    }

    async fn stream(&self, request: ProviderRequest) -> Result<ProviderStream> {
        let used = self
            .find(&request.model)
            .ok_or_else(|| AppError::Provider(EngineError::UnknownModel.to_string()))?;
        // Ollama would answer all the same, without a word about what it left out. The answer takes
        // its room in the same conversation.
        if Self::count(&request) + used.max_output() > used.context_window {
            return Err(AppError::ContextLength(format!("this conversation is longer than what {} holds", request.model.name)));
        }
        if stuck(&request.transcript) {
            return Err(lost());
        }
        let name = used.model.name.clone();
        // An error here is never tried again: the user has something to do.
        self.engine.wake(used).await.map_err(|error| AppError::Provider(error.to_string()))?;
        if self.cut.swap(false, Ordering::Relaxed) {
            self.engine.settle(used).await;
        }
        let wire_name = self.engine.wire_name(&name);
        let mut reading = Reading(Some(self.cut.clone()));
        // No time limit: a slow computer may need minutes before the first word.
        let response = self
            .http
            .post(format!("{}/v1/chat/completions", self.engine.address()))
            .bearer_auth(self.engine.key())
            .json(&plain_chat_request(&request, &used.capabilities(), &wire_name)?)
            .send()
            .await
            .map_err(|error| AppError::Network(error.to_string()))?;
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }
        let mut end = End::default();
        let events = map_stream(response.bytes_stream(), name.clone(), self.engine.id().as_str()).map(move |event| match event? {
            // The user knows the model by its own name, and it costs nothing.
            StreamEvent::MessageStart { .. } => Ok(StreamEvent::MessageStart { model: name.clone() }),
            StreamEvent::MessageStop { stop_reason, usage } => {
                reading.finish();
                Ok(StreamEvent::MessageStop { stop_reason, usage: Usage { cost_usd: Some(0.0), ..usage } })
            }
            StreamEvent::TextDelta { delta, .. } | StreamEvent::ThinkingDelta { delta, .. } if end.repeats(&delta) => {
                Err(lost())
            }
            other => Ok(other),
        });
        Ok(events.boxed())
    }
}
