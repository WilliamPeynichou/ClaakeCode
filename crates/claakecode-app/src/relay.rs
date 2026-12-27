//! Small models of this computer answer the simple requests of the chat. Experimental: the user draws the way of the
//! requests, and writes all that a small model is told. It sees neither the tools nor the project: without a graphics
//! card, reading them takes minutes.

use std::{
    collections::HashMap,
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

mod flow;
pub use flow::{Case, Flow, FlowBox, Harness, Problem, Sorted, Test, Why, Wire, Work};

const RESULTS_KEY: &str = "relay_results";
const KEPT_RESULTS: usize = 300;
/// Requests of earlier trials that the user can take again.
const SHOWN_TRIALS: usize = 8;
/// Longest wait for the first word of a trial. The user can stop it before.
const TRIAL_PATIENCE: Duration = Duration::from_secs(900);

/// What a small model writes, and nothing else, to leave a request.
const HAND_OVER: &str = "PASS";
/// How it starts when it forgets that word and explains why it cannot answer. Without accents nor apostrophes.
const REFUSALS: [&str; 26] = [
    "je ne peux pas", "je ne peux ni", "je ne suis pas en mesure", "je n ai pas acces", "je n ai pas d information", "je n ai pas la possibilite",
    "je ne dispose pas", "je ne vois pas", "je ne trouve pas", "je suis desole mais", "je suis desole je", "desole mais", "desole je", "il m est impossible",
    "i can t", "i cannot", "i m unable", "i am unable", "i m not able", "i don t have", "i do not have", "i m sorry but", "i am sorry but",
    "sorry but", "sorry i", "unfortunately i",
];

impl Harness {
    /// All that the small model reads. It does not think before it answers: that takes longer than the request is worth.
    pub fn request(&self, history: &[ChatMessage], text: &str) -> ProviderRequest {
        let said = history.iter().rev().filter_map(|message| Some((message.role, visible_text(message)?)));
        let mut transcript: Vec<ChatMessage> = said
            .take(self.earlier)
            .map(|(role, text)| ChatMessage { role, parts: vec![Part::Text { text, meta: None }] })
            .collect();
        transcript.reverse();
        transcript.push(ChatMessage::user_text(text));
        ProviderRequest::new(self.model.clone(), transcript).with_system(self.instructions.clone()).with_effort(Effort::None)
    }

    /// The answer of an online model that is told the same.
    pub async fn compare(mut self, provider: &dyn Provider, model: ModelRef, text: &str) -> std::result::Result<Reply, String> {
        self.model = model;
        let mut request = self.request(&[], text);
        // Some of them always think.
        request.effort = None;
        ask(provider, request, TRIAL_PATIENCE, |_| {}).await
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub text: String,
    /// It left the request.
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

/// Whether an answer leaves the request, from its first words; `None` while they may still say so.
fn hands_over(text: &str) -> Option<bool> {
    let start = text.trim_start_matches(|letter: char| !letter.is_alphanumeric());
    let word = &start[..start.find(|letter: char| !letter.is_alphanumeric()).unwrap_or(start.len())];
    let ended = word.len() < start.len();
    let said = flow::plain(start);
    let said = said.trim();
    if ended && word == HAND_OVER || REFUSALS.iter().any(|refusal| said.starts_with(refusal)) {
        return Some(true);
    }
    let undecided = !ended && HAND_OVER.starts_with(word) || REFUSALS.iter().any(|refusal| refusal.starts_with(said));
    if undecided { None } else { Some(false) }
}

/// What became of a request given to a small model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayState {
    Trying,
    Answered,
    /// It left the request.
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

/// A model of this computer.
pub struct Small {
    pub model: ModelRef,
    /// As the user knows it.
    pub label: String,
    pub provider: Arc<dyn Provider>,
}

/// What a trial shows while it runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum TrialEvent {
    /// A box is done with the request.
    Step { step: Step },
    /// A small model reads the request.
    Asking { id: String },
    Text { delta: String },
}

/// One box of a trial.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Step {
    Sorted(Sorted),
    /// `model`: its name for the user.
    Replied { id: String, rule: String, model: String, reply: Reply },
    /// Its model is not on this computer.
    Absent { id: String },
    Failed { id: String, error: String },
    /// Here, the model of the chat would answer. It is not asked.
    Chat,
}

/// The way of the requests, with the models it can use.
pub struct Relay {
    pub flow: Flow,
    pub models: Vec<Small>,
}

impl Relay {
    fn small(&self, model: &ModelRef) -> Option<&Small> {
        self.models.iter().find(|small| small.model == *model)
    }

    /// Whether a small model would try this request.
    pub fn tries(&self, text: &str) -> bool {
        let mut walk = self.flow.walk(None, text);
        std::iter::from_fn(|| walk.next_model()).any(|(_, harness)| self.small(&harness.model).is_some())
    }

    /// Follows a request through the boxes, from the first one or from `start`.
    pub async fn trial(&self, store: &AppStore, start: Option<&str>, text: &str, mut tell: impl FnMut(TrialEvent) + Send) -> Vec<Step> {
        let mut walk = self.flow.walk(start, text);
        let mut steps: Vec<Step> = Vec::new();
        loop {
            let next = walk.next_model();
            let done = |step: Step, steps: &mut Vec<Step>, tell: &mut dyn FnMut(TrialEvent)| {
                tell(TrialEvent::Step { step: step.clone() });
                steps.push(step);
            };
            for sorted in walk.sorted.drain(..) {
                done(Step::Sorted(sorted), &mut steps, &mut tell);
            }
            let Some((here, harness)) = next else {
                done(Step::Chat, &mut steps, &mut tell);
                return steps;
            };
            let id = here.id.clone();
            let Some(small) = self.small(&harness.model) else {
                done(Step::Absent { id }, &mut steps, &mut tell);
                continue;
            };
            tell(TrialEvent::Asking { id: id.clone() });
            let reply = ask(&*small.provider, harness.request(&[], text), TRIAL_PATIENCE, |delta| tell(TrialEvent::Text { delta: delta.into() })).await;
            let passed = match &reply {
                Ok(reply) => reply.passed,
                Err(_) => true,
            };
            let step = match reply {
                Ok(reply) => Step::Replied { id, rule: walk.rule.into(), model: small.label.clone(), reply },
                Err(error) => Step::Failed { id, error },
            };
            if let Step::Replied { rule, model, reply, .. } = &step {
                // Nothing for the user to judge: it is a result of its own.
                if reply.passed {
                    keep(RelayResult {
                        at_ms: now_ms(),
                        conversation: None,
                        prompt: Some(text.into()),
                        rule: rule.clone(),
                        model: model.clone(),
                        state: RelayState::Passed,
                        duration_ms: reply.duration_ms,
                        enough: None,
                    }, store);
                }
            }
            done(step, &mut steps, &mut tell);
            if !passed {
                return steps;
            }
        }
    }

    /// The model of the chat answers when no small one does, as if nothing had been tried.
    pub async fn run(self, mut turn: TurnContext) -> TurnOutput {
        let place = turn.history.len();
        let store = turn.database.store();
        let conversation = turn.cache_key.clone().map(|id| (id, place.saturating_sub(1)));
        let text = turn.history.last().and_then(visible_text).unwrap_or_default();
        let mut notes = Vec::new();
        let mut output = None;
        let mut walk = self.flow.walk(None, &text);
        let _ = turn.event_tx.send(AgentEvent::TurnStarted);
        while let Some((_, harness)) = walk.next_model() {
            let Some(small) = self.small(&harness.model) else { continue };
            let note;
            (note, output) = small.answer(harness, walk.rule, &text, &mut turn).await;
            if !output.as_ref().is_some_and(|output| output.interrupted) {
                keep(RelayResult {
                    at_ms: now_ms(),
                    conversation: conversation.clone(),
                    prompt: None,
                    rule: note.rule.clone(),
                    model: note.model.clone(),
                    state: note.state,
                    duration_ms: note.duration_ms,
                    enough: None,
                }, &store);
            }
            notes.push(note);
            if output.is_some() {
                break;
            }
        }
        let mut output = match output {
            Some(output) => output,
            None => run_turn(turn).await,
        };
        let answer = output.history.get_mut(place).filter(|message| message.role == Role::Assistant && !output.compacted);
        if let Some(answer) = answer {
            let parts = notes.iter().map(|note| Part::Text { text: String::new(), meta: Some(json!({ "relay": note, "ui_only": true })) });
            answer.parts.splice(0..0, parts);
        }
        output
    }
}

impl Small {
    async fn answer(&self, harness: &Harness, rule: &str, text: &str, turn: &mut TurnContext) -> (RelayNote, Option<TurnOutput>) {
        let events = turn.event_tx.clone();
        let tell = |event| drop(events.send(event));
        let mut note = RelayNote { state: RelayState::Trying, model: self.label.clone(), rule: rule.into(), duration_ms: 0 };
        tell(AgentEvent::Relay(note.clone()));

        let start = Instant::now();
        let earlier = turn.history.split_last().map_or(&[][..], |(_, earlier)| earlier);
        let request = harness.request(earlier, text);
        let mut written = String::new();
        let reply = ask(&*self.provider, request, Duration::from_secs(harness.patience_seconds), |delta| {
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
                tracing::warn!("a small model did not answer: {error}");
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

/// An answer matters more than its result.
fn keep(result: RelayResult, store: &AppStore) {
    if let Err(error) = result.record(store) {
        tracing::warn!("relay result not kept: {error}");
    }
}

/// The results of a rule with a model.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultRow {
    pub rule: String,
    pub model: String,
    pub asked: usize,
    /// Among the judged ones.
    pub enough: usize,
    pub judged: usize,
    pub passed: usize,
    pub failed: usize,
    pub median_ms: u64,
}

/// What the screen shows of the results.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    /// The most used first.
    pub rows: Vec<ResultRow>,
    /// Requests of the last trials, the newest first.
    pub trials: Vec<String>,
}

impl Results {
    pub fn load(store: &AppStore) -> Result<Self> {
        Ok(Self::of(&RelayResult::all(store)?))
    }

    fn of(results: &[RelayResult]) -> Self {
        let mut groups: HashMap<(&str, &str), Vec<&RelayResult>> = HashMap::new();
        for result in results {
            groups.entry((&result.rule, &result.model)).or_default().push(result);
        }
        let mut rows: Vec<ResultRow> = groups
            .into_iter()
            .map(|((rule, model), group)| {
                let count = |test: fn(&RelayResult) -> bool| group.iter().filter(|result| test(result)).count();
                let mut times: Vec<u64> = group.iter().map(|result| result.duration_ms).collect();
                times.sort_unstable();
                ResultRow {
                    rule: rule.into(),
                    model: model.into(),
                    asked: group.len(),
                    enough: count(|result| result.enough == Some(true)),
                    judged: count(|result| result.enough.is_some()),
                    passed: count(|result| result.state == RelayState::Passed),
                    failed: count(|result| result.state == RelayState::Failed),
                    median_ms: times[times.len() / 2],
                }
            })
            .collect();
        rows.sort_by(|a, b| b.asked.cmp(&a.asked).then_with(|| (&a.rule, &a.model).cmp(&(&b.rule, &b.model))));
        let mut trials: Vec<String> = Vec::new();
        for prompt in results.iter().rev().filter_map(|result| result.prompt.as_ref()) {
            if trials.len() < SHOWN_TRIALS && !trials.contains(prompt) {
                trials.push(prompt.clone());
            }
        }
        Self { rows, trials }
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
