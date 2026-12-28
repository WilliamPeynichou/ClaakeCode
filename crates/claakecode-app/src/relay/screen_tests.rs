use kuchikiki::{traits::TendrilSink, NodeRef};
use serde_json::{json, Value};

use super::*;
use crate::agent::test_support::{text_response, ScriptedProvider};

/// The window, played: it shows the drawing, and sends back what the drawing gave to its elements.
struct Shown {
    screen: RelayScreen,
    store: AppStore,
    drawing: Arc<Mutex<Drawing>>,
}

fn local(name: &str) -> ModelRef {
    ModelRef::new("local", name)
}

fn answers(texts: &[&str]) -> Arc<dyn Provider> {
    ScriptedProvider::new(texts.iter().map(|text| text_response(text)).collect())
}

fn open(small: Option<Arc<dyn Provider>>) -> Shown {
    let store = AppStore::in_memory().unwrap();
    let models = small.map(|provider| Small { model: local("tiny"), label: "Tiny".into(), provider });
    let needs = Needs {
        store: store.clone(),
        french: true,
        models: models.into_iter().collect(),
        provider: Box::new(|model| if model.name == "big" { Ok(answers(&["Hasta luego"])) } else { Err("unknown".into()) }),
        tokens: |request| request.system_prompt.as_ref().map_or(0, |system| system.len() as u32 / 4),
        chat_tokens: 7_400,
    };
    let drawing = Arc::new(Mutex::new(Drawing { at: 0, html: String::new() }));
    let shown = drawing.clone();
    let screen = RelayScreen::open(needs, move |drawing| show(&shown, drawing));
    show(&drawing, screen.draw());
    Shown { screen, store, drawing }
}

fn show(shown: &Mutex<Drawing>, next: Drawing) {
    let mut shown = shown.lock().unwrap();
    if next.at > shown.at {
        *shown = next;
    }
}

/// The window of the boxes, on a screen where everything is at its real size.
fn open_diagram() -> Shown {
    let shown = open(Some(answers(&["Hasta pronto", "[PASS]"])));
    shown.act("button.relay__picture", "");
    shown.send(json!({ "kind": "size", "width": 1500.0, "height": 700.0 }));
    shown
}

impl Shown {
    fn page(&self) -> NodeRef {
        kuchikiki::parse_html().one(self.drawing.lock().unwrap().html.as_str()).document_node
    }

    fn count(&self, selector: &str) -> usize {
        self.page().select(selector).unwrap().count()
    }

    fn attribute(&self, selector: &str, name: &str) -> String {
        let found = self.page().select_first(selector).unwrap_or_else(|()| panic!("no {selector}"));
        let value = found.attributes.borrow().get(name).unwrap_or_else(|| panic!("no {name} on {selector}")).to_string();
        value
    }

    fn texts(&self, selector: &str) -> Vec<String> {
        self.page().select(selector).unwrap().map(|found| found.text_contents()).collect()
    }

    fn send(&self, event: Value) {
        show(&self.drawing, self.screen.event(serde_json::from_value(event).unwrap()));
    }

    /// Presses a button, or changes a field.
    fn act(&self, selector: &str, value: &str) {
        let on: Value = serde_json::from_str(&self.attribute(selector, "data-act")).unwrap();
        self.send(json!({ "kind": "act", "on": on, "value": value }));
    }

    fn key(&self, selector: &str, key: &str) {
        let keys: Value = serde_json::from_str(&self.attribute(selector, "data-keys")).unwrap();
        self.send(json!({ "kind": "act", "on": keys[key] }));
    }

    /// From an element to a place among the boxes.
    fn drag(&self, selector: Option<&str>, from: (f64, f64), to: (f64, f64)) {
        let view = self.view();
        let place = |(x, y): (f64, f64)| json!({ "x": view.x + x * view.zoom, "y": view.y + y * view.zoom });
        let on: Value = selector.map_or(Value::Null, |selector| serde_json::from_str(&self.attribute(selector, "data-grab")).unwrap());
        self.send(json!({ "kind": "press", "on": on, "at": place(from) }));
        self.send(json!({ "kind": "move", "at": place(to) }));
        self.send(json!({ "kind": "release", "at": place(to) }));
    }

