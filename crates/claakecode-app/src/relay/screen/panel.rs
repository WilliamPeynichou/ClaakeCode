//! Beside the boxes: the settings of one of them, or what a trial did. Under them: the request to try.

use std::collections::{BTreeMap, HashMap, HashSet};

use maud::{html, Markup};

use super::{board::PANEL, id_of, Action, CaseSetting, Editor, Setting, Window};
use crate::{
    relay::{Case, Flow, FlowBox, Harness, Reply, Small, Step, Test, TrialEvent, WayOut, Why, Work},
    screen::{icons, json, thousands},
};

const EARLIER: [usize; 4] = [0, 2, 4, 8];
const PATIENCE: [u64; 5] = [10, 30, 60, 120, 300];
/// Requests of the last trials that the user can take again.
const SHOWN_EARLIER: usize = 3;

pub(super) struct Trial {
    pub request: String,
    /// The only box that is tried.
    start: Option<String>,
    steps: Vec<Step>,
    /// The box that answers now, and what it has written.
    asking: Option<String>,
    text: String,
    ended: bool,
    /// What the user thinks of the answer.
    pub enough: Option<bool>,
    pub against: Option<Against>,
}

/// Another model, that is told the same.
pub(super) struct Against {
    pub id: String,
    pub reply: Option<Result<Reply, String>>,
}

pub(super) struct BoxState {
    pub text: String,
    pub kind: &'static str,
}

impl Trial {
    pub fn new(request: &str, start: Option<String>) -> Self {
        Self { request: request.into(), start, steps: Vec::new(), asking: None, text: String::new(), ended: false, enough: None, against: None }
    }

    pub fn hear(&mut self, event: TrialEvent) {
        match event {
            TrialEvent::Text { delta } => return self.text.push_str(&delta),
            TrialEvent::Step { step } => {
                self.steps.push(step);
                self.asking = None;
            }
            TrialEvent::Asking { id } => self.asking = Some(id),
        }
        self.text.clear();
    }

    pub fn end(&mut self) {
        self.asking = None;
        self.ended = true;
    }

    /// The box that answered, its rule and its model.
    pub fn answer(&self) -> Option<(&str, &str, &str, &Reply)> {
        match self.steps.last()? {
            Step::Replied { id, rule, model, reply } if self.ended && !reply.passed => Some((id, rule, model, reply)),
            _ => None,
        }
    }

    pub fn ways_taken(&self, flow: &Flow) -> HashSet<WayOut> {
        let request = flow.boxes.iter().find(|here| here.work == Work::Request && self.start.is_none());
        let steps = self.steps.iter().filter_map(|step| match step {
            Step::Sorted(sorted) => Some(WayOut::new(&sorted.id, sorted.case.as_deref())),
            Step::Replied { reply, .. } if !reply.passed => None,
            Step::Replied { id, .. } | Step::Absent { id } | Step::Failed { id, .. } => Some(WayOut::new(id, None)),
            Step::Chat { .. } => None,
        });
        request.map(|here| WayOut::new(&here.id, None)).into_iter().chain(steps).collect()
    }
}

/// Text on several lines, or on one.
enum Lines {
    One,
    Many(u8),
}

/// Saved when the user leaves it.
fn field(label: &str, value: &str, lines: Lines, placeholder: &str, action: &Action) -> Markup {
    html! {
        @match lines {
            Lines::One => { input type="text" spellcheck="false" aria-label=(label) value=(value) placeholder=(placeholder) data-act=(json(action)); }
            Lines::Many(lines) => { textarea rows=(lines) aria-label=(label) placeholder=(placeholder) data-act=(json(action)) { (value) } }
        }
    }
}

fn small_button(icon: icons::Icon, label: &str, disabled: bool, action: &Action) -> Markup {
    html! { button.local-ai__trash type="button" aria-label=(label) title=(label) disabled[disabled] data-act=(json(action)) { (icon.draw(16)) } }
}

/// A list of choices: value and name.
fn choices(label: &str, name: Option<&str>, chosen: &str, among: impl IntoIterator<Item = (String, String)>, action: &Action) -> Markup {
    html! {
        label.relay-panel__field {
            span { (label) }
            select aria-label=[name] data-act=(json(action)) {
                @for (value, name) in among { option value=(value) selected[value == chosen] { (name) } }
            }
        }
    }
}

