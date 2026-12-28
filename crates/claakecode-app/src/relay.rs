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
pub mod screen;
pub use flow::{Case, Flow, FlowBox, Harness, Problem, Sorted, Test, WayOut, Why, Wire, Work};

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

#[derive(Debug, Clone, Default, PartialEq)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelayNote {
    pub state: RelayState,
    pub model: String,
    pub rule: String,
    pub duration_ms: u64,
}

/// A model of this computer.
#[derive(Clone)]
pub struct Small {
    pub model: ModelRef,
    /// As the user knows it.
    pub label: String,
    pub provider: Arc<dyn Provider>,
}

/// A request of a chat.
pub struct Asked<'a> {
    pub text: &'a str,
    /// The messages before it.
    pub earlier: &'a [ChatMessage],
    /// The chat, and the place of the request in it.
    pub chat: Option<(String, usize)>,
}

/// What the small models did with a request of a chat.
#[derive(Debug, Default)]
pub struct Tried {
    pub notes: Vec<RelayNote>,
    /// Nothing when they all left it.
    pub answer: Option<Answer>,
}

#[derive(Debug)]
pub struct Answer {
    pub text: String,
    /// Stopped by the user: what is written stays.
    pub interrupted: bool,
}

impl Tried {
    /// What the chat keeps, above the words of an answer.
    fn notes(&self) -> impl Iterator<Item = Part> + '_ {
        self.notes.iter().map(|note| Part::Text { text: String::new(), meta: Some(json!({ "relay": note, "ui_only": true })) })
    }

    /// The message of the chat. Nothing for an answer that was stopped before its first word.
    pub fn message(&self) -> Option<ChatMessage> {
        let words = self.answer.as_ref().map(|answer| Part::Text { text: answer.text.clone(), meta: None });
        let stopped = matches!(&words, Some(Part::Text { text, .. }) if text.trim().is_empty());
        let parts: Vec<_> = self.notes().chain(words).collect();
        (!stopped && !parts.is_empty()).then_some(ChatMessage { role: Role::Assistant, parts })
    }
}

/// The last exchanges of a chat, when only small models answered them. The engine of the RLM chat keeps its own history: it
/// has not read these.
pub fn unread_by_the_engine(history: &[ChatMessage]) -> Option<String> {
    let mut lines = Vec::new();
    for message in history.iter().rev() {
        let works = message.parts.iter().any(|part| matches!(part, Part::ToolCall { .. } | Part::ToolResult { .. }));
        let Some(text) = visible_text(message).filter(|_| !works) else {
            if works { break } else { continue }
        };
        match message.role {
            Role::Assistant if answered_here(message) => lines.push(format!("Small model: {text}")),
            Role::Assistant => break,
            _ if lines.last().is_some_and(|line| line.starts_with("Small model: ")) => lines.push(format!("User: {text}")),
            _ => break,
        }
    }
    lines.reverse();
    (!lines.is_empty()).then(|| format!(
        "[Claake: since your last turn, a small model of this computer answered the user in this chat. You did not see it:]\n{}",
        lines.join("\n"),
    ))
}

/// A request and the answer of a small model, and nothing after.
pub fn is_local_exchange(messages: &[ChatMessage]) -> bool {
    matches!(messages, [request, answer] if request.role == Role::User && answered_here(answer))
}

fn answered_here(message: &ChatMessage) -> bool {
    message.parts.iter().any(|part| match part {
        Part::Text { meta: Some(meta), .. } => serde_json::from_value::<RelayNote>(meta["relay"].clone()).is_ok_and(|note| note.state == RelayState::Answered),
        _ => false,
    })
}

/// What a trial shows while it runs.
#[derive(Debug, Clone, PartialEq)]
pub enum TrialEvent {
    /// A box is done with the request.
    Step { step: Step },
    /// A small model reads the request.
    Asking { id: String },
    Text { delta: String },
}

