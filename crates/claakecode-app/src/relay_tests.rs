use async_trait::async_trait;
use claakecode_core::{AppError, ModelCapabilities, ProviderStream, TokenEstimate};

use super::*;
use crate::agent::test_support::{test_turn_context, text_response, ScriptedProvider};

const SMALL: &str = "tiny";

fn harness(name: &str, patience_seconds: u64) -> Harness {
    Harness { model: ModelRef::new("local", name), instructions: "Réponds court.".into(), earlier: 2, patience_seconds }
}

/// The suggested boxes, with these small models one after the other.
fn flow(models: &[&str], patience_seconds: u64) -> Flow {
    let mut flow = Flow::suggested(ModelRef::new("local", models[0]), true);
    flow.boxes.retain(|here| here.id != "small");
    for (index, name) in models.iter().enumerate() {
        let id = |index| if index == 0 { "small".to_string() } else { format!("small {index}") };
        flow.boxes.push(FlowBox { id: id(index), name: id(index), x: 0, y: 0, work: Work::Model(harness(name, patience_seconds)) });
        let to = if index + 1 < models.len() { id(index + 1) } else { "chat".into() };
        flow.connect(WayOut::new(&id(index), None), Some(&to));
    }
    flow
}

fn on_this_computer(name: &str, provider: Arc<dyn Provider>) -> Small {
    Small { model: ModelRef::new("local", name), label: name.to_uppercase(), provider }
}

fn writes(text: &str) -> Arc<dyn Provider> {
    ScriptedProvider::new(vec![text_response(text)])
}

#[test]
fn the_small_model_reads_the_words_of_the_last_messages_only() {
    let hidden = Part::Text { text: "un rappel".into(), meta: Some(json!({ "system_reminder": true })) };
    let call = Part::ToolCall { id: "1".into(), name: "read".into(), input: json!({}), meta: None };
    let history = [
        ChatMessage::user_text("trop ancien"),
        ChatMessage { role: Role::Assistant, parts: vec![Part::Text { text: "Voilà.".into(), meta: None }, call] },
        ChatMessage { role: Role::User, parts: vec![hidden] },
        ChatMessage::user_text("Merci"),
    ];
    let request = harness(SMALL, 5).request(&history, "Traduis « merci »");
    let read: Vec<_> = request.transcript.iter().map(|message| visible_text(message).unwrap()).collect();
    assert_eq!(read, ["Voilà.", "Merci", "Traduis « merci »"]);
    assert_eq!(request.system_prompt.as_deref(), Some("Réponds court."));
    assert!(request.tools.is_empty());
    assert_eq!(request.effective_effort(), Some(Effort::None));
}

#[test]
fn a_request_that_is_left_is_recognized_from_the_first_words() {
    for (text, passes) in [
        ("", None), ("[", None), ("[PA", None), ("PASS", None), ("[PASS]", Some(true)), ("**PASS**", Some(true)), ("PASS.", Some(true)),
        ("Pas de souci", Some(false)), ("PASSAGE", Some(false)), ("Bonjour", Some(false)), ("1. Un", Some(false)),
        ("Je n", None), ("Je ne peux", None), ("Je ne peux pas répondre", Some(true)), ("Je n’ai pas accès", Some(true)), ("Je vous envoie", Some(false)),
        ("Désolé", None), ("Désolé, mais", Some(true)), ("Désolé pour le retard", Some(false)), ("I can’t", Some(true)), ("I can see", Some(false)),
    ] {
        assert_eq!(hands_over(text), passes, "{text}");
    }
}

/// Never answers, or answers with an error.
struct Broken {
    silent: bool,
}

#[async_trait]
impl Provider for Broken {
    fn name(&self) -> &str {
        "local"
    }

    fn capabilities(&self, _: &ModelRef) -> Option<ModelCapabilities> {
        None
    }

    async fn estimate_tokens(&self, _: ProviderRequest) -> std::result::Result<TokenEstimate, AppError> {
        Ok(TokenEstimate { input_tokens: 0, exact: false })
    }

    async fn stream(&self, _: ProviderRequest) -> std::result::Result<ProviderStream, AppError> {
        if self.silent {
            std::future::pending::<()>().await;
        }
        Err(AppError::Provider("no memory".into()))
    }
}

struct Played {
    output: TurnOutput,
    events: Vec<serde_json::Value>,
    /// Requests that the model of the chat received.
    asked: usize,
    results: Vec<RelayResult>,
}

async fn play(flow: Flow, models: Vec<Small>) -> Played {
    let chat = ScriptedProvider::new(vec![text_response("La grande réponse")]);
    let (mut turn, mut events, store) = test_turn_context(chat.clone(), &std::env::temp_dir());
    turn.history = vec![ChatMessage::user_text("Traduis « bonjour »")];
    turn.cache_key = Some("chat".into());
    let relay = Relay { flow, models };
    assert!(relay.tries("Traduis « bonjour »") && !relay.tries("Traduis ce fichier"));
    let output = relay.run(turn).await;
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(serde_json::to_value(event).unwrap());
    }
    Played { output, events: seen, asked: chat.call_count(), results: RelayResult::all(&store).unwrap() }
}

