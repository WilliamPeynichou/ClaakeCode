use async_trait::async_trait;
use claakecode_core::{AppError, ModelCapabilities, ProviderStream, TokenEstimate};

use super::*;
use crate::agent::test_support::{test_turn_context, text_response, ScriptedProvider};

fn rule(name: &str, words: &[&str], max_words: usize) -> RelayRule {
    let words = words.iter().map(|word| word.to_string()).collect();
    RelayRule { name: name.into(), on: true, words, max_words, model: ModelRef::new("local", "small") }
}

fn settings(rules: Vec<RelayRule>) -> RelaySettings {
    RelaySettings { on: true, rules, never: vec!["fichier".into(), "projet".into()], instructions: "Réponds court.".into(), earlier: 2, patience_seconds: 5 }
}

#[test]
fn the_rules_choose_who_answers() {
    let settings = settings(vec![rule("Traduire", &["tradui", "translate"], 12), rule("Corriger", &["corrige l'orthographe"], 40), rule("Court", &[], 6)]);
    let local = |rule, word: &str| Choice::Local { rule, word: (!word.is_empty()).then(|| word.into()) };
    for (request, choice) in [
        ("Traduis « bonjour » en anglais", local(0, "tradui")),
        ("Peux-tu TRADUIRE ceci en espagnol : à bientôt ?", local(0, "tradui")),
        ("Corrige l’orthographe : « je sui la »", local(1, "corrige l'orthographe")),
        ("Quelle heure est-il à Tokyo ?", local(2, "")),
        ("Le produit intraduisible se vend bien mieux que tous les autres", Choice::TooLong { rule: 2, words: 11 }),
        ("Traduis le fichier en anglais", Choice::Never { word: "fichier".into() }),
        ("Traduis README.md en anglais", Choice::File { name: "README.md".into() }),
        ("Résume https://claake.com/blog", Choice::File { name: "https://claake.com/blog".into() }),
        ("Que fait src/lib/relay ?", Choice::File { name: "src/lib/relay".into() }),
        ("Traduis un deux trois quatre cinq six sept huit neuf dix onze douze", Choice::TooLong { rule: 0, words: 13 }),
    ] {
        assert_eq!(settings.choose(request), choice, "{request}");
    }
    for request in ["Et/ou", "Le 12/09/2026.", "Pi vaut 3.14", "jean@exemple.fr", "Les fruits, e.g. une pomme"] {
        assert_eq!(settings.choose(request), local(2, ""), "{request}");
    }
}

#[test]
fn a_rule_that_is_off_is_not_used() {
    let mut settings = settings(vec![rule("Court", &[], 6), rule("Traduire", &["tradui"], 12)]);
    settings.rules[0].on = false;
    assert_eq!(settings.choose("Bonjour"), Choice::NoRule);
}

#[test]
fn the_small_model_reads_the_words_of_the_last_messages_only() {
    let settings = settings(Vec::new());
    let hidden = Part::Text { text: "un rappel".into(), meta: Some(json!({ "system_reminder": true })) };
    let call = Part::ToolCall { id: "1".into(), name: "read".into(), input: json!({}), meta: None };
    let history = [
        ChatMessage::user_text("trop ancien"),
        ChatMessage { role: Role::Assistant, parts: vec![Part::Text { text: "Voilà.".into(), meta: None }, call] },
        ChatMessage { role: Role::User, parts: vec![hidden] },
        ChatMessage::user_text("Merci"),
    ];
    let request = settings.request(ModelRef::new("local", "small"), &history, "Traduis « merci »");
    let read: Vec<_> = request.transcript.iter().map(|message| visible_text(message).unwrap()).collect();
    assert_eq!(read, ["Voilà.", "Merci", "Traduis « merci »"]);
    assert_eq!(request.system_prompt.as_deref(), Some("Réponds court."));
    assert!(request.tools.is_empty());
    assert_eq!(request.effective_effort(), Some(Effort::None));
}

