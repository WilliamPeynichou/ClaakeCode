//! Settings › Model routing, made in Rust: its state, and what each action of the user does. `board.rs` draws the boxes and
//! their wires, `panel.rs` the settings of a box and the trials.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

use claakecode_core::{ModelRef, Provider, ProviderRequest};
use maud::{html, Markup};
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;
use uuid::Uuid;

use super::{Case, Flow, FlowBox, Harness, Relay, RelayResult, RelayState, Results, Small, Test, TrialEvent, WayOut, Work};
use crate::{
    screen::{icons, json, lapse, Drawing, Event, Point},
    AppStore,
};

mod board;
mod panel;

use board::{Gesture, Grab, View};
use panel::{Against, Trial};

/// Between two drawings of an answer that is being written.
const BETWEEN_WORDS: Duration = Duration::from_millis(50);

pub type ScreenEvent = Event<Action, Grab>;

/// What the user can do, beside moving things by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// The models of the chat, to compare with: the window knows them.
    Others(Vec<Other>),
    Open,
    /// The Escape key.
    Back,
    Close,
    Forget,
    Undo,
    Restart,
    Add(Kind),
    Zoom(f64),
    ShowAll,
    Select(String),
    Nudge(String, i32, i32),
    Remove(String),
    /// With the box at the end of the wire, or nothing to cut it.
    Connect(WayOut),
    Set(String, Setting),
    Write,
    Example(String),
    /// From the first box, or one box alone.
    Try(Option<String>),
    Stop,
    Judge(bool),
    Compare,
}

/// A box that the user adds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Model,
    Sort,
}

/// What the user changes in a box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Setting {
    Name,
    Model,
    Instructions,
    Earlier,
    Patience,
    NewCase,
    Case(String, CaseSetting),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaseSetting {
    Name,
    Test,
    Words,
    MaxWords,
    Up,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Other {
    pub model: ModelRef,
    pub label: String,
}

/// Finds the service of a model of the chat.
pub type FindProvider = Box<dyn Fn(&ModelRef) -> Result<Arc<dyn Provider>, String> + Send + Sync>;

/// What the screen needs from the app.
pub struct Needs {
    pub store: AppStore,
    pub french: bool,
    /// Those of this computer.
    pub models: Vec<Small>,
    /// To compare with a model of the chat.
    pub provider: FindProvider,
    pub tokens: fn(&ProviderRequest) -> u32,
    /// Read by the model of the chat before a request.
    pub chat_tokens: u32,
}

/// The screen, while it is shown.
#[derive(Clone)]
pub struct RelayScreen(Arc<Shown>);

struct Shown {
    editor: Mutex<Editor>,
    show: Box<dyn Fn(Drawing) + Send + Sync>,
}

impl RelayScreen {
    /// `show`: for the drawings that do not come from an action of the user.
    pub fn open(needs: Needs, show: impl Fn(Drawing) + Send + Sync + 'static) -> Self {
        Self(Arc::new(Shown { editor: Mutex::new(Editor::new(needs)), show: Box::new(show) }))
    }

    pub fn draw(&self) -> Drawing {
        self.editor().draw()
    }

    pub fn event(&self, event: ScreenEvent) -> Drawing {
        let mut editor = self.editor();
        if let Some(job) = editor.on(event) {
            editor.running = Some(self.start(editor.jobs, job));
        }
        editor.draw()
    }

    /// The chat has new results.
    pub fn refresh(&self) {
        let mut editor = self.editor();
        editor.read_results();
        let drawing = editor.draw();
        drop(editor);
        (self.0.show)(drawing);
    }

    fn editor(&self) -> MutexGuard<'_, Editor> {
        self.0.editor.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, number: u64, job: Job) -> AbortHandle {
        let teller = Teller { shown: Arc::downgrade(&self.0), number };
        let task = match job {
            Job::Try { relay, store, start, text } => tokio::spawn(async move {
                relay.trial(&store, start.as_deref(), &text, |event| teller.tell(!matches!(event, TrialEvent::Text { .. }), |trial| trial.hear(event))).await;
                teller.tell(true, Trial::end);
            }),
            Job::Compare { harness, model, provider, text } => tokio::spawn(async move {
                let reply = match provider {
                    Ok(provider) => harness.compare(&*provider, model, &text).await,
                    Err(error) => Err(error),
                };
                teller.tell(true, |trial| {
                    if let Some(against) = &mut trial.against {
                        against.reply = Some(reply);
                    }
                });
            }),
        };
        task.abort_handle()
    }
}

