//! The boxes that a request of the chat goes through, and the wires between them, as the user drew them.

use std::collections::HashSet;

use anyhow::Result;
use claakecode_core::ModelRef;
use serde::{Deserialize, Serialize};

use crate::AppStore;

const FLOW_KEY: &str = "relay_flow";
/// Only the first words choose the way of a request: after them comes the text it is about.
const ASKING_WORDS: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub boxes: Vec<FlowBox>,
    pub wires: Vec<Wire>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowBox {
    pub id: String,
    pub name: String,
    /// Place of its top left corner.
    pub x: i32,
    pub y: i32,
    #[serde(flatten)]
    pub work: Work,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Work {
    /// Where the requests come in.
    Request,
    /// The first case that fits a request gives its way out.
    Sort { cases: Vec<Case> },
    /// A model of this computer answers, or leaves the request.
    Model(Harness),
    /// The model of the chat, with its tools.
    Chat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub test: Test,
    /// Longer requests do not fit.
    pub max_words: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "test")]
pub enum Test {
    /// Starts of words: one of them is enough. The words between quotes do not count.
    Words { words: Vec<String> },
    /// It names a file, a folder or an address, that a small model cannot open.
    File,
    Any,
}

/// All that a small model is told.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Harness {
    pub model: ModelRef,
    pub instructions: String,
    /// Earlier messages that it reads.
    pub earlier: usize,
    /// Longest wait for its first word.
    pub patience_seconds: u64,
}

/// A way out of a box. Without a wire, it leads to the model of the chat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WayOut {
    pub from: String,
    /// The case of a sort. Nothing for the requests that fit none, and for the other boxes.
    pub case: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wire {
    #[serde(flatten)]
    pub way: WayOut,
    pub to: String,
}

/// Why a sort chose a way out.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    Word { word: String },
    File { name: String },
    Any,
    /// This case has the right words, but takes shorter requests.
    TooLong { case: String, words: usize },
    NoCase,
}

/// What a sort did with a request.
#[derive(Debug, Clone, PartialEq)]
pub struct Sorted {
    pub id: String,
    pub case: Option<String>,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Its model is not on this computer.
    NoModel,
    /// No request can come here.
    Alone,
    /// A request could come back here. It goes to the model of the chat instead.
    Circle,
}

impl WayOut {
    pub fn new(from: &str, case: Option<&str>) -> Self {
        Self { from: from.into(), case: case.map(Into::into) }
    }
}

impl FlowBox {
    /// Its cases in order, then what is left. Nothing goes out of the model of the chat.
    pub fn ways_out(&self) -> Vec<WayOut> {
        let cases = match &self.work {
            Work::Chat => return Vec::new(),
            Work::Sort { cases } => cases.as_slice(),
            Work::Request | Work::Model(_) => &[],
        };
        cases.iter().map(|case| Some(case.id.as_str())).chain([None]).map(|case| WayOut::new(&self.id, case)).collect()
    }
}

impl Flow {
    pub fn load(store: &AppStore) -> Result<Option<Self>> {
        store.load_json_setting(FLOW_KEY)
    }

    pub fn save(&self, store: &AppStore) -> Result<()> {
        store.save_json_setting(FLOW_KEY, self)
    }

