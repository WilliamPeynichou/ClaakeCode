//! The chat with a model of this computer. Same format as OpenRouter, without account nor cost.

use async_trait::async_trait;
use claakecode_core::{
    AppError, EffortMode, ModelCapabilities, ModelRef, Provider, ProviderRequest, ProviderStream, Result, StreamEvent,
    TokenEstimate, Usage,
};
use claakecode_openrouter::{map_stream, plain_chat_request, read_http_error, rough_token_estimate};
use futures::StreamExt;

use crate::{
    server::{local_client, prepared_name, Server, ServerError, UsedModel},
    PROVIDER_ID,
};

pub struct OllamaProvider {
    address: String,
    http: reqwest::Client,
    server: Server,
    models: Vec<UsedModel>,
}

impl OllamaProvider {
    pub fn new(address: &str, models: Vec<UsedModel>) -> Self {
        Self { address: address.to_string(), http: local_client(), server: Server::new(address), models }
    }

    /// Three and a half characters per token: right for code and French, a little high for English.
    /// Counting too little would let Ollama drop the beginning of the conversation.
    fn count(request: &ProviderRequest) -> u32 {
        (u64::from(rough_token_estimate(request)) * 8 / 7) as u32
    }

    fn find(&self, model: &ModelRef) -> Option<&UsedModel> {
        self.models.iter().find(|used| model.provider == PROVIDER_ID && used.model.name == model.name)
    }
}

impl UsedModel {
    /// Room kept for one answer.
    pub fn max_output(&self) -> u32 {
        (self.context_window / 4).clamp(2_048, 8_192)
    }

    pub fn capabilities(&self) -> ModelCapabilities {
        ModelCapabilities {
            model: ModelRef::new(PROVIDER_ID, &self.model.name),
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
impl Provider for OllamaProvider {
    fn name(&self) -> &str {
        PROVIDER_ID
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
            .ok_or_else(|| AppError::Provider(ServerError::UnknownModel.to_string()))?;
        // Ollama would answer all the same, without a word about what it left out. The answer takes
        // its room in the same conversation.
        if Self::count(&request) + used.max_output() > used.context_window {
            return Err(AppError::ContextLength(format!("this conversation is longer than what {} holds", request.model.name)));
        }
        let name = used.model.name.clone();
        // An error here is never tried again: the user has something to do.
        self.server.wake(used).await.map_err(|error| AppError::Provider(error.to_string()))?;
        let wire_name = prepared_name(&name);
        // No time limit: a slow computer may need minutes before the first word.
        let response = self
            .http
            .post(format!("{}/v1/chat/completions", self.address))
            .json(&plain_chat_request(&request, &used.capabilities(), &wire_name)?)
            .send()
            .await
            .map_err(|error| AppError::Network(error.to_string()))?;
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }
        let events = map_stream(response.bytes_stream(), name.clone(), PROVIDER_ID).map(move |event| {
            event.map(|event| match event {
                // The user knows the model by its own name, and it costs nothing.
                StreamEvent::MessageStart { .. } => StreamEvent::MessageStart { model: name.clone() },
                StreamEvent::MessageStop { stop_reason, usage } => {
                    StreamEvent::MessageStop { stop_reason, usage: Usage { cost_usd: Some(0.0), ..usage } }
                }
                other => other,
            })
        });
        Ok(events.boxed())
    }
}