/// How a job says what it finds, while the screen is shown and has not started another one.
struct Teller {
    shown: Weak<Shown>,
    number: u64,
}

impl Teller {
    /// `now`: draws it at once.
    fn tell(&self, now: bool, change: impl FnOnce(&mut Trial)) {
        let Some(screen) = self.shown.upgrade().map(RelayScreen) else { return };
        let mut editor = screen.editor();
        if editor.jobs != self.number {
            return;
        }
        let Some(trial) = editor.trial() else { return };
        change(trial);
        if now || editor.last.elapsed() >= BETWEEN_WORDS {
            let drawing = editor.draw();
            drop(editor);
            (screen.0.show)(drawing);
        }
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.editor.get_mut().unwrap_or_else(PoisonError::into_inner).stop();
    }
}

/// What takes time.
enum Job {
    Try { relay: Relay, store: AppStore, start: Option<String>, text: String },
    /// The same request to another model, that is told the same.
    Compare { harness: Harness, model: ModelRef, provider: Result<Arc<dyn Provider>, String>, text: String },
}

struct Editor {
    needs: Needs,
    others: Vec<Other>,
    /// The boxes of the current language until the user changes them: then only, they are saved.
    flow: Flow,
    past: Vec<Flow>,
    results: Results,
    error: Option<String>,
    window: Option<Window>,
    /// How many were started.
    jobs: u64,
    running: Option<AbortHandle>,
    drawings: u64,
    last: Instant,
}

/// The whole window of the boxes, while it is open.
struct Window {
    /// Size of the board, once the window has measured it.
    room: Option<Point>,
    view: View,
    /// Everything stays in sight until the user moves the view.
    follows: bool,
    selected: Option<String>,
    gesture: Option<Gesture>,
    menu: Option<Menu>,
    prompt: String,
    trial: Option<Trial>,
}

/// A wire that was dropped on an empty place asks for a new box.
struct Menu {
    way: WayOut,
    /// Among the boxes, then on the screen.
    place: Point,
    at: Point,
}

impl Editor {
    fn new(needs: Needs) -> Self {
        let mut editor = Self {
            needs, others: Vec::new(), flow: Flow { boxes: Vec::new(), wires: Vec::new() }, past: Vec::new(), results: Results::default(),
            error: None, window: None, jobs: 0, running: None, drawings: 0, last: Instant::now(),
        };
        match Flow::load(&editor.needs.store) {
            Ok(saved) => editor.flow = saved.or_else(|| editor.suggested()).unwrap_or(editor.flow),
            Err(error) => editor.error = Some(error.to_string()),
        }
        editor.read_results();
        editor
    }

    fn suggested(&self) -> Option<Flow> {
        self.needs.models.first().map(|small| Flow::suggested(small.model.clone(), self.needs.french))
    }