#[test]
fn the_word_that_hands_over_is_recognized_from_its_first_letters() {
    for (text, passes) in [
        ("", None), ("[", None), ("[PA", None), ("PASS", None), ("[PASS]", Some(true)), ("**PASS**", Some(true)), ("PASS.", Some(true)),
        ("Pas de souci", Some(false)), ("PASSAGE", Some(false)), ("Bonjour", Some(false)), ("1. Un", Some(false)),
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

async fn play(small: Arc<dyn Provider>, patience_seconds: u64) -> Played {
    let chat = ScriptedProvider::new(vec![text_response("La grande réponse")]);
    let (mut turn, mut events, store) = test_turn_context(chat.clone(), &std::env::temp_dir());
    turn.history = vec![ChatMessage::user_text("Traduis « bonjour »")];
    turn.cache_key = Some("chat".into());
    let settings = RelaySettings { patience_seconds, ..settings(vec![rule("Traduire", &["tradui"], 12)]) };
    let output = Relay { settings, rule: 0, provider: small, label: "Petit".into() }.run(turn).await;
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(serde_json::to_value(event).unwrap());
    }
    Played { output, events: seen, asked: chat.call_count(), results: RelayResult::all(&store).unwrap() }
}

/// The note of the answer, then its words.
fn answer(played: &Played) -> (String, String) {
    let answer = &played.output.history[1];
    let Part::Text { meta: Some(meta), .. } = &answer.parts[0] else { panic!("no note") };
    assert_eq!(meta["ui_only"], true);
    assert_eq!(meta["relay"]["model"], "Petit");
    (meta["relay"]["state"].as_str().unwrap().into(), visible_text(answer).unwrap())
}

#[tokio::test]
async fn the_small_model_answers_alone() {
    let small = ScriptedProvider::new(vec![text_response("Hello")]);
    let played = play(small.clone(), 5).await;
    assert_eq!(answer(&played), ("answered".into(), "Hello".into()));
    assert_eq!((played.asked, small.call_count()), (0, 1));
    assert_eq!(*small.system_prompts.lock().unwrap(), ["Réponds court."]);
    let types: Vec<_> = played.events.iter().map(|event| event["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["turn_started", "relay", "text_started", "text_chunk", "relay", "text_finished"]);
    let result = &played.results[0];
    assert_eq!((result.state, result.enough, result.conversation.clone()), (RelayState::Answered, None, Some(("chat".into(), 0))));
}

#[tokio::test]
async fn the_model_of_the_chat_takes_over() {
    let writes = |text| ScriptedProvider::new(vec![text_response(text)]) as Arc<dyn Provider>;
    let cases = [
        (writes("[PASS]"), "passed"),
        (writes("Je ne vois pas ce fichier. [PASS]"), "passed"),
        (writes(""), "failed"),
        (Arc::new(Broken { silent: false }) as Arc<dyn Provider>, "failed"),
        (Arc::new(Broken { silent: true }) as Arc<dyn Provider>, "failed"),
    ];
    for (small, state) in cases {
        let played = play(small, 1).await;
        assert_eq!(answer(&played), (state.into(), "La grande réponse".into()));
        assert_eq!(played.asked, 1);
        assert_eq!(serde_json::to_value(played.results[0].state).unwrap(), state);
    }
}

#[tokio::test]
async fn a_stop_does_not_wake_the_model_of_the_chat() {
    let chat = ScriptedProvider::new(Vec::new());
    let (mut turn, _events, store) = test_turn_context(chat.clone(), &std::env::temp_dir());
    let (stop, commands) = mpsc::unbounded_channel();
    turn.cmd_rx = commands;
    stop.send(EngineCommand::Cancel).unwrap();
    let relay = Relay { settings: settings(vec![rule("Court", &[], 6)]), rule: 0, provider: Arc::new(Broken { silent: true }), label: "Petit".into() };
    let output = relay.run(turn).await;
    assert!(output.interrupted);
    assert_eq!((output.history.len(), chat.call_count()), (1, 0));
    assert!(RelayResult::all(&store).unwrap().is_empty());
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
    RelayResult::not_enough(&store, "chat", 7).unwrap();
    RelayResult::not_enough(&store, "another", 8).unwrap();
    let results = RelayResult::all(&store).unwrap();
    assert_eq!(results.len(), KEPT_RESULTS);
    let refused: Vec<_> = results.iter().filter(|result| result.enough == Some(false)).map(|result| result.conversation.clone().unwrap().1).collect();
    assert_eq!(refused, [7]);
}
