use async_trait::async_trait;
use reqwest::header::HeaderValue;

use claakecode_core::{
    catalog, AppError, Effort, EffortMode, ModelCapabilities, ModelRef, Provider, ProviderRequest,
    ProviderStream, Result, TokenEstimate,
};

use crate::{
    client::{read_http_error, rough_token_estimate, to_contents, to_tools},
    gemini_auth, gemini_transcribe,
    stream::map_api_stream,
    wire,
};

pub const PROVIDER_ID: &str = "gemini-api";
pub const MODEL_ID: &str = "gemini-4-neon";
const MODELS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";

pub struct GeminiApiProvider {
    http: reqwest::Client,
    api_key: HeaderValue,
}

impl GeminiApiProvider {
    pub fn new(api_key: &str) -> Result<Self> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(AppError::Auth("Gemini API key cannot be empty".into()));
        }
        let mut api_key = HeaderValue::from_str(api_key)
            .map_err(|_| AppError::Auth("Gemini API key contains invalid characters".into()))?;
        api_key.set_sensitive(true);
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| AppError::Network(err.to_string()))?;
        Ok(Self { http, api_key })
    }

    pub fn from_default_sources() -> Result<Self> {
        let key = gemini_auth::load_default_api_key()?
            .ok_or_else(|| AppError::Auth("Connect Gemini in Settings > Providers".into()))?;
        Self::new(&key)
    }

    // Listing a single model validates the key without generating billable content.
    pub async fn validate_key(&self) -> Result<()> {
        let response = self
            .http
            .get(MODELS_URL)
            .query(&[("pageSize", 1)])
            .header("x-goog-api-key", self.api_key.clone())
            .send()
            .await
            .map_err(|err| AppError::Network(err.to_string()))?;
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }
        Ok(())
    }

    /// Transcribes one 16 kHz mono phrase. `hint` is the on-device transcript.
    pub async fn transcribe(
        &self,
        model: &str,
        samples: &[f32],
        language: &str,
        hint: &str,
        timeout: std::time::Duration,
    ) -> Result<String> {
        let model_ref = ModelRef::new(PROVIDER_ID, model);
        if catalog::capabilities(&model_ref, EffortMode::Tier).is_none() {
            return Err(unsupported(&model_ref));
        }
        let wav = gemini_transcribe::wav_from_samples(samples);
        let body = gemini_transcribe::build_request(&wav, language, hint);
        let response = self
            .http
            .post(format!("{MODELS_URL}/{model}:generateContent"))
            .header("x-goog-api-key", self.api_key.clone())
            .timeout(timeout)
            .json(&body)
            .send()
            .await
            .map_err(|err| AppError::Network(err.to_string()))?;
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|err| AppError::Decode(err.to_string()))?;
        gemini_transcribe::parse_response(&body)
    }
}

#[async_trait]
impl Provider for GeminiApiProvider {
    fn name(&self) -> &str {
        PROVIDER_ID
    }

    fn capabilities(&self, model: &ModelRef) -> Option<ModelCapabilities> {
        if model.provider != PROVIDER_ID {
            return None;
        }
        catalog::capabilities(model, EffortMode::Tier)
    }

    async fn estimate_tokens(&self, request: ProviderRequest) -> Result<TokenEstimate> {
        if self.capabilities(&request.model).is_none() {
            return Err(unsupported(&request.model));
        }
        Ok(TokenEstimate {
            input_tokens: rough_token_estimate(&request),
            exact: false,
        })
    }

    async fn stream(&self, request: ProviderRequest) -> Result<ProviderStream> {
        let caps = self
            .capabilities(&request.model)
            .ok_or_else(|| unsupported(&request.model))?;
        let body = build_request(&request, &caps);
        let response = self
            .http
            .post(format!(
                "{MODELS_URL}/{}:streamGenerateContent",
                request.model.name
            ))
            .query(&[("alt", "sse")])
            .header("x-goog-api-key", self.api_key.clone())
            .header("accept", "text/event-stream")
            .json(&body)
            .send()
            .await
            .map_err(|err| AppError::Network(err.to_string()))?;
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }
        Ok(map_api_stream(response.bytes_stream(), request.model.name))
    }
}

