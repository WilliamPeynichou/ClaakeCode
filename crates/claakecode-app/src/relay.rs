//! A small model of this computer answers the simple requests of the chat. Experimental: the user writes the
//! rules that choose them, and all that the small model is told. It sees neither the tools nor the project:
//! without a graphics card, reading them takes minutes.

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use claakecode_core::{ChatMessage, Effort, ModelRef, Part, Provider, ProviderRequest, Role, StreamEvent};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{sync::mpsc, time::timeout_at};

use crate::{
    agent::{run_turn, AgentEvent, EngineCommand, TurnContext, TurnOutput},
    compact::visible_text,
    AppStore,
};

const SETTINGS_KEY: &str = "relay_settings";
const RESULTS_KEY: &str = "relay_results";
const KEPT_RESULTS: usize = 300;

/// What the small model writes, and nothing else, to leave a request to the model of the chat.
const HAND_OVER: &str = "PASS";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelaySettings {
    /// In the chat. The trials of the settings work without it.
    pub on: bool,
    /// The first one that fits a request is used.
    pub rules: Vec<RelayRule>,
    /// Starts of words that keep a request with the model of the chat.
    pub never: Vec<String>,
    pub instructions: String,
    /// Earlier messages that the small model reads.
    pub earlier: usize,
    /// Longest wait for its first word.
    pub patience_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayRule {
    pub name: String,
    pub on: bool,
    /// Starts of words. Without any, every request fits.
    pub words: Vec<String>,
    pub max_words: usize,
    pub model: ModelRef,
}

/// Who answers a request, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Choice {
    Local { rule: usize, word: Option<String> },
    /// One of the words of `never`.
    Never { word: String },
    /// A file, a folder or an address, that the small model cannot open.
    File { name: String },
    TooLong { rule: usize, words: usize },
    NoRule,
}

impl RelaySettings {
    pub fn load(store: &AppStore) -> Result<Option<Self>> {
        store.load_json_setting(SETTINGS_KEY)
    }

    pub fn save(&self, store: &AppStore) -> Result<()> {
        store.save_json_setting(SETTINGS_KEY, self)
    }

    pub fn choose(&self, text: &str) -> Choice {
        if let Some(name) = named_file(text) {
            return Choice::File { name: name.into() };
        }
        let spoken = plain(text);
        let said = |words: &[String]| words.iter().find(|word| {
            let start = plain(word);
            let start = start.trim_end();
            !start.is_empty() && spoken.contains(start)
        }).cloned();
        if let Some(word) = said(&self.never) {
            return Choice::Never { word };
        }
        let words = text.split_whitespace().count();
        let mut too_long = None;
        for (index, rule) in self.rules.iter().enumerate().filter(|(_, rule)| rule.on) {
            let word = said(&rule.words);
            if word.is_none() && !rule.words.is_empty() {
                continue;
            }
            if words <= rule.max_words {
                return Choice::Local { rule: index, word };
            }
            too_long.get_or_insert(Choice::TooLong { rule: index, words });
        }
        too_long.unwrap_or(Choice::NoRule)
    }

    /// All that the small model reads. It does not think before it answers: that takes longer than the request is worth.
    pub fn request(&self, model: ModelRef, history: &[ChatMessage], text: &str) -> ProviderRequest {
        let said = history.iter().rev().filter_map(|message| Some((message.role, visible_text(message)?)));
        let mut transcript: Vec<ChatMessage> = said
            .take(self.earlier)
            .map(|(role, text)| ChatMessage { role, parts: vec![Part::Text { text, meta: None }] })
            .collect();
        transcript.reverse();
        transcript.push(ChatMessage::user_text(text));
        ProviderRequest::new(model, transcript).with_system(self.instructions.clone()).with_effort(Effort::None)
    }
}

/// Small letters without accents, with one space before each word.
fn plain(text: &str) -> String {
    let mut plain = String::from(" ");
    for letter in text.to_lowercase().chars() {
        match letter {
            'à' | 'â' | 'ä' => plain.push('a'),
            'ç' => plain.push('c'),
            'é' | 'è' | 'ê' | 'ë' => plain.push('e'),
            'î' | 'ï' => plain.push('i'),
            'ô' | 'ö' => plain.push('o'),
            'ù' | 'û' | 'ü' => plain.push('u'),
            'œ' => plain.push_str("oe"),
            letter if letter.is_alphanumeric() => plain.push(letter),
            _ if !plain.ends_with(' ') => plain.push(' '),
            _ => {}
        }
    }
    plain
}