    /// What to start from, with a model of this computer.
    pub fn suggested(model: ModelRef, french: bool) -> Self {
        let say = |fr: &str, en: &str| String::from(if french { fr } else { en });
        let starts = |fr: &[&str], en: &[&str]| Test::Words { words: (if french { fr } else { en }).iter().map(|word| word.to_string()).collect() };
        let case = |id: &str, name, test, max_words| Case { id: id.into(), name, test, max_words };
        let place = |id: &str, name, x, y, work| FlowBox { id: id.into(), name, x, y, work };
        let wire = |from: &str, case: Option<&str>, to: &str| Wire { way: WayOut::new(from, case), to: to.into() };
        let reach = vec![
            case("file", say("Un fichier ou une adresse", "A file or an address"), Test::File, None),
            case(
                "project",
                say("Le projet ou le code", "The project or the code"),
                starts(
                    &["fichier", "dossier", "document", "projet", "dépôt", "commit", "branche", "code", "erreur", "bug", "terminal"],
                    &["file", "folder", "document", "project", "repo", "commit", "branch", "code", "error", "bug", "terminal"],
                ),
                None,
            ),
            case(
                "news",
                say("Un fait récent ou précis", "A recent or precise fact"),
                starts(
                    &["aujourd'hui", "ce matin", "en ce moment", "actuel", "dernier", "dernière", "météo", "prix", "téléphone", "horaire"],
                    &["today", "this morning", "right now", "current", "latest", "last", "weather", "price", "phone", "opening hours"],
                ),
                None,
            ),
        ];
        let tasks = vec![
            case("translate", say("Traduire", "Translate"), starts(&["tradui", "translate"], &["translat"]), Some(300)),
            case(
                "rephrase",
                say("Reformuler ou corriger", "Rephrase or correct"),
                starts(
                    &["reformul", "réécri", "corrige l'orthographe", "corrige les fautes", "corrige ce texte"],
                    &["rephras", "rewrite", "reword", "fix the spelling", "correct the spelling", "proofread"],
                ),
                Some(300),
            ),
            case("summarize", say("Résumer un texte collé", "Summarize a pasted text"), starts(&["résum"], &["summar"]), Some(600)),
            case(
                "define",
                say("Demander une définition", "Ask for a definition"),
                starts(&["c'est quoi", "qu'est-ce que", "qu'est-ce qu'", "que veut dire", "que signifie"], &["what is", "what's", "what does", "define"]),
                Some(25),
            ),
        ];
        let instructions = say(
            "Tu réponds à une demande simple. Tu n'as ni outil, ni fichier, ni Internet.\nRéponds directement, dans la langue de la demande, sans introduction ni commentaire.\nS'il te manque un texte, un fichier, un chiffre ou une information récente, ou si tu n'es pas sûr de toi, écris seulement : [PASS]",
            "You answer a simple request. You have no tool, no file and no Internet.\nAnswer directly, in the language of the request, without introduction or comment.\nIf you miss a text, a file, a figure or recent information, or if you are not sure, write only: [PASS]",
        );
        let mut wires = vec![
            wire("request", None, "reach"),
            wire("reach", Some("file"), "chat"),
            wire("reach", Some("project"), "chat"),
            wire("reach", Some("news"), "chat"),
            wire("reach", None, "task"),
        ];
        wires.extend(tasks.iter().map(|task| wire("task", Some(&task.id), "small")));
        wires.extend([wire("task", None, "chat"), wire("small", None, "chat")]);
        Self {
            boxes: vec![
                place("request", say("Demande", "Request"), 0, 0, Work::Request),
                place("reach", say("Hors de sa portée ?", "Out of its reach?"), 260, 0, Work::Sort { cases: reach }),
                place("task", say("Quelle tâche ?", "Which task?"), 540, 170, Work::Sort { cases: tasks }),
                place("small", say("Petit modèle", "Small model"), 820, 170, Work::Model(Harness { model, instructions, earlier: 4, patience_seconds: 30 })),
                place("chat", say("Modèle du chat", "Model of the chat"), 1100, 64, Work::Chat),
            ],
            wires,
        }
    }

    pub fn find(&self, id: &str) -> Option<&FlowBox> {
        self.boxes.iter().find(|here| here.id == id)
    }

    /// The box at the end of the wire.
    pub fn after(&self, way: &WayOut) -> Option<&FlowBox> {
        self.find(&self.wires.iter().find(|wire| wire.way == *way)?.to)
    }

    /// One wire for each way out: a new one takes the place of the old one.
    pub fn connect(&mut self, way: WayOut, to: Option<&str>) {
        self.wires.retain(|wire| wire.way != way);
        self.wires.extend(to.map(|to| Wire { way, to: to.into() }));
    }

    /// A box, or a case, that is gone takes its wires away.
    pub fn drop_loose_wires(&mut self) {
        let ways: HashSet<WayOut> = self.boxes.iter().flat_map(FlowBox::ways_out).collect();
        let boxes: HashSet<&str> = self.boxes.iter().map(|here| here.id.as_str()).collect();
        self.wires.retain(|wire| ways.contains(&wire.way) && boxes.contains(wire.to.as_str()));
    }

    /// A request on its way, from the box where it comes in or from another.
    pub fn walk<'a>(&'a self, start: Option<&str>, text: &'a str) -> Walk<'a> {
        let first = self.boxes.iter().find(|here| match start {
            Some(id) => here.id == id,
            None => here.work == Work::Request,
        });
        Walk { flow: self, text, next: first, crossed: first.iter().map(|here| here.id.as_str()).collect(), rule: "", sorted: Vec::new() }
    }