/// One box of a trial.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Sorted(Sorted),
    /// `model`: its name for the user.
    Replied { id: String, rule: String, model: String, reply: Reply },
    /// Its model is not on this computer.
    Absent { id: String },
    Failed { id: String, error: String },
    /// Here, the model of the chat would answer. It is not asked.
    Chat { id: String },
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
    pub async fn trial(&self, store: &AppStore, start: Option<&str>, text: &str, mut tell: impl FnMut(TrialEvent) + Send) {
        let mut walk = self.flow.walk(start, text);
        loop {
            let next = walk.next_model();
            for sorted in walk.sorted.drain(..) {
                tell(TrialEvent::Step { step: Step::Sorted(sorted) });
            }
            let Some((here, harness)) = next else {
                if let Some(chat) = self.flow.boxes.iter().find(|here| here.work == Work::Chat) {
                    tell(TrialEvent::Step { step: Step::Chat { id: chat.id.clone() } });
                }
                return;
            };
            let id = here.id.clone();
            let Some(small) = self.small(&harness.model) else {
                tell(TrialEvent::Step { step: Step::Absent { id } });
                continue;
            };
            tell(TrialEvent::Asking { id: id.clone() });
            let reply = ask(&*small.provider, harness.request(&[], text), TRIAL_PATIENCE, |delta| tell(TrialEvent::Text { delta: delta.into() })).await;
            let step = match reply {
                Ok(reply) => Step::Replied { id, rule: walk.rule.into(), model: small.label.clone(), reply },
                Err(error) => Step::Failed { id, error },
            };
            let answered = matches!(&step, Step::Replied { reply, .. } if !reply.passed);
            if let Step::Replied { rule, model, reply, .. } = &step {
                if reply.passed {
                    // Nothing for the user to judge: it is a result of its own.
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
            tell(TrialEvent::Step { step });
            if answered {
                return;
            }
        }
    }

    /// Gives a request of a chat to the small models on its way, until one of them answers. `commands`: a stop by the user.
    pub async fn answer(
        &self, asked: &Asked<'_>, store: &AppStore, tell: &(dyn Fn(AgentEvent) + Send + Sync), commands: &mut mpsc::UnboundedReceiver<EngineCommand>,
    ) -> Tried {
        let mut tried = Tried::default();
        let mut walk = self.flow.walk(None, asked.text);
        while let Some((_, harness)) = walk.next_model() {
            let Some(small) = self.small(&harness.model) else { continue };
            let note;
            (note, tried.answer) = small.answer(harness, walk.rule, asked, tell, commands).await;
            if !tried.answer.as_ref().is_some_and(|answer| answer.interrupted) {
                keep(RelayResult {
                    at_ms: now_ms(),
                    conversation: asked.chat.clone(),
                    prompt: None,
                    rule: note.rule.clone(),
                    model: note.model.clone(),
                    state: note.state,
                    duration_ms: note.duration_ms,
                    enough: None,
                }, store);
            }
            tried.notes.push(note);
            if tried.answer.is_some() {
                break;
            }
        }
        tried
    }

    /// The model of the chat answers when no small one does, as if nothing had been tried.
    pub async fn run(self, mut turn: TurnContext) -> TurnOutput {
        let place = turn.history.len();
        let store = turn.database.store();
        let events = turn.event_tx.clone();
        let tell = move |event| drop(events.send(event));
        tell(AgentEvent::TurnStarted);
        let tried = match turn.history.split_last() {
            Some((request, earlier)) => {
                let text = visible_text(request).unwrap_or_default();
                let chat = turn.cache_key.clone().map(|id| (id, place - 1));
                self.answer(&Asked { text: &text, earlier, chat }, &store, &tell, &mut turn.cmd_rx).await
            }
            None => Tried::default(),
        };
        let Some(answer) = &tried.answer else {
            let mut output = run_turn(turn).await;
            let answer = output.history.get_mut(place).filter(|message| message.role == Role::Assistant && !output.compacted);
            if let Some(answer) = answer {
                answer.parts.splice(0..0, tried.notes());
            }
            return output;
        };
        tell(if answer.interrupted { AgentEvent::Interrupted } else { AgentEvent::TextFinished });
        TurnOutput {
            history: turn.history.into_iter().chain(tried.message()).collect(),
            todo_list: turn.todo_list,
            goal_workflow: turn.goal_workflow,
            interrupted: answer.interrupted,
            compacted: false,
        }
    }
}

impl Small {
    async fn answer(
        &self, harness: &Harness, rule: &str, asked: &Asked<'_>, tell: &(dyn Fn(AgentEvent) + Send + Sync),
        commands: &mut mpsc::UnboundedReceiver<EngineCommand>,
    ) -> (RelayNote, Option<Answer>) {
        let mut note = RelayNote { state: RelayState::Trying, model: self.label.clone(), rule: rule.into(), duration_ms: 0 };
        tell(AgentEvent::Relay(note.clone()));

        let start = Instant::now();
        let mut text = String::new();
        let reply = ask(&*self.provider, harness.request(asked.earlier, asked.text), Duration::from_secs(harness.patience_seconds), |delta| {
            if text.is_empty() {
                tell(AgentEvent::TextStarted);
            }
            text.push_str(delta);
            tell(AgentEvent::TextChunk { delta: delta.into() });
        });
        let reply = tokio::select! {
            biased;
            _ = cancelled(commands) => None,
            reply = reply => Some(reply),
        };
        note.duration_ms = start.elapsed().as_millis() as u64;
        note.state = match &reply {
            None => RelayState::Answered,
            Some(Ok(reply)) if !reply.passed => RelayState::Answered,
            Some(Ok(_)) => RelayState::Passed,
            Some(Err(error)) => {
                tracing::warn!("a small model did not answer: {error}");
                RelayState::Failed
            }
        };
        tell(AgentEvent::Relay(note.clone()));
        let answered = note.state == RelayState::Answered;
        (note, answered.then_some(Answer { text, interrupted: reply.is_none() }))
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

    /// A request that a small model answered goes to the model of the chat: if it is the same one, the answer was not enough.
    pub fn asked_again(store: &AppStore, conversation: &str, index: usize, before: &ChatMessage, text: &str) -> Result<()> {
        if visible_text(before).map(|said| said.trim() == text.trim()) != Some(true) {
            return Ok(());
        }
        let mut results = Self::all(store)?;
        let same = |result: &&mut Self| result.conversation.as_ref().is_some_and(|(id, at)| id == conversation && *at == index);
        let Some(result) = results.iter_mut().rev().find(same).filter(|result| result.state == RelayState::Answered) else { return Ok(()) };
        result.enough = Some(false);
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
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, Default, PartialEq)]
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