impl Editor {
    pub(super) fn panel(&self, window: &Window) -> Markup {
        let (id, label, inside) = match (window.selected(&self.flow), &window.trial) {
            (Some(here), _) => {
                let label = if self.needs.french { format!("Réglages de « {} »", here.name) } else { format!("Settings of \"{}\"", here.name) };
                (here.id.as_str(), label, self.settings_of(window, here))
            }
            (None, Some(trial)) => ("trial", self.trial_title().into(), self.what_happened(trial)),
            (None, None) => return html! {},
        };
        html! { aside.relay-panel id={ "relay-panel-" (id) } aria-label=(label) style={ "width:" (PANEL) "px" } { (inside) } }
    }

    /// The wires are also chosen here, without the pointer.
    fn settings_of(&self, window: &Window, here: &FlowBox) -> Markup {
        let t = |french, english| self.say(french, english);
        let set = |setting| Action::Set(here.id.clone(), setting);
        let help = match here.work {
            Work::Request => t("Les demandes du chat entrent ici.", "The requests of the chat come in here."),
            Work::Sort { .. } => t(
                "Les cas sont lus de haut en bas : le premier qui convient choisit le fil. Seuls les 20 premiers mots comptent, hors guillemets.",
                "The cases are read from top to bottom: the first one that fits chooses the wire. Only the first 20 words count, outside quotes.",
            ),
            Work::Model(_) => t(
                "Il répond, ou il laisse la demande en écrivant [PASS]. Il n\'a ni outils, ni fichiers.",
                "It answers, or leaves the request by writing [PASS]. It has no tools and no files.",
            ),
            Work::Chat => t("Le modèle choisi dans le chat répond, comme d\'habitude.", "The model chosen in the chat answers, as usual."),
        };
        let rest = WayOut::new(&here.id, None);
        html! {
            @if matches!(here.work, Work::Request | Work::Chat) { h2 { (here.name) } } @else {
                div.relay-panel__line {
                    (field(t("Nom de la boîte", "Name of the box"), &here.name, Lines::One, "", &set(Setting::Name)))
                    (small_button(icons::TRASH, t("Supprimer la boîte", "Remove the box"), false, &Action::Remove(here.id.clone())))
                }
            }
            p { (help) }
            @match &here.work {
                Work::Request => { (self.leads_to(&rest, t("Va vers", "Goes to"))) }
                Work::Sort { cases } => {
                    ol.relay-panel__cases { @for (row, case) in cases.iter().enumerate() { (self.case(here, row, case)) } }
                    button.settings-pane__btn type="button" data-act=(json(&set(Setting::NewCase))) { (t("Ajouter un cas", "Add a case")) }
                    small {
                        (t("Le début d\'un mot suffit : « tradui » reconnaît « traduis » et « traduire ».",
                           "The start of a word is enough: \"translat\" matches \"translate\" and \"translation\"."))
                    }
                    (self.leads_to(&rest, self.way_name(here, &rest)))
                }
                Work::Model(harness) => {
                    (self.harness(here, harness))
                    (self.leads_to(&rest, self.way_name(here, &rest)))
                    @let written = !window.prompt.trim().is_empty();
                    button.settings-pane__btn type="button" disabled[!written] title=[(!written).then(|| t("Écrire d\'abord une demande, en bas", "First write a request, below"))]
                        data-act=(json(&Action::Try(Some(here.id.clone())))) { (t("Essayer cette boîte seule", "Try this box alone")) }
                }
                Work::Chat => {}
            }
        }
    }

    fn leads_to(&self, way: &WayOut, label: &str) -> Markup {
        let name = if self.needs.french { format!("Fil de « {label} »") } else { format!("Wire of \"{label}\"") };
        let none = (String::new(), self.say("Aucun fil (modèle du chat)", "No wire (model of the chat)").to_string());
        let boxes = self.flow.boxes.iter().filter(|here| here.id != way.from && here.work != Work::Request);
        let among = [none].into_iter().chain(boxes.map(|here| (here.id.clone(), here.name.clone())));
        choices(label, Some(&name), self.flow.after(way).map_or("", |here| &here.id), among, &Action::Connect(way.clone()))
    }