    /// The boxes that the wires reach from this one.
    fn reached<'a>(&'a self, from: &'a str) -> HashSet<&'a str> {
        let mut reached = HashSet::new();
        let mut left = vec![from];
        while let Some(from) = left.pop() {
            for wire in self.wires.iter().filter(|wire| wire.way.from == from) {
                if reached.insert(wire.to.as_str()) {
                    left.push(&wire.to);
                }
            }
        }
        reached
    }

    /// What is wrong in it. `models`: those of this computer.
    pub fn problems(&self, models: &[ModelRef]) -> Vec<(&str, Problem)> {
        let start = self.boxes.iter().find(|here| here.work == Work::Request);
        let used = start.map(|start| self.reached(&start.id)).unwrap_or_default();
        let mut problems = Vec::new();
        for here in &self.boxes {
            let id = here.id.as_str();
            if matches!(&here.work, Work::Model(harness) if !models.contains(&harness.model)) {
                problems.push((id, Problem::NoModel));
            }
            if matches!(here.work, Work::Sort { .. } | Work::Model(_)) && !used.contains(id) {
                problems.push((id, Problem::Alone));
            }
            if self.reached(id).contains(id) {
                problems.push((id, Problem::Circle));
            }
        }
        problems
    }
}

/// A request on its way, from box to box.
pub struct Walk<'a> {
    flow: &'a Flow,
    text: &'a str,
    next: Option<&'a FlowBox>,
    crossed: HashSet<&'a str>,
    /// Name of the last case that it fitted.
    pub rule: &'a str,
    pub sorted: Vec<Sorted>,
}

impl<'a> Walk<'a> {
    /// The next model of this computer, or nothing when the request is for the model of the chat.
    /// Asked again, it goes on as if that model had left the request.
    pub fn next_model(&mut self) -> Option<(&'a FlowBox, &'a Harness)> {
        while let Some(here) = self.next.take() {
            let mut case = None;
            if let Work::Sort { cases } = &here.work {
                let (chosen, why) = sort(cases, self.text);
                case = chosen.map(|case| case.id.as_str());
                self.rule = chosen.map_or(self.rule, |case| &case.name);
                self.sorted.push(Sorted { id: here.id.clone(), case: case.map(Into::into), why });
            }
            self.next = self.flow.after(&WayOut::new(&here.id, case)).filter(|next| self.crossed.insert(&next.id));
            if let Work::Model(harness) = &here.work {
                return Some((here, harness));
            }
        }
        None
    }
}

/// The words that ask, without the text they are about: a pasted text comes after them, or between quotes.
fn asking(text: &str) -> String {
    let mut asking = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(['«', '“', '"']) {
        let (before, quoted) = rest.split_at(start);
        let open = quoted.chars().next().unwrap_or_default();
        let close = match open {
            '«' => '»',
            '“' => '”',
            _ => '"',
        };
        let Some(end) = quoted[open.len_utf8()..].find(close) else { break };
        asking.push_str(before);
        asking.push(' ');
        rest = &quoted[open.len_utf8() + end + close.len_utf8()..];
    }
    asking.push_str(rest);
    asking.split_whitespace().take(ASKING_WORDS).collect::<Vec<_>>().join(" ")
}

fn sort<'a>(cases: &'a [Case], text: &str) -> (Option<&'a Case>, Why) {
    let asking = asking(text);
    let spoken = plain(&asking);
    let words = text.split_whitespace().count();
    let mut why = Why::NoCase;
    for case in cases {
        let fits = match &case.test {
            Test::Any => Some(Why::Any),
            Test::File => named_file(&asking).map(|name| Why::File { name: name.into() }),
            Test::Words { words } => words.iter().find(|word| {
                let start = plain(word);
                let start = start.trim_end();
                !start.is_empty() && spoken.contains(start)
            }).map(|word| Why::Word { word: word.clone() }),
        };
        match fits {
            Some(fits) if words <= case.max_words.unwrap_or(usize::MAX) => return (Some(case), fits),
            Some(_) if why == Why::NoCase => why = Why::TooLong { case: case.name.clone(), words },
            _ => {}
        }
    }
    (None, why)
}

/// Small letters without accents, with one space before each word.
pub(super) fn plain(text: &str) -> String {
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

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
