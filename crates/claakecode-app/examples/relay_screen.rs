//! The screen of Settings › Model routing without the app, for the tests of the window (`tests/e2e/rustScreen.ts`). One JSON
//! line comes in for each action, one goes out for each drawing. The models are played.

use std::{io::BufRead, sync::Arc, time::Duration};

use async_trait::async_trait;
use claakecode_app::{
    relay::{
        screen::{Needs, RelayScreen, ScreenEvent},
        Small,
    },
    screen::Drawing,
    AppStore,
};
use claakecode_core::{AppError, ModelCapabilities, ModelRef, Provider, ProviderRequest, ProviderStream, StopReason, StreamEvent, TokenEstimate, Usage};
use futures_util::StreamExt;
use serde::Deserialize;

/// Translates everything to Spanish, slowly, and leaves the rest.
struct Played(&'static str);

#[async_trait]
impl Provider for Played {
    fn name(&self) -> &str {
        "played"
    }

    fn capabilities(&self, _: &ModelRef) -> Option<ModelCapabilities> {
        None
    }

    async fn estimate_tokens(&self, _: ProviderRequest) -> Result<TokenEstimate, AppError> {
        Ok(TokenEstimate { input_tokens: 0, exact: false })
    }

    async fn stream(&self, request: ProviderRequest) -> Result<ProviderStream, AppError> {
        let asked = format!("{:?}", request.transcript.last()).to_lowercase();
        let answer = if asked.contains("tradui") || asked.contains("translate") { self.0 } else { "[PASS]" };
        let words = answer.split_inclusive(' ').map(|word| StreamEvent::TextDelta { index: 0, delta: word.into() });
        let usage = Usage { output_tokens: 4, total_tokens: 124, ..Usage::default() };
        let events: Vec<_> = words.chain([StreamEvent::MessageStop { stop_reason: StopReason::EndTurn, usage }]).collect();
        Ok(futures_util::stream::iter(events).then(|event| async {
            tokio::time::sleep(Duration::from_millis(150)).await;
            Ok(event)
        }).boxed())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Line {
    Open { french: bool, models: Vec<(ModelRef, String)> },
    Event(ScreenEvent),
}

fn say(kind: &str, drawing: &Drawing) {
    println!("{}", serde_json::json!({ kind: drawing }));
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let store = AppStore::in_memory()?;
    let mut screen: Option<RelayScreen> = None;
    for line in std::io::stdin().lock().lines() {
        let drawing = match serde_json::from_str(&line?)? {
            Line::Open { french, models } => {
                let needs = Needs {
                    store: store.clone(),
                    french,
                    models: models.into_iter().map(|(model, label)| Small { model, label, provider: Arc::new(Played("Hasta pronto")) }).collect(),
                    provider: Box::new(|_| Ok(Arc::new(Played("Hasta luego")))),
                    tokens: |request| request.system_prompt.as_ref().map_or(0, |system| system.chars().count() as u32 / 4),
                    chat_tokens: 7_400,
                };
                screen.insert(RelayScreen::open(needs, |drawing| say("shown", &drawing))).draw()
            }
            Line::Event(event) => screen.as_ref().expect("a screen").event(event),
        };
        say("answer", &drawing);
    }
    std::fs::remove_file(store.path())?;
    Ok(())
}