    fn case(&self, here: &FlowBox, row: usize, case: &Case) -> Markup {
        let t = |french, english| self.say(french, english);
        let set = |setting| Action::Set(here.id.clone(), Setting::Case(case.id.clone(), setting));
        let of = |french: &str, english: &str| if self.needs.french { format!("{french} « {} »", case.name) } else { format!("{english} \"{}\"", case.name) };
        let up = if self.needs.french { of("Monter le cas", "") } else { format!("Move the case \"{}\" up", case.name) };
        let (test, words) = match &case.test {
            Test::Words { words } => ("words", Some(words.join(", "))),
            Test::File => ("file", None),
            Test::Any => ("any", None),
        };
        let tests = [
            ("words", t("contient un de ces mots", "has one of these words")),
            ("file", t("cite un fichier ou un site", "names a file or a site")),
            ("any", t("n\'importe laquelle", "is any request")),
        ];
        html! {
            li id={ "relay-case-" (case.id) } {
                div.relay-panel__line {
                    (field(t("Nom du cas", "Name of the case"), &case.name, Lines::One, "", &set(CaseSetting::Name)))
                    (small_button(icons::ARROW_UP, &up, row == 0, &set(CaseSetting::Up)))
                    (small_button(icons::TRASH, &of("Supprimer le cas", "Remove the case"), false, &set(CaseSetting::Remove)))
                }
                (choices(t("Si la demande", "If the request"), None, test, tests.map(|(value, name)| (value.into(), name.into())), &set(CaseSetting::Test)))
                @if let Some(words) = words {
                    (field(&of("Mots du cas", "Words of the case"), &words, Lines::Many(2), t("traduis, en anglais", "translate, in French"), &set(CaseSetting::Words)))
                }
                label.relay-panel__field {
                    span { (t("Longueur, en mots", "Length, in words")) }
                    input type="number" min="1" max="9999" value=[case.max_words] placeholder=(t("sans limite", "no limit")) data-act=(json(&set(CaseSetting::MaxWords)));
                }
                (self.leads_to(&WayOut::new(&here.id, Some(&case.id)), t("Va vers", "Goes to")))
            }
        }
    }

    fn harness(&self, here: &FlowBox, harness: &Harness) -> Markup {
        let t = |french, english| self.say(french, english);
        let set = |setting| Action::Set(here.id.clone(), setting);
        let chosen = id_of(&harness.model);
        let known = |small: &Small| (id_of(&small.model), small.label.clone());
        let gone = (!self.needs.models.iter().any(|small| small.model == harness.model))
            .then(|| (chosen.clone(), format!("{} ({})", harness.model.name, t("absent", "missing"))));
        let instructions = t("Consignes", "Instructions");
        let number = |count: u32| thousands(count, self.needs.french);
        let (small, chat) = (number((self.needs.tokens)(&harness.request(&[], ""))), number(self.needs.chat_tokens));
        html! {
            (choices(t("Modèle local", "Local model"), None, &chosen, gone.into_iter().chain(self.needs.models.iter().map(known)), &set(Setting::Model)))
            h3 { (instructions) }
            (field(instructions, &harness.instructions, Lines::Many(9), "", &set(Setting::Instructions)))
            small {
                @if self.needs.french {
                    "Environ " (small) " tokens à lire avant la demande. Le chat en fait lire " (chat) " dans ce projet, surtout ses outils : sans carte graphique, cela demande des minutes."
                } @else {
                    "About " (small) " tokens to read before the request. The chat has " (chat) " in this project, mostly its tools: without a graphics card, this takes minutes."
                }
            }
            (choices(t("Messages précédents lus", "Earlier messages it reads"), None, &harness.earlier.to_string(), EARLIER.map(|count| (count.to_string(), count.to_string())), &set(Setting::Earlier)))
            (choices(t("Attente du premier mot", "Wait for the first word"), None, &harness.patience_seconds.to_string(), PATIENCE.map(|count| (count.to_string(), format!("{count} s"))), &set(Setting::Patience)))
        }
    }

    pub(super) fn model_name<'a>(&'a self, model: &'a claakecode_core::ModelRef) -> &'a str {
        self.needs.models.iter().find(|small| small.model == *model).map_or(&model.name, |small| &small.label)
    }

    fn name_of(&self, id: &str) -> &str {
        self.flow.find(id).map_or("", |here| &here.name)
    }