    fn read_results(&mut self) {
        match Results::load(&self.needs.store) {
            Ok(results) => self.results = results,
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn on(&mut self, event: ScreenEvent) -> Option<Job> {
        match event {
            Event::Act { on, value } => return self.act(on, value),
            Event::Gone => self.close(),
            event => self.by_hand(event),
        }
        None
    }

    fn act(&mut self, action: Action, value: String) -> Option<Job> {
        match &action {
            Action::Others(others) => self.others.clone_from(others),
            Action::Open => self.window = Some(Window::new()),
            Action::Forget => {
                self.error = RelayResult::forget_all(&self.needs.store).err().map(|error| error.to_string());
                self.read_results();
            }
            _ => return self.act_in_window(action, value),
        }
        None
    }

    fn act_in_window(&mut self, action: Action, typed: String) -> Option<Job> {
        let window = self.window.as_mut()?;
        let menu = window.menu.take();
        let value = typed.trim();
        match action {
            Action::Others(_) | Action::Open | Action::Forget => {}
            Action::Back if menu.is_some() => {}
            Action::Back | Action::Close => self.close(),
            Action::Undo => {
                if let Some(flow) = self.past.pop() {
                    self.save(flow);
                }
            }
            Action::Restart => {
                self.select(None);
                if let Some(flow) = self.suggested() {
                    self.change(flow);
                }
            }
            Action::Add(kind) => self.add(kind, menu),
            Action::Zoom(by) => window.zoom(by, None),
            Action::ShowAll => window.follows = true,
            Action::Select(id) => self.select(Some(id)),
            Action::Nudge(id, x, y) => self.edit(&id, |here, _| {
                here.x += x;
                here.y += y;
            }),
            Action::Remove(id) => {
                let mut flow = self.flow.clone();
                flow.boxes.retain(|here| here.id != id || matches!(here.work, Work::Request | Work::Chat));
                flow.drop_loose_wires();
                self.change(flow);
            }
            Action::Connect(way) => {
                let mut flow = self.flow.clone();
                flow.connect(way, (!value.is_empty()).then_some(value));
                self.change(flow);
            }
            Action::Set(id, setting) => {
                let new_case = self.new_case();
                self.edit(&id, |here, models| set(here, setting, value, models, new_case));
            }
            Action::Write => window.prompt = typed,
            Action::Example(prompt) => window.prompt = prompt,
            Action::Try(start) => return self.try_it(start),
            Action::Stop => {
                self.stop();
                if let Some(trial) = self.trial() {
                    trial.end();
                }
            }
            Action::Judge(enough) => self.judge(enough),
            Action::Compare => return self.compare(value),
        }
        None
    }

    fn close(&mut self) {
        self.stop();
        self.window = None;
        // The requests that a small model left are counted by the trials themselves.
        self.read_results();
    }

    /// Ends what is running.
    fn stop(&mut self) {
        self.jobs += 1;
        if let Some(job) = self.running.take() {
            job.abort();
        }
    }

    fn trial(&mut self) -> Option<&mut Trial> {
        self.window.as_mut()?.trial.as_mut()
    }

    fn select(&mut self, id: Option<String>) {
        if id.is_none() {
            self.stop();
        }
        let Some(window) = &mut self.window else { return };
        if id.is_none() {
            window.trial = None;
        }
        window.selected = id;
        window.bring_into_sight(&self.flow);
    }

    /// Saves it, and keeps the one before to undo.
    fn change(&mut self, flow: Flow) {
        if flow != self.flow {
            self.past.push(self.flow.clone());
            self.save(flow);
        }
    }

    fn save(&mut self, flow: Flow) {
        self.error = flow.save(&self.needs.store).err().map(|error| error.to_string());
        self.flow = flow;
    }

    fn edit(&mut self, id: &str, change: impl FnOnce(&mut FlowBox, &[Small])) {
        let mut flow = self.flow.clone();
        let Some(here) = flow.boxes.iter_mut().find(|here| here.id == id) else { return };
        change(here, &self.needs.models);
        flow.drop_loose_wires();
        self.change(flow);
    }

    fn new_case(&self) -> Case {
        Case { id: Uuid::new_v4().to_string(), name: self.say("Nouveau cas", "New case").into(), test: Test::Words { words: Vec::new() }, max_words: None }
    }

    fn add(&mut self, kind: Kind, menu: Option<Menu>) {
        let suggested = self.suggested().into_iter().flat_map(|flow| flow.boxes).map(|here| here.work).find(|work| matches!(work, Work::Model(_)));
        let (name, work) = match (kind, suggested) {
            (Kind::Model, Some(work)) => (self.say("Petit modèle", "Small model"), work),
            _ => (self.say("Nouveau tri", "New sort"), Work::Sort { cases: vec![self.new_case()] }),
        };
        let place = match &menu {
            Some(menu) => Point { x: menu.place.x, y: menu.place.y - 25.0 },
            None => board::free_place(&self.flow.boxes),
        };
        let id = Uuid::new_v4().to_string();
        let mut flow = self.flow.clone();
        flow.boxes.push(FlowBox { id: id.clone(), name: name.into(), x: board::on_grid(place.x), y: board::on_grid(place.y), work });
        if let Some(menu) = menu {
            flow.connect(menu.way, Some(&id));
        }
        self.change(flow);
        self.select(Some(id));
    }

    fn try_it(&mut self, start: Option<String>) -> Option<Job> {
        self.stop();
        let window = self.window.as_mut()?;
        let text = window.prompt.trim().to_string();
        if text.is_empty() {
            return None;
        }
        window.selected = None;
        // The whole way is in sight.
        window.follows = true;
        window.trial = Some(Trial::new(&text, start.clone()));
        let relay = Relay { flow: self.flow.clone(), models: self.needs.models.clone() };
        Some(Job::Try { relay, store: self.needs.store.clone(), start, text })
    }

    fn judge(&mut self, enough: bool) {
        let Some(trial) = self.trial() else { return };
        let Some((_, rule, model, reply)) = trial.answer() else { return };
        let result = RelayResult {
            at_ms: 0,
            conversation: None,
            prompt: Some(trial.request.clone()),
            rule: rule.into(),
            model: model.into(),
            state: RelayState::Answered,
            duration_ms: reply.duration_ms,
            enough: Some(enough),
        };
        trial.enough = Some(enough);
        self.error = result.record(&self.needs.store).err().map(|error| error.to_string());
        self.read_results();
    }

    /// `id`: the model to compare with, or nothing.
    fn compare(&mut self, id: &str) -> Option<Job> {
        self.stop();
        let trial = self.window.as_mut()?.trial.as_mut()?;
        let answered = trial.answer()?.0.to_string();
        trial.against = None;
        let small = self.needs.models.iter().find(|small| id_of(&small.model) == id);
        let (model, provider) = match small {
            Some(small) => (small.model.clone(), Ok(small.provider.clone())),
            None => {
                let model = &self.others.iter().find(|other| id_of(&other.model) == id)?.model;
                (model.clone(), (self.needs.provider)(model))
            }
        };
        trial.against = Some(Against { id: id.into(), reply: None });
        let text = trial.request.clone();
        let Work::Model(harness) = &self.flow.find(&answered)?.work else { return None };
        Some(Job::Compare { harness: harness.clone(), model, provider, text })
    }

    fn say(&self, french: &'static str, english: &'static str) -> &'static str {
        if self.needs.french { french } else { english }
    }

    fn time(&self, ms: u64) -> String {
        lapse(ms, self.needs.french)
    }

    fn draw(&mut self) -> Drawing {
        if let Some(window) = &mut self.window {
            window.show_all(&self.flow);
        }
        self.last = Instant::now();
        self.drawings += 1;
        Drawing { at: self.drawings, html: self.page().into_string() }
    }

    fn page(&self) -> Markup {
        let t = |french, english| self.say(french, english);
        html! {
            header.settings-pane__header {
                div.settings-pane__header-text {
                    h1.settings-pane__title {
                        (t("Orchestrateur de modèles", "Model routing")) " "
                        span.settings-pane__chip { (t("Bac à sable", "Experiment")) }
                    }
                    p.settings-pane__subtitle {
                        (t("Un modèle de cet ordinateur répond aux demandes simples. Les autres vont au modèle choisi dans le chat.",
                           "A model of this computer answers the simple requests. The others go to the model chosen in the chat."))
                    }
                }
            }
            div.settings-pane__body.local-ai.relay {
                (self.trouble())
                @if self.needs.models.is_empty() {
                    div.local-ai__card {
                        p { (t("Il faut d\'abord un modèle local, à télécharger dans IA locale.", "A local model is needed first, to download in Local AI.")) }
                        button.settings-pane__btn type="button" data-primary="true" data-go="localAi" { (t("Ouvrir IA locale", "Open Local AI")) }
                    }
                } @else {
                    section.local-ai__block {
                        h2 { (self.title()) }
                        small {
                            (t("Chaque demande suit les fils, de boîte en boîte. Sans fil, elle va au modèle du chat.",
                               "Each request follows the wires, from box to box. Without a wire, it goes to the model of the chat."))
                        }
                        button.relay__picture type="button" data-act=(json(&Action::Open)) {
                            (board::picture(&self.flow))
                            span.settings-pane__btn data-primary="true" { (t("Ouvrir le schéma", "Open the diagram")) }
                        }
                    }
                    section.local-ai__block {
                        h2 { (t("L\'utiliser", "Use it")) }
                        p {
                            (t("Dans le chat ou le RLM : bouton « Agir », puis « Orchestrateur ». Une réponse locale est signalée, et peut être refaite avec le modèle du chat.",
                               "In the chat or the RLM: the \"Act\" button, then \"Model routing\". A local answer is marked, and can be asked again to the model of the chat."))
                        }
                    }
                    (self.table())
                    @if let Some(window) = &self.window { (self.dialog(window)) }
                }
            }
        }
    }

    fn trouble(&self) -> Markup {
        html! { @if let Some(error) = &self.error { p.local-ai__error role="alert" { (error) } } }
    }

    fn title(&self) -> &'static str {
        self.say("Le chemin des demandes", "The path of the requests")
    }