/// `src/main.rs`, `@notes`, `https://claake.com`, but neither `et/ou`, `3.5`, `12/09/2026` nor `e.g.`.
fn named_file(text: &str) -> Option<&str> {
    let inside = |letter: char| letter.is_alphanumeric() || "/@~._".contains(letter);
    let words = text.split_whitespace().map(|word| word.trim_matches(|letter| !inside(letter)).trim_end_matches('.'));
    words.into_iter().find(|word| {
        let place = word.len() > 1 && (word.starts_with(['/', '@', '~']) || word.starts_with("./") || word.contains("://"))
            || word.matches('/').count() > 1 && word.contains(char::is_alphabetic);
        let file = word.rsplit_once('.').is_some_and(|(name, kind)| {
            name.chars().count() > 1
                && !name.contains('@')
                && name.ends_with(char::is_alphanumeric)
                && (1..=5).contains(&kind.len())
                && kind.starts_with(|letter: char| letter.is_ascii_lowercase())
                && kind.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit())
        });
        place || file
    })
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub text: String,
    /// It left the request to the model of the chat.
    pub passed: bool,
    pub first_word_ms: u64,
    pub duration_ms: u64,
    pub read_tokens: u32,
    pub written_tokens: u32,
}

/// One answer, without tools. `patience`: the longest wait for its first word.
pub async fn ask(provider: &dyn Provider, request: ProviderRequest, patience: Duration, mut on_text: impl FnMut(&str)) -> std::result::Result<Reply, String> {
    let start = Instant::now();
    let limit = tokio::time::Instant::now() + patience;
    let slow = |_| format!("no word after {} seconds", patience.as_secs());
    let mut stream = timeout_at(limit, provider.stream(request)).await.map_err(slow)?.map_err(|error| error.to_string())?;
    let mut reply = Reply::default();
    let mut answers = false;
    loop {
        let event = if reply.text.is_empty() { timeout_at(limit, stream.next()).await.map_err(slow)? } else { stream.next().await };
        match event {
            Some(Ok(StreamEvent::TextDelta { delta, .. })) if !delta.is_empty() => {
                if reply.text.is_empty() {
                    reply.first_word_ms = start.elapsed().as_millis() as u64;
                }
                reply.text.push_str(&delta);
                if answers {
                    on_text(&delta);
                } else if let Some(passed) = hands_over(&reply.text) {
                    if passed {
                        break;
                    }
                    answers = true;
                    on_text(&reply.text);
                }
            }
            Some(Ok(StreamEvent::MessageStop { usage, .. })) => {
                reply.read_tokens = usage.total_tokens.saturating_sub(usage.output_tokens);
                reply.written_tokens = usage.output_tokens;
                break;
            }
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(error.to_string()),
            None => break,
        }
    }
    reply.duration_ms = start.elapsed().as_millis() as u64;
    if !answers {
        // A few letters, then the end.
        reply.passed = hands_over(&format!("{} ", reply.text)) == Some(true);
        if !reply.passed {
            if reply.text.trim().is_empty() {
                return Err("empty answer".into());
            }
            on_text(&reply.text);
        }
    }
    // Some explain themselves first.
    reply.passed |= reply.text.contains(&format!("[{HAND_OVER}]"));
    Ok(reply)
}

/// Whether the first word is [`HAND_OVER`]; `None` while it may still become it.
fn hands_over(text: &str) -> Option<bool> {
    let start = text.trim_start_matches(|letter: char| !letter.is_alphanumeric());
    let word = &start[..start.find(|letter: char| !letter.is_alphanumeric()).unwrap_or(start.len())];
    if word.len() == start.len() && HAND_OVER.starts_with(word) {
        return None;
    }
    Some(word == HAND_OVER)
}

/// What became of a request given to the small model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayState {
    Trying,
    Answered,
    /// It left the request to the model of the chat.
    Passed,
    /// Too slow, or in error.
    Failed,
}

/// Shown with the answer, and kept in the chat. Never sent to a model.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RelayNote {
    pub state: RelayState,
    pub model: String,
    pub rule: String,
    pub duration_ms: u64,
}

/// A turn that the small model tries first.
pub struct Relay {
    pub settings: RelaySettings,
    pub rule: usize,
    pub provider: Arc<dyn Provider>,
    /// Name of the small model, as the user knows it.
    pub label: String,
}

impl Relay {
    /// The model of the chat answers when the small one does not, as if nothing had been tried.
    pub async fn run(self, mut turn: TurnContext) -> TurnOutput {
        let place = turn.history.len();
        let store = turn.database.store();
        let conversation = turn.cache_key.clone().map(|id| (id, place.saturating_sub(1)));
        let (note, output) = self.answer(&mut turn).await;
        if !output.as_ref().is_some_and(|output| output.interrupted) {
            let result = RelayResult {
                at_ms: now_ms(),
                conversation,
                prompt: None,
                rule: note.rule.clone(),
                model: note.model.clone(),
                state: note.state,
                duration_ms: note.duration_ms,
                enough: None,
            };
            if let Err(error) = result.record(&store) {
                tracing::warn!("relay result not kept: {error}");
            }
        }
        let mut output = match output {
            Some(output) => output,
            None => run_turn(turn).await,
        };
        let answer = output.history.get_mut(place).filter(|message| message.role == Role::Assistant && !output.compacted);
        if let Some(answer) = answer {
            let meta = json!({ "relay": note, "ui_only": true });
            answer.parts.insert(0, Part::Text { text: String::new(), meta: Some(meta) });
        }
        output
    }