    fn trial_title(&self) -> &'static str {
        self.say("Essayer une demande", "Try a request")
    }

    /// What each box shows during a trial.
    pub(super) fn states<'a>(&self, trial: &'a Trial) -> HashMap<&'a str, BoxState> {
        let t = |french, english| self.say(french, english);
        let mut states = HashMap::new();
        for step in &trial.steps {
            let (id, text, kind) = match step {
                Step::Sorted(sorted) => (&sorted.id, self.why(&sorted.why), "done"),
                Step::Replied { id, reply, .. } if reply.passed => (id, format!("{} {}", t("A laissé la demande, après", "Left the request, after"), self.time(reply.duration_ms)), "left"),
                Step::Replied { id, reply, .. } => (id, format!("{} {}", t("A répondu en", "Answered in"), self.time(reply.duration_ms)), "done"),
                Step::Absent { id } => (id, self.problem(crate::relay::Problem::NoModel).into(), "left"),
                Step::Failed { id, .. } => (id, t("N\'a pas pu répondre", "Could not answer").into(), "left"),
                Step::Chat { id } => (id, t("Répondrait ici", "Would answer here").into(), "done"),
            };
            states.insert(id.as_str(), BoxState { text, kind });
        }
        if let Some(id) = &trial.asking {
            let text = if trial.text.is_empty() { self.reading() } else { t("Écrit…", "Writes…") };
            states.insert(id, BoxState { text: text.into(), kind: "running" });
        }
        states
    }

    fn reading(&self) -> &'static str {
        self.say("Lit la demande…", "Reads the request…")
    }

    fn why(&self, why: &Why) -> String {
        let french = self.needs.french;
        match why {
            Why::Word { word } if french => format!("mot « {word} »"),
            Why::Word { word } => format!("word \"{word}\""),
            Why::File { name } if french => format!("cite « {name} »"),
            Why::File { name } => format!("names \"{name}\""),
            Why::Any => self.say("convient à toutes", "fits all of them").into(),
            Why::TooLong { case, words } if french => format!("{words} mots, trop long pour « {case} »"),
            Why::TooLong { case, words } => format!("{words} words, too long for \"{case}\""),
            Why::NoCase => self.say("aucun cas ne convient", "no case fits").into(),
        }
    }

    /// What each box did, in words, then what the user thinks of the answer.
    fn what_happened(&self, trial: &Trial) -> Markup {
        let t = |french, english| self.say(french, english);
        let question = t("Cette réponse suffit ?", "Is this answer enough?");
        html! {
            h2 { (trial.request) }
            ol.relay-steps aria-live="polite" {
                @for step in &trial.steps { li { (self.step(step)) } }
                @if let Some(id) = &trial.asking {
                    li {
                        strong { (self.name_of(id)) }
                        @if let Some(Work::Model(harness)) = self.flow.find(id).map(|here| &here.work) { small { (self.model_name(&harness.model)) } }
                        p.relay-steps__text { @if trial.text.is_empty() { (self.reading()) } @else { (trial.text) } }
                    }
                }
            }
            @if let Some((id, _, _, reply)) = trial.answer() {
                @if let Some(Work::Model(harness)) = self.flow.find(id).map(|here| &here.work) {
                    @if reply.first_word_ms > harness.patience_seconds * 1_000 {
                        p.local-ai__warning {
                            @if self.needs.french { "Dans le chat, il aurait perdu la main : " (harness.patience_seconds) " s d\'attente au plus pour le premier mot." }
                            @else { "In the chat, it would have lost its turn: " (harness.patience_seconds) " s at most for the first word." }
                        }
                    }
                    div.relay-panel__line role="group" aria-label=(question) {
                        span { (question) }
                        @for (enough, label) in [(true, t("Oui", "Yes")), (false, t("Non", "No"))] {
                            button.settings-pane__btn type="button" aria-pressed=((trial.enough == Some(enough)).to_string()) disabled[trial.enough.is_some()]
                                data-act=(json(&Action::Judge(enough))) { (label) }
                        }
                    }
                    (self.comparison(trial, harness))
                }
            }
        }
    }

    fn step(&self, step: &Step) -> Markup {
        let t = |french, english| self.say(french, english);
        html! {
            @match step {
                Step::Sorted(sorted) => {
                    strong { (self.name_of(&sorted.id)) }
                    @if let Some(here) = self.flow.find(&sorted.id) {
                        p { (self.way_name(here, &WayOut::new(&here.id, sorted.case.as_deref()))) @if self.needs.french { " " } ": " (self.why(&sorted.why)) }
                    }
                }
                Step::Replied { id, model, reply, .. } => {
                    strong { (self.name_of(id)) }
                    small { (model) }
                    (self.reply(reply))
                }
                Step::Absent { id } => {
                    strong { (self.name_of(id)) }
                    p { (self.problem(crate::relay::Problem::NoModel)) }
                }
                Step::Failed { id, error } => {
                    strong { (self.name_of(id)) }
                    p.local-ai__warning { (error) }
                }
                Step::Chat { id } => {
                    strong { (self.name_of(id)) }
                    p { (t("Dans le chat, il répondrait ici. Un essai ne l\'appelle pas.", "In the chat, it would answer here. A trial does not call it.")) }
                }
            }
        }
    }

    fn reply(&self, reply: &Reply) -> Markup {
        let (first, all) = (self.time(reply.first_word_ms), self.time(reply.duration_ms));
        html! {
            p.relay-steps__text {
                @if reply.passed { (self.say("Laisse la demande : ", "Leaves the request: ")) }
                (reply.text.trim())
            }
            small {
                @if self.needs.french { "Premier mot en " (first) ", fini en " (all) ". " (reply.read_tokens) " tokens lus, " (reply.written_tokens) " écrits." }
                @else { "First word in " (first) ", done in " (all) ". " (reply.read_tokens) " tokens read, " (reply.written_tokens) " written." }
            }
        }
    }

    /// The same request to another model, that is told the same.
    fn comparison(&self, trial: &Trial, harness: &Harness) -> Markup {
        let nobody = (String::new(), self.say("Aucun autre modèle", "No other model").to_string());
        let here = self.needs.models.iter().filter(|small| small.model != harness.model).map(|small| (id_of(&small.model), small.label.clone()));
        let online = self.others.iter().map(|other| (id_of(&other.model), other.label.clone()));
        let chosen = trial.against.as_ref().map_or("", |against| &against.id);
        html! {
            div.relay-steps.relay-steps--other {
                (choices(self.say("Comparer avec", "Compare with"), None, chosen, [nobody].into_iter().chain(here).chain(online), &Action::Compare))
                @match trial.against.as_ref().map(|against| &against.reply) {
                    Some(Some(Ok(reply))) => { (self.reply(reply)) }
                    Some(Some(Err(error))) => { p.local-ai__warning { (error) } }
                    Some(None) => { p.relay-steps__text { (self.reading()) } }
                    None => {}
                }
            }
        }
    }

    pub(super) fn request_to_try(&self, window: &Window) -> Markup {
        let t = |french, english| self.say(french, english);
        let first = [
            t("Traduis « à bientôt » en espagnol", "Translate \"see you soon\" into Spanish"),
            t("C\'est quoi une API ? Une phrase.", "What is an API? One sentence."),
            t("Quelle est la météo à Nantes ?", "What is the weather in Nantes?"),
        ];
        let earlier: Vec<&str> = self.results.trials.iter().map(String::as_str).take(SHOWN_EARLIER).collect();
        let examples = if earlier.is_empty() { &first[..] } else { &earlier[..] };
        let running = window.trial.as_ref().is_some_and(|trial| !trial.ended);
        let run = Action::Try(None);
        html! {
            div.relay-dialog__trial {
                @if window.prompt.is_empty() && window.trial.is_none() {
                    div.relay-dialog__examples {
                        @for example in examples { button.settings-pane__btn type="button" data-act=(json(&Action::Example(example.to_string()))) { (example) } }
                    }
                }
                textarea rows="2" aria-label=(self.trial_title()) placeholder=(t("Écrire une demande à essayer, comme dans le chat", "Write a request to try, as in the chat"))
                    data-live data-act=(json(&Action::Write)) data-keys=(json(&BTreeMap::from([("Enter", &run)]))) { (window.prompt) }
                @if running { button.settings-pane__btn type="button" data-act=(json(&Action::Stop)) { (t("Arrêter", "Stop")) } }
                @else { button.settings-pane__btn type="button" data-primary="true" disabled[window.prompt.trim().is_empty()] data-act=(json(&run)) { (t("Essayer", "Try")) } }
            }
        }
    }
}