    fn table(&self) -> Markup {
        let t = |french, english| self.say(french, english);
        let of = t("sur", "of");
        html! {
            section.local-ai__block {
                h2 { (t("Résultats", "Results")) }
                @if self.results.rows.is_empty() {
                    p.local-ai__quiet {
                        (t("Les essais jugés et les réponses locales du chat s\'ajoutent ici.", "The trials you judge and the local answers of the chat come here."))
                    }
                } @else {
                    div.relay__table {
                        table {
                            thead {
                                tr {
                                    th { (t("Cas", "Case")) }
                                    th { (t("Demandes", "Requests")) }
                                    th { (t("Suffisantes", "Enough")) }
                                    th { (t("Laissées", "Left")) }
                                    th { (t("Durée", "Time")) }
                                }
                            }
                            tbody {
                                @for row in &self.results.rows {
                                    tr {
                                        td { @if row.rule.is_empty() { "—" } @else { (row.rule) } small { (row.model) } }
                                        td { (row.asked) }
                                        td { @if row.judged == 0 { "—" } @else { (row.enough) " " (of) " " (row.judged) } }
                                        td { (row.passed) @if row.failed > 0 { " + " (row.failed) " " (t("en échec", "failed")) } }
                                        td { (self.time(row.median_ms)) }
                                    }
                                }
                            }
                        }
                    }
                    button.local-ai__another type="button" data-act=(json(&Action::Forget)) { (t("Effacer les résultats", "Clear the results")) }
                }
            }
        }
    }