/// The notes of the answer (model, state), then its words.
fn answer(played: &Played) -> (Vec<[String; 2]>, String) {
    let answer = &played.output.history[1];
    let notes = answer.parts.iter().filter_map(|part| match part {
        Part::Text { meta: Some(meta), .. } if meta["ui_only"] == true => Some(["model", "state"].map(|key| meta["relay"][key].as_str().unwrap().to_string())),
        _ => None,
    });
    (notes.collect(), visible_text(answer).unwrap())
}

fn note(model: &str, state: &str) -> [String; 2] {
    [model.into(), state.into()]
}

#[tokio::test]
async fn the_small_model_answers_alone() {
    let small = ScriptedProvider::new(vec![text_response("Hello")]);
    let played = play(flow(&[SMALL], 5), vec![on_this_computer(SMALL, small.clone())]).await;
    assert_eq!(answer(&played), (vec![note("TINY", "answered")], "Hello".into()));
    assert_eq!((played.asked, small.call_count()), (0, 1));
    assert_eq!(*small.system_prompts.lock().unwrap(), ["Réponds court."]);
    let types: Vec<_> = played.events.iter().map(|event| event["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["turn_started", "relay", "text_started", "text_chunk", "relay", "text_finished"]);
    let result = &played.results[0];
    assert_eq!((result.rule.as_str(), result.state, result.enough, result.conversation.clone()), ("Traduire", RelayState::Answered, None, Some(("chat".into(), 0))));
}

#[tokio::test]
async fn the_model_of_the_chat_takes_over() {
    let cases = [
        (writes("[PASS]"), "passed"),
        (writes("Voici le texte. [PASS]"), "passed"),
        (writes("Je ne vois pas ce fichier."), "passed"),
        (writes(""), "failed"),
        (Arc::new(Broken { silent: false }) as Arc<dyn Provider>, "failed"),
        (Arc::new(Broken { silent: true }) as Arc<dyn Provider>, "failed"),
    ];
    for (small, state) in cases {
        let played = play(flow(&[SMALL], 1), vec![on_this_computer(SMALL, small)]).await;
        assert_eq!(answer(&played), (vec![note("TINY", state)], "La grande réponse".into()));
        assert_eq!(played.asked, 1);
        assert_eq!(serde_json::to_value(played.results[0].state).unwrap(), state);
    }
}

#[tokio::test]
async fn a_request_goes_from_one_small_model_to_the_next() {
    // The second one is no longer on this computer.
    let models = vec![on_this_computer(SMALL, writes("[PASS]")), on_this_computer("bigger", writes("Hello"))];
    let played = play(flow(&[SMALL, "gone", "bigger"], 5), models).await;
    assert_eq!(answer(&played), (vec![note("TINY", "passed"), note("BIGGER", "answered")], "Hello".into()));
    assert_eq!((played.asked, played.results.len()), (0, 2));
    assert_eq!(played.events.iter().filter(|event| event["type"] == "turn_started").count(), 1);
}

#[tokio::test]
async fn a_stop_does_not_wake_the_model_of_the_chat() {
    let chat = ScriptedProvider::new(Vec::new());
    let (mut turn, _events, store) = test_turn_context(chat.clone(), &std::env::temp_dir());
    turn.history = vec![ChatMessage::user_text("Traduis « bonjour »")];
    let (stop, commands) = mpsc::unbounded_channel();
    turn.cmd_rx = commands;
    stop.send(EngineCommand::Cancel).unwrap();
    let models = vec![on_this_computer(SMALL, Arc::new(Broken { silent: true }))];
    let output = Relay { flow: flow(&[SMALL], 5), models }.run(turn).await;
    assert!(output.interrupted);
    assert_eq!((output.history.len(), chat.call_count()), (1, 0));
    assert!(RelayResult::all(&store).unwrap().is_empty());
}

/// What a trial tells, in one word each.
async fn told(relay: &Relay, store: &AppStore, start: Option<&str>, text: &str) -> Vec<&'static str> {
    let mut told = Vec::new();
    relay
        .trial(store, start, text, |event| {
            told.push(match event {
                TrialEvent::Asking { .. } => "asking",
                TrialEvent::Text { .. } => "text",
                TrialEvent::Step { step } => match step {
                    Step::Sorted(_) => "sorted",
                    Step::Replied { .. } => "replied",
                    Step::Absent { .. } => "absent",
                    Step::Failed { .. } => "failed",
                    Step::Chat { .. } => "chat",
                },
            });
        })
        .await;
    told
}

#[tokio::test]
async fn a_trial_tells_each_box_and_does_not_ask_the_model_of_the_chat() {
    let store = AppStore::in_memory().unwrap();
    let models = vec![on_this_computer(SMALL, writes("[PASS]")), on_this_computer("bigger", writes("Hello"))];
    let relay = Relay { flow: flow(&[SMALL, "gone", "bigger"], 5), models };
    assert_eq!(told(&relay, &store, None, "Traduis « bonjour »").await, ["sorted", "sorted", "asking", "replied", "absent", "asking", "text", "replied"]);
    let results = Results::load(&store).unwrap();
    assert_eq!((results.rows[0].model.as_str(), results.rows[0].passed, results.trials.as_slice()), ("TINY", 1, ["Traduis « bonjour »".to_string()].as_slice()));

    assert_eq!(told(&relay, &store, None, "Range mes idées").await, ["sorted", "sorted", "chat"]);
    // From one box only: its provider has nothing left to say.
    assert_eq!(told(&relay, &store, Some("small 2"), "Range mes idées").await, ["asking", "failed", "chat"]);
}

#[test]
fn an_answer_asked_again_was_not_enough() {
    let store = AppStore::in_memory().unwrap();
    let result = |index| RelayResult {
        at_ms: 0, conversation: Some(("chat".into(), index)), prompt: None, rule: "Court".into(), model: "Petit".into(),
        state: RelayState::Answered, duration_ms: 10, enough: None,
    };
    for index in 0..KEPT_RESULTS + 5 {
        result(index).record(&store).unwrap();
    }
    let said = ChatMessage::user_text("Traduis « oui »");
    for (chat, index, text) in [("chat", 7, "Traduis « oui » "), ("chat", 9, "Traduis « non »"), ("another", 8, "Traduis « oui »")] {
        RelayResult::asked_again(&store, chat, index, &said, text).unwrap();
    }
    let results = RelayResult::all(&store).unwrap();
    assert_eq!(results.len(), KEPT_RESULTS);
    let refused: Vec<_> = results.iter().filter(|result| result.enough == Some(false)).map(|result| result.conversation.clone().unwrap().1).collect();
    assert_eq!(refused, [7]);
}

#[test]
fn the_results_are_counted_for_each_rule_and_model() {
    let result = |rule: &str, state, duration_ms, enough, prompt: Option<&str>| RelayResult {
        at_ms: 0, conversation: None, prompt: prompt.map(Into::into), rule: rule.into(), model: "Petit".into(), state, duration_ms, enough,
    };
    let results = Results::of(&[
        result("Résumer", RelayState::Failed, 30_000, None, None),
        result("Traduire", RelayState::Answered, 900, Some(true), Some("un")),
        result("Traduire", RelayState::Answered, 4_000, Some(false), Some("deux")),
        result("Traduire", RelayState::Answered, 2_000, None, None),
        result("Traduire", RelayState::Passed, 1_000, None, Some("un")),
    ]);
    let rows: Vec<_> = results.rows.iter().map(|row| (row.rule.as_str(), row.asked, row.enough, row.judged, row.passed, row.failed, row.median_ms)).collect();
    assert_eq!(rows, [("Traduire", 4, 1, 2, 1, 0, 2_000), ("Résumer", 1, 0, 0, 0, 1, 30_000)]);
    assert_eq!(results.trials, ["un", "deux"]);
}

#[test]
fn the_engine_of_the_rlm_chat_learns_what_small_models_answered_since_its_last_turn() {
    let user = |text: &str| ChatMessage::user_text(text);
    let note = |state| RelayNote { state, model: "TINY".into(), rule: "Traduire".into(), duration_ms: 5 };
    let local = |state, text: Option<&str>| {
        Tried { notes: vec![note(state)], answer: text.map(|text| Answer { text: text.into(), interrupted: false }) }.message().unwrap()
    };
    let engine = ChatMessage { role: Role::Assistant, parts: vec![Part::Text { text: "Fait.".into(), meta: None }] };
    let marker = ChatMessage { role: Role::User, parts: vec![Part::Text { text: String::new(), meta: Some(json!({ "ui_only": true })) }] };
    let mut history = vec![user("Traduis « oui »"), local(RelayState::Answered, Some("Yes")), user("Range"), local(RelayState::Passed, None), engine];
    assert_eq!(unread_by_the_engine(&history), None);
    history.extend([user("Traduis « non »"), local(RelayState::Answered, Some("No")), marker, user("Et « si »"), local(RelayState::Answered, Some("If"))]);
    let told = unread_by_the_engine(&history).unwrap();
    assert_eq!(told.lines().skip(1).collect::<Vec<_>>(), ["User: Traduis « non »", "Small model: No", "User: Et « si »", "Small model: If"]);
}

#[test]
fn an_answer_stopped_before_its_first_word_leaves_nothing() {
    let note = RelayNote { state: RelayState::Answered, model: "TINY".into(), rule: String::new(), duration_ms: 5 };
    let tried = |text: &str| Tried { notes: vec![note.clone()], answer: Some(Answer { text: text.into(), interrupted: true }) };
    assert!(tried(" ").message().is_none());
    assert_eq!(tried("Hel").message().unwrap().parts.len(), 2);
}