    async fn answer(&self, turn: &mut TurnContext) -> (RelayNote, Option<TurnOutput>) {
        let rule = &self.settings.rules[self.rule];
        let events = turn.event_tx.clone();
        let tell = |event| drop(events.send(event));
        let mut note = RelayNote { state: RelayState::Trying, model: self.label.clone(), rule: rule.name.clone(), duration_ms: 0 };
        tell(AgentEvent::TurnStarted);
        tell(AgentEvent::Relay(note.clone()));

        let start = Instant::now();
        let Some((asked, earlier)) = turn.history.split_last() else { return (note, None) };
        let request = self.settings.request(rule.model.clone(), earlier, &visible_text(asked).unwrap_or_default());
        let mut written = String::new();
        let reply = ask(&*self.provider, request, Duration::from_secs(self.settings.patience_seconds), |delta| {
            if written.is_empty() {
                tell(AgentEvent::TextStarted);
            }
            written.push_str(delta);
            tell(AgentEvent::TextChunk { delta: delta.into() });
        });
        let reply = tokio::select! {
            biased;
            _ = cancelled(&mut turn.cmd_rx) => None,
            reply = reply => Some(reply),
        };
        note.duration_ms = start.elapsed().as_millis() as u64;
        note.state = match &reply {
            Some(Ok(reply)) if !reply.passed => RelayState::Answered,
            // Stopped by the user: what is written stays.
            None => RelayState::Answered,
            Some(Ok(_)) => RelayState::Passed,
            Some(Err(error)) => {
                tracing::warn!("the small model did not answer: {error}");
                RelayState::Failed
            }
        };
        tell(AgentEvent::Relay(note.clone()));
        if matches!(note.state, RelayState::Passed | RelayState::Failed) {
            return (note, None);
        }
        let interrupted = reply.is_none();
        tell(if interrupted { AgentEvent::Interrupted } else { AgentEvent::TextFinished });
        let mut history = std::mem::take(&mut turn.history);
        if !written.trim().is_empty() {
            history.push(ChatMessage { role: Role::Assistant, parts: vec![Part::Text { text: written, meta: None }] });
        }
        let output = TurnOutput {
            history,
            todo_list: std::mem::take(&mut turn.todo_list),
            goal_workflow: std::mem::take(&mut turn.goal_workflow),
            interrupted,
            compacted: false,
        };
        (note, Some(output))
    }
}

async fn cancelled(commands: &mut mpsc::UnboundedReceiver<EngineCommand>) {
    match commands.recv().await {
        Some(EngineCommand::Cancel) => {}
        None => std::future::pending().await,
    }
}

/// One line of the results. The text of a chat stays in the chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayResult {
    #[serde(default)]
    pub at_ms: i64,
    /// The chat and the place of the request in it; nothing for a trial.
    #[serde(default)]
    pub conversation: Option<(String, usize)>,
    /// The request of a trial.
    #[serde(default)]
    pub prompt: Option<String>,
    pub rule: String,
    pub model: String,
    pub state: RelayState,
    pub duration_ms: u64,
    /// What the user thinks of the answer.
    pub enough: Option<bool>,
}

impl RelayResult {
    pub fn all(store: &AppStore) -> Result<Vec<Self>> {
        Ok(store.load_json_setting(RESULTS_KEY)?.unwrap_or_default())
    }

    pub fn record(self, store: &AppStore) -> Result<()> {
        let mut results = Self::all(store)?;
        results.push(Self { at_ms: now_ms(), ..self });
        let old = results.len().saturating_sub(KEPT_RESULTS);
        store.save_json_setting(RESULTS_KEY, &results[old..].to_vec())
    }

    /// The user sends the request again to the model of the chat.
    pub fn not_enough(store: &AppStore, conversation: &str, index: usize) -> Result<()> {
        let mut results = Self::all(store)?;
        let same = |result: &&mut Self| result.conversation.as_ref().is_some_and(|(id, at)| id == conversation && *at == index);
        if let Some(result) = results.iter_mut().rev().find(same) {
            result.enough = Some(false);
        }
        store.save_json_setting(RESULTS_KEY, &results)
    }

    pub fn forget_all(store: &AppStore) -> Result<()> {
        store.save_json_setting(RESULTS_KEY, &Vec::<Self>::new())
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