    fn kinds(&self) -> [(Kind, icons::Icon, &'static str); 2] {
        [
            (Kind::Model, icons::CPU, self.say("Ajouter un modèle", "Add a model")),
            (Kind::Sort, icons::ROUTING, self.say("Ajouter un tri", "Add a sort")),
        ]
    }

    fn dialog(&self, window: &Window) -> Markup {
        let t = |french, english| self.say(french, english);
        let close = t("Fermer", "Close");
        html! {
            dialog.relay-dialog.local-ai aria-label=(self.title()) data-act=(json(&Action::Back)) data-keys=(json(&BTreeMap::from([("Mod+z", Action::Undo)]))) {
                header.relay-dialog__head {
                    h2 { (self.title()) }
                    (self.trouble())
                    @for (kind, icon, label) in self.kinds() {
                        button.settings-pane__btn type="button" data-act=(json(&Action::Add(kind))) { (icon.draw(14)) (label) }
                    }
                    button.settings-pane__btn type="button" disabled[self.past.is_empty()] data-act=(json(&Action::Undo)) { (t("Annuler", "Undo")) }
                    button.settings-pane__btn type="button" data-act=(json(&Action::Restart)) { (t("Schéma de départ", "First diagram")) }
                    button.local-ai__trash.relay-dialog__close type="button" aria-label=(close) title=(close) data-act=(json(&Action::Close)) { (icons::CLOSE.draw(18)) }
                }
                div.relay-dialog__body {
                    (self.board(window))
                    (self.panel(window))
                }
                (self.request_to_try(window))
            }
        }
    }
}

impl Window {
    fn new() -> Self {
        Self { room: None, view: View { x: 0.0, y: 0.0, zoom: 1.0 }, follows: true, selected: None, gesture: None, menu: None, prompt: String::new(), trial: None }
    }
}

fn set(here: &mut FlowBox, setting: Setting, value: &str, models: &[Small], new_case: Case) {
    match (setting, &mut here.work) {
        (Setting::Name, _) if !value.is_empty() => here.name = value.into(),
        (Setting::Model, Work::Model(harness)) => {
            if let Some(small) = models.iter().find(|small| id_of(&small.model) == value) {
                harness.model = small.model.clone();
            }
        }
        (Setting::Instructions, Work::Model(harness)) => harness.instructions = value.into(),
        (Setting::Earlier, Work::Model(harness)) => harness.earlier = value.parse().unwrap_or(harness.earlier),
        (Setting::Patience, Work::Model(harness)) => harness.patience_seconds = value.parse().unwrap_or(harness.patience_seconds),
        (Setting::NewCase, Work::Sort { cases }) => cases.push(new_case),
        (Setting::Case(id, setting), Work::Sort { cases }) => {
            let Some(at) = cases.iter().position(|case| case.id == id) else { return };
            match setting {
                CaseSetting::Name if value.is_empty() => {}
                CaseSetting::Name => cases[at].name = value.into(),
                CaseSetting::Test => {
                    cases[at].test = match value {
                        "file" => Test::File,
                        "any" => Test::Any,
                        _ => Test::Words { words: Vec::new() },
                    }
                }
                CaseSetting::Words => {
                    let words = value.split(',').map(str::trim).filter(|word| !word.is_empty());
                    cases[at].test = Test::Words { words: words.map(Into::into).collect() };
                }
                CaseSetting::MaxWords => cases[at].max_words = value.parse::<f64>().ok().map(|count| count.round() as usize).filter(|count| *count > 0),
                CaseSetting::Up if at > 0 => cases.swap(at - 1, at),
                CaseSetting::Up => {}
                CaseSetting::Remove => drop(cases.remove(at)),
            }
        }
        _ => {}
    }
}

/// As in the lists of models.
fn id_of(model: &ModelRef) -> String {
    format!("{}/{}", model.provider, model.name)
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