fn unsupported(model: &ModelRef) -> AppError {
    AppError::Unsupported(format!(
        "Unknown Gemini API model: {}:{}",
        model.provider, model.name
    ))
}

fn build_request(
    request: &ProviderRequest,
    caps: &ModelCapabilities,
) -> wire::VertexGenerateContentRequest {
    let xhigh = matches!(
        request.model.name.as_str(),
        "gemini-4-neon" | "gemini-4-hydrogen"
    );
    let effort = request.effective_effort().unwrap_or(Effort::High);
    let level = match effort {
        Effort::None | Effort::Low => "LOW",
        Effort::Medium => "MEDIUM",
        Effort::Xhigh | Effort::Max if xhigh => "XHIGH",
        _ => "HIGH",
    };
    wire::VertexGenerateContentRequest {
        contents: to_contents(&request.transcript, &request.model.name, false),
        system_instruction: request
            .system_prompt
            .as_deref()
            .map(|text| wire::SystemInstruction {
                role: None,
                parts: vec![wire::Part::Text {
                    text: text.into(),
                    thought: None,
                    thought_signature: None,
                }],
            }),
        tools: to_tools(&request.tools, false),
        generation_config: Some(wire::GenerationConfig {
            temperature: request.temperature,
            top_p: None,
            top_k: None,
            max_output_tokens: request
                .max_output_tokens
                .map(|_| request.output_token_budget(caps)),
            thinking_config: Some(wire::ThinkingConfig {
                include_thoughts: (effort != Effort::None).then_some(true),
                thinking_budget: None,
                thinking_level: Some(level),
            }),
        }),
        session_id: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use claakecode_core::{ChatMessage, Part, Role, ToolDescriptor};
    use serde_json::json;

    #[test]
    fn builds_developer_api_request_with_tools_and_thinking() {
        let model = ModelRef::new(PROVIDER_ID, MODEL_ID);
        let caps = catalog::capabilities(&model, EffortMode::Tier).unwrap();
        let req = ProviderRequest::new(
            model,
            vec![
                ChatMessage::user_text("Read the file"),
                ChatMessage {
                    role: Role::Assistant,
                    parts: vec![Part::ToolCall {
                        id: "read__call_google_1".into(),
                        name: "read".into(),
                        input: json!({"path":"README.md"}),
                        meta: Some(json!({"signature":"AQID"})),
                    }],
                },
                ChatMessage {
                    role: Role::User,
                    parts: vec![Part::ToolResult {
                        tool_call_id: "read__call_google_1".into(),
                        content: "Not found".into(),
                        images: vec![],
                        is_error: true,
                        meta: None,
                    }],
                },
            ],
        )
        .with_system("Be concise")
        .with_effort(Effort::Xhigh)
        .with_tools(vec![ToolDescriptor {
            name: "read".into(),
            description: "Read a file".into(),
            input_schema: json!({"type":"object","properties":{"path":{"type":"string"}}}),
        }])
        .with_cache_key("not-a-gemini-session-id");
        let body = serde_json::to_value(build_request(&req, &caps)).unwrap();
        assert_eq!(
            body["systemInstruction"],
            json!({"parts":[{"text":"Be concise"}]})
        );
        assert_eq!(
            body["generationConfig"],
            json!({"thinkingConfig":{"includeThoughts":true,"thinkingLevel":"XHIGH"}})
        );
        assert_eq!(
            body["tools"][0]["functionDeclarations"][0]["parametersJsonSchema"],
            req.tools[0].input_schema
        );
        assert_eq!(
            body["contents"][1]["parts"][0],
            json!({
                "functionCall":{"name":"read","args":{"path":"README.md"}}, "thoughtSignature":"AQID"
            })
        );
        assert_eq!(
            body["contents"][2]["parts"][0],
            json!({
                "functionResponse":{"name":"read","response":{"error":"Not found"}}
            })
        );
        assert!(body.get("sessionId").is_none());
    }
}