    fn view(&self) -> View {
        self.screen.editor().window.as_ref().unwrap().view
    }

    fn flow(&self) -> Flow {
        Flow::load(&self.store).unwrap().unwrap()
    }

    fn end_of(&self, from: &str, case: Option<&str>) -> Option<String> {
        self.flow().after(&WayOut::new(from, case)).map(|here| here.id.clone())
    }

    async fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        for _ in 0..200 {
            if done(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("never: {what}");
    }
}

#[test]
fn without_a_local_model_the_screen_says_where_to_find_one() {
    let shown = open(None);
    assert_eq!(shown.attribute(".local-ai__card button", "data-go"), "localAi");
    assert_eq!(shown.count(".relay__picture"), 0);
}

#[test]
fn nothing_is_saved_before_the_first_change() {
    let shown = open_diagram();
    assert_eq!((shown.count(".relay-box"), shown.count("rect")), (5, 5));
    assert!(Flow::load(&shown.store).unwrap().is_none());
    // A press without a move chooses the box.
    shown.drag(Some("#relay-box-task"), (560.0, 190.0), (561.0, 191.0));
    assert_eq!(shown.attribute("aside", "aria-label"), "Réglages de « Quelle tâche ? »");
    assert!(Flow::load(&shown.store).unwrap().is_none());
    // A press beside the boxes leaves it.
    shown.drag(None, (30.0, 500.0), (30.0, 501.0));
    assert_eq!(shown.count("aside"), 0);
}

#[test]
fn boxes_and_wires_follow_the_hand() {
    let shown = open_diagram();
    shown.drag(Some("#relay-box-chat"), (1_110.0, 80.0), (1_083.0, 204.0));
    let chat = shown.flow().find("chat").unwrap().clone();
    assert_eq!((chat.x, chat.y), (1_070, 190));

    // To a box: the old wire goes away. To the request, or to the same box, nothing happens.
    shown.drag(Some("#relay-way-task-summarize"), (730.0, 285.0), (1_100.0, 200.0));
    assert_eq!(shown.end_of("task", Some("summarize")).as_deref(), Some("chat"));
    shown.drag(Some("#relay-way-task-summarize"), (730.0, 285.0), (20.0, 20.0));
    shown.drag(Some("#relay-way-task-summarize"), (730.0, 285.0), (600.0, 200.0));
    assert_eq!((shown.end_of("task", Some("summarize")).as_deref(), shown.count("[role=menu]")), (Some("chat"), 0));

    // To an empty place: a new box, already wired. Both changes are taken back one by one.
    shown.drag(Some("#relay-way-task-summarize"), (730.0, 285.0), (860.0, 420.0));
    shown.act("[role=menu] [autofocus]", "");
    let added = shown.flow().boxes.last().unwrap().clone();
    assert_eq!((added.x, added.y), (860, 400), "{added:?}");
    assert!(matches!(&added.work, Work::Model(harness) if harness.model.name == "tiny"));
    assert_eq!(shown.end_of("task", Some("summarize")), Some(added.id.clone()));
    assert_eq!(shown.count(&format!("#relay-panel-{}", added.id)), 1);
    shown.key("dialog", "Mod+z");
    assert_eq!(shown.end_of("task", Some("summarize")).as_deref(), Some("chat"));
    shown.key("dialog", "Mod+z");
    assert_eq!(shown.end_of("task", Some("summarize")).as_deref(), Some("small"));

    // A wire is cut in its middle.
    shown.act("#relay-wire-task-translate [data-cut]", "");
    assert_eq!(shown.end_of("task", Some("translate")), None);
    assert_eq!(shown.count("#relay-way-task-translate [data-free]"), 1);
}

#[test]
fn the_keyboard_moves_chooses_and_removes_a_box() {
    let shown = open_diagram();
    shown.key("#relay-box-small", "Shift+ArrowDown");
    shown.key("#relay-box-small", "ArrowLeft");
    let small = shown.flow().find("small").unwrap().clone();
    assert_eq!((small.x, small.y), (810, 220));
    shown.key("#relay-box-chat", "Delete");
    shown.key("#relay-box-task", "Backspace");
    let left: Vec<_> = shown.flow().boxes.iter().map(|here| here.id.clone()).collect();
    assert_eq!(left, ["request", "reach", "small", "chat"]);
    assert!(shown.attribute("#relay-box-small", "aria-label").ends_with("Aucune demande n\'arrive ici"));
}

#[test]
fn the_view_stays_where_the_user_put_it() {
    let shown = open_diagram();
    let all = shown.view();
    shown.send(json!({ "kind": "scroll", "by": { "x": -3_000.0, "y": 0.0 } }));
    shown.send(json!({ "kind": "zoom", "by": 1.5, "at": { "x": 0.0, "y": 0.0 } }));
    let moved = shown.view();
    assert_eq!((moved.x, moved.zoom), ((all.x + 3_000.0) * 1.5, all.zoom * 1.5));
    // The change of a box does not move it, but the choice of one that is out of sight does.
    shown.key("#relay-box-request", "ArrowUp");
    assert_eq!(shown.view(), moved);
    shown.key("#relay-box-chat", "Enter");
    let (view, chat) = (shown.view(), shown.flow().find("chat").unwrap().clone());
    let right = view.x + (f64::from(chat.x) + 190.0) * view.zoom;
    assert_eq!(right.round(), 1_500.0 - 330.0 - 16.0);
    shown.act("button[data-act*=showAll]", "");
    let all = shown.view();
    assert!(all.x + f64::from(chat.x) * all.zoom + 190.0 * all.zoom < 1_170.0);
}

#[test]
fn a_box_is_set_without_the_pointer() {
    let shown = open_diagram();
    shown.key("#relay-box-task", "Enter");
    shown.act("#relay-case-translate textarea", " tradui, , en anglais,");
    shown.act("#relay-case-translate input[type=number]", "12.6");
    shown.act("#relay-case-define button", "");
    for case in ["summarize", "rephrase"] {
        shown.act(&format!("#relay-case-{case} button:nth-of-type(2)"), "");
    }
    shown.act("#relay-case-define .relay-panel__field select", "any");
    shown.act("[aria-label=\"Fil de « Tout le reste »\"]", "small");
    let Work::Sort { cases } = shown.flow().find("task").unwrap().work.clone() else { panic!() };
    let read: Vec<_> = cases.iter().map(|case| (case.id.as_str(), case.test.clone(), case.max_words)).collect();
    assert_eq!(read, [("translate", Test::Words { words: vec!["tradui".into(), "en anglais".into()] }, Some(13)), ("define", Test::Any, Some(25))]);
    assert_eq!(shown.flow().wires.iter().filter(|wire| wire.way.from == "task").count(), 3);
    assert_eq!(shown.end_of("task", None).as_deref(), Some("small"));

    shown.key("#relay-box-small", "Enter");
    // A box keeps a name.
    shown.act("aside input", "  ");
    assert_eq!(shown.attribute("aside input", "value"), "Petit modèle");
    shown.act("aside input", " <b>Rapide</b> ");
    assert_eq!((shown.texts("#relay-box-small strong"), shown.count("aside b")), (vec!["<b>Rapide</b>".to_string()], 0));
    shown.act("[aria-label=Consignes]", "Réponds en un mot.");
    let Work::Model(harness) = shown.flow().find("small").unwrap().work.clone() else { panic!() };
    assert_eq!(harness.instructions, "Réponds en un mot.");
    assert!(shown.texts("aside small").concat().starts_with("Environ 4 tokens à lire avant la demande. Le chat en fait lire 7\u{202f}400"));
}

#[tokio::test]
async fn a_trial_shows_its_way_then_its_answer_is_judged_and_compared() {
    let shown = open_diagram();
    shown.send(json!({ "kind": "act", "on": { "others": [{ "model": { "provider": "anthropic", "name": "big" }, "label": "Grand" }] } }));
    shown.act(".relay-dialog__examples button", "");
    assert_eq!(shown.texts("textarea[data-live]"), ["Traduis « à bientôt » en espagnol"]);
    shown.key("textarea[data-live]", "Enter");
    shown.until("an answer", |shown| shown.count("[role=group]") == 1).await;
    assert_eq!(shown.texts(".relay-steps__text"), ["Hasta pronto"]);
    assert_eq!(shown.texts(".relay-steps p")[1], "Traduire : mot « tradui »");
    assert_eq!((shown.count(".relay-wire[data-taken]"), shown.attribute("#relay-box-small", "data-state")), (3, "done".into()));

    shown.act("[data-act=\\\"compare\\\"]", "anthropic/big");
    shown.until("another answer", |shown| shown.texts(".relay-steps__text").len() == 2 && shown.texts(".relay-steps__text")[1] == "Hasta luego").await;
    shown.act("[role=group] button", "");
    assert_eq!(shown.attribute("[role=group] button", "aria-pressed"), "true");

    // It leaves the next one: there is nothing to judge. The whole way is in sight again.
    shown.send(json!({ "kind": "scroll", "by": { "x": 9_000.0, "y": 0.0 } }));
    shown.act("textarea[data-live]", "Résume mes mails");
    shown.act(".relay-dialog__trial button", "");
    assert!(shown.view().x > 0.0);
    shown.until("the model of the chat", |shown| shown.count("#relay-box-chat[data-state]") == 1).await;
    assert_eq!((shown.attribute("#relay-box-small", "data-state"), shown.count("[role=group]")), ("left".into(), 0));
    shown.act("dialog", "");
    assert_eq!(shown.count("dialog"), 0);
    let rows: Vec<_> = shown.page().select("tbody tr").unwrap().map(|row| row.text_contents()).collect();
    assert!(rows[0].starts_with("Résumer un texte collé") && rows[1].contains("1 sur 1"), "{rows:?}");
}

/// Never answers.
struct Silent;

#[async_trait::async_trait]
impl Provider for Silent {
    fn name(&self) -> &str {
        "local"
    }

    fn capabilities(&self, _: &ModelRef) -> Option<claakecode_core::ModelCapabilities> {
        None
    }

    async fn estimate_tokens(&self, _: ProviderRequest) -> Result<claakecode_core::TokenEstimate, claakecode_core::AppError> {
        Ok(claakecode_core::TokenEstimate { input_tokens: 0, exact: false })
    }

    async fn stream(&self, _: ProviderRequest) -> Result<claakecode_core::ProviderStream, claakecode_core::AppError> {
        std::future::pending().await
    }
}

#[tokio::test]
async fn a_trial_ends_with_the_user() {
    let shown = open(Some(Arc::new(Silent)));
    shown.act("button.relay__picture", "");
    let ask = || {
        shown.act("textarea[data-live]", "Traduis « oui »");
        shown.act(".relay-dialog__trial button", "");
        shown.screen.editor().running.clone().unwrap()
    };
    let first = ask();
    shown.until("the wait", |shown| shown.texts(".relay-steps__text") == ["Lit la demande…"]).await;
    shown.act(".relay-dialog__trial button", "");
    shown.until("the end", |_| first.is_finished()).await;
    assert_eq!((shown.texts(".relay-dialog__trial button"), shown.count(".relay-steps__text")), (vec!["Essayer".to_string()], 0));
    // A screen that goes away takes its trial with it.
    let second = ask();
    shown.send(json!({ "kind": "gone" }));
    let ended = |job: &AbortHandle| job.is_finished();
    shown.until("the end", |_| ended(&second)).await;
}
