//! The boxes and their wires: where they are, how the hand moves them, and their drawing.

use std::collections::{BTreeMap, HashSet};

use maud::{html, Markup};
use serde::{Deserialize, Serialize};

use super::{Action, Editor, Menu, Window};
use crate::{
    relay::{Flow, FlowBox, Problem, WayOut, Work},
    screen::{icons, json, Event, Point},
};

const WIDTH: f64 = 190.0;
const HEAD: f64 = 50.0;
const ROW: f64 = 26.0;
const GRID: f64 = 10.0;
/// Under this zoom, the names are hard to read.
const READABLE: f64 = 0.75;
const LEAST_ZOOM: f64 = 0.35;
const MOST_ZOOM: f64 = 1.6;
/// Width of the panel, over the right of the board.
pub(super) const PANEL: f64 = 330.0;

/// What the user takes with the pointer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Grab {
    Box(String),
    Way(WayOut),
}

/// From the places of the boxes to the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct View {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

pub(super) enum Gesture {
    Look { start: Point, view: View },
    Move { id: String, start: Point, by: Point },
    Wire { way: WayOut, to: Point, over: Option<String> },
}

struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub(super) fn on_grid(value: f64) -> i32 {
    ((value / GRID).round() * GRID) as i32
}

/// Under the others, on the right.
pub(super) fn free_place(boxes: &[FlowBox]) -> Point {
    let far = |place: fn(&FlowBox) -> f64| boxes.iter().map(place).fold(0.0, f64::max);
    Point { x: far(|here| here.x.into()), y: far(|here| f64::from(here.y) + here.height()) + 30.0 }
}

impl FlowBox {
    fn height(&self) -> f64 {
        match self.work {
            Work::Request | Work::Chat => HEAD,
            Work::Sort { .. } | Work::Model(_) => HEAD + ROW * self.ways_out().len() as f64 + 8.0,
        }
    }

    /// Height of a way out in the box.
    fn row(&self, way: &WayOut) -> f64 {
        match self.ways_out().iter().position(|one| one == way) {
            Some(row) if self.work != Work::Request => HEAD + ROW * (row as f64 + 0.5),
            _ => HEAD / 2.0,
        }
    }

    fn way_out(&self, way: &WayOut) -> Point {
        Point { x: f64::from(self.x) + WIDTH, y: f64::from(self.y) + self.row(way) }
    }

    fn way_in(&self) -> Point {
        Point { x: self.x.into(), y: f64::from(self.y) + HEAD / 2.0 }
    }

    fn contains(&self, at: Point) -> bool {
        let (x, y) = (at.x - f64::from(self.x), at.y - f64::from(self.y));
        (0.0..=WIDTH).contains(&x) && (0.0..=self.height()).contains(&y)
    }

    fn kind(&self) -> &'static str {
        match self.work {
            Work::Request => "request",
            Work::Sort { .. } => "sort",
            Work::Model(_) => "model",
            Work::Chat => "chat",
        }
    }
}

/// The rectangle around the boxes.
fn around<'a>(boxes: impl Iterator<Item = &'a FlowBox> + Clone, margin: f64) -> Area {
    let least = |place: fn(&FlowBox) -> f64| boxes.clone().map(place).fold(f64::INFINITY, f64::min) - margin;
    let most = |place: fn(&FlowBox) -> f64| boxes.clone().map(place).fold(f64::NEG_INFINITY, f64::max) + margin;
    let (x, y) = (least(|here| here.x.into()), least(|here| here.y.into()));
    Area { x, y, width: most(|here| f64::from(here.x) + WIDTH) - x, height: most(|here| f64::from(here.y) + here.height()) - y }
}

/// The line of a wire, and its middle. Straight on, then a turn just before the box: the wires that go to the same box meet
/// there.
fn wire(from: Point, to: Point) -> (String, Point) {
    let turn = to.x - 30.0;
    if turn - from.x < 14.0 {
        let pull = ((to.x - from.x).abs() / 2.0).max(50.0);
        let line = format!("M{} {}C{} {} {} {} {} {}", from.x, from.y, from.x + pull, from.y, to.x - pull, to.y, to.x, to.y);
        return (line, Point { x: (from.x + to.x) / 2.0, y: (from.y + to.y) / 2.0 });
    }
    let bend = ((to.y - from.y) / 2.0).clamp(-12.0, 12.0);
    let round = bend.abs();
    let line = format!(
        "M{} {}H{}Q{turn} {} {turn} {}V{}Q{turn} {} {} {}H{}",
        from.x, from.y, turn - round, from.y, from.y + bend, to.y - bend, to.y, turn + round, to.y, to.x,
    );
    (line, Point { x: (from.x + turn) / 2.0, y: from.y })
}

/// The diagram in small, without words.
pub(super) fn picture(flow: &Flow) -> Markup {
    let area = around(flow.boxes.iter(), 12.0);
    html! {
        svg viewBox={ (area.x) " " (area.y) " " (area.width) " " (area.height) } aria-hidden="true" {
            @for one in &flow.wires {
                @if let (Some(from), Some(to)) = (flow.find(&one.way.from), flow.find(&one.to)) {
                    path d=(wire(from.way_out(&one.way), to.way_in()).0) {}
                }
            }
            @for here in &flow.boxes {
                rect data-kind=(here.kind()) x=(here.x) y=(here.y) width=(WIDTH) height=(here.height()) rx="18" {}
            }
        }
    }
}

impl View {
    /// The place among the boxes of a place on the board.
    fn among_boxes(self, at: Point) -> Point {
        Point { x: (at.x - self.x) / self.zoom, y: (at.y - self.y) / self.zoom }
    }
}

impl Window {
    /// Part of the board that the panel leaves free.
    fn free(&self, flow: &Flow) -> Option<Point> {
        let panel = self.trial.is_some() || self.selected(flow).is_some();
        self.room.map(|room| Point { x: room.x - if panel { PANEL } else { 0.0 }, y: room.y })
    }

    pub(super) fn selected<'a>(&self, flow: &'a Flow) -> Option<&'a FlowBox> {
        flow.find(self.selected.as_deref()?)
    }

    /// Everything, or the selected box when everything is too small to read. Until the user moves the view.
    pub(super) fn show_all(&mut self, flow: &Flow) {
        let Some(free) = self.free(flow).filter(|_| self.follows && !flow.boxes.is_empty()) else { return };
        let all = around(flow.boxes.iter(), 28.0);
        let zoom = (free.x / all.width).min(free.y / all.height).clamp(LEAST_ZOOM, 1.0);
        let (area, zoom) = match self.selected(flow) {
            Some(here) if zoom < READABLE => (around([here].into_iter(), 0.0), READABLE),
            _ => (all, zoom),
        };
        self.view = View { x: (free.x - area.width * zoom) / 2.0 - area.x * zoom, y: (free.y - area.height * zoom) / 2.0 - area.y * zoom, zoom };
    }

    /// Once the user has moved the view, only a selected box that is out of sight moves it.
    pub(super) fn bring_into_sight(&mut self, flow: &Flow) {
        let (Some(free), Some(here)) = (self.free(flow), self.selected(flow)) else { return };
        let shift = |start: f64, size: f64, most: f64| {
            let back = most - 16.0 - start - size;
            if back < 0.0 { back } else { (16.0 - start).max(0.0) }
        };
        let View { x, y, zoom } = self.view;
        self.view.x += shift(x + f64::from(here.x) * zoom, WIDTH * zoom, free.x);
        self.view.y += shift(y + f64::from(here.y) * zoom, here.height() * zoom, free.y);
    }

    /// Around a place, or around the middle.
    pub(super) fn zoom(&mut self, by: f64, at: Option<Point>) {
        let Some(room) = self.room else { return };
        let at = at.unwrap_or(Point { x: room.x / 2.0, y: room.y / 2.0 });
        let zoom = (self.view.zoom * by).clamp(LEAST_ZOOM, MOST_ZOOM);
        let ratio = zoom / self.view.zoom;
        self.view = View { x: at.x - (at.x - self.view.x) * ratio, y: at.y - (at.y - self.view.y) * ratio, zoom };
        self.follows = false;
    }

    fn drag(&mut self, flow: &Flow, at: Point) {
        match &mut self.gesture {
            Some(Gesture::Wire { way, to, over }) => {
                *to = self.view.among_boxes(at);
                let under = flow.boxes.iter().rev().find(|here| here.contains(*to));
                *over = under.filter(|here| here.id != way.from && here.work != Work::Request).map(|here| here.id.clone());
            }
            Some(Gesture::Move { start, by, .. }) => {
                *by = Point { x: (at.x - start.x) / self.view.zoom, y: (at.y - start.y) / self.view.zoom };
            }
            Some(Gesture::Look { start, view }) if at != *start => {
                self.view = View { x: view.x + at.x - start.x, y: view.y + at.y - start.y, zoom: view.zoom };
                self.follows = false;
            }
            _ => {}
        }
    }

    /// The boxes, with the one that the hand moves where it is now.
    fn boxes(&self, flow: &Flow) -> Vec<FlowBox> {
        let mut boxes = flow.boxes.clone();
        if let Some(Gesture::Move { id, by, .. }) = &self.gesture {
            if let Some(here) = boxes.iter_mut().find(|here| here.id == *id) {
                here.x = on_grid(f64::from(here.x) + by.x);
                here.y = on_grid(f64::from(here.y) + by.y);
            }
        }
        boxes
    }
}

impl Editor {
    /// The pointer, the wheel and the size of the board.
    pub(super) fn by_hand(&mut self, event: super::ScreenEvent) {
        let Some(window) = &mut self.window else { return };
        match event {
            Event::Press { on, at } => {
                window.menu = None;
                window.gesture = Some(match on {
                    Some(Grab::Box(id)) => Gesture::Move { id, start: at, by: Point::default() },
                    Some(Grab::Way(way)) => Gesture::Wire { way, to: window.view.among_boxes(at), over: None },
                    None => Gesture::Look { start: at, view: window.view },
                });
            }
            Event::Move { at } => window.drag(&self.flow, at),
            Event::Release { at } => {
                window.drag(&self.flow, at);
                self.release(at);
            }
            Event::Cancel => window.gesture = None,
            Event::Scroll { by } => {
                window.view.x -= by.x;
                window.view.y -= by.y;
                window.follows = false;
            }
            Event::Zoom { by, at } => window.zoom(by, Some(at)),
            Event::Size { width, height } => window.room = Some(Point { x: width, y: height }),
            Event::Act { .. } | Event::Gone => {}
        }
    }

    fn release(&mut self, at: Point) {
        let Some(window) = &mut self.window else { return };
        let boxes = window.boxes(&self.flow);
        match window.gesture.take() {
            Some(Gesture::Wire { way, over: Some(id), .. }) => {
                let mut flow = self.flow.clone();
                flow.connect(way, Some(&id));
                self.change(flow);
            }
            Some(Gesture::Wire { way, to, over: None }) => {
                let inside = window.free(&self.flow).is_some_and(|free| (0.0..=free.x).contains(&at.x) && (0.0..=free.y).contains(&at.y));
                if inside && !boxes.iter().any(|here| here.contains(to)) {
                    window.menu = Some(Menu { way, place: to, at });
                }
            }
            Some(Gesture::Move { id, .. }) if boxes == self.flow.boxes => self.select(Some(id)),
            Some(Gesture::Move { .. }) => {
                window.follows = false;
                self.change(Flow { boxes, wires: self.flow.wires.clone() });
            }
            Some(Gesture::Look { start, .. }) if (at.x - start.x).hypot(at.y - start.y) < 4.0 => self.select(None),
            Some(Gesture::Look { .. }) | None => {}
        }
    }

    pub(super) fn board(&self, window: &Window) -> Markup {
        let t = |french, english| self.say(french, english);
        let View { x, y, zoom } = window.view;
        let gesture = window.gesture.as_ref().map(|gesture| match gesture {
            Gesture::Look { .. } => "look",
            Gesture::Move { .. } => "move",
            Gesture::Wire { .. } => "wire",
        });
        let (less, more) = (t("Réduire", "Zoom out"), t("Agrandir", "Zoom in"));
        html! {
            div.relay-board data-stage data-gesture=[gesture] data-follows[window.follows]
                style={ "background-position:" (x) "px " (y) "px;background-size:" (zoom * 20.0) "px " (zoom * 20.0) "px" } {
                @if window.room.is_some() {
                    div.relay-board__plane style={ "transform:translate(" (x) "px," (y) "px) scale(" (zoom) ")" } { (self.plane(window)) }
                }
                @if let Some(menu) = &window.menu {
                    div.relay-dialog__menu role="menu" style={ "left:" (menu.at.x) "px;top:" (menu.at.y) "px" } {
                        @for (kind, icon, label) in self.kinds() {
                            button type="button" role="menuitem" autofocus[kind == super::Kind::Model] data-act=(json(&Action::Add(kind))) { (icon.draw(14)) (label) }
                        }
                    }
                }
                div.relay-board__zoom {
                    button type="button" aria-label=(less) title=(less) data-act=(json(&Action::Zoom(1.0 / 1.2))) { (icons::ZOOM_OUT.draw(16)) }
                    button type="button" aria-label=(more) title=(more) data-act=(json(&Action::Zoom(1.2))) { (icons::ZOOM_IN.draw(16)) }
                    button type="button" disabled[window.follows] data-act=(json(&Action::ShowAll)) { (t("Tout voir", "Show all")) }
                }
            }
        }
    }

    fn plane(&self, window: &Window) -> Markup {
        let boxes = window.boxes(&self.flow);
        let find = |id: &str| boxes.iter().find(|here| here.id == id);
        let taken = window.trial.as_ref().map(|trial| trial.ways_taken(&self.flow)).unwrap_or_default();
        let drawn = match &window.gesture {
            Some(Gesture::Wire { way, to, over }) => find(&way.from).map(|from| (from, way, over.as_deref().and_then(find).map_or(*to, FlowBox::way_in))),
            _ => None,
        };
        let mut wires: Vec<_> = self.flow.wires.iter().filter(|one| !drawn.as_ref().is_some_and(|(_, way, _)| one.way == **way)).collect();
        wires.sort_by_key(|one| taken.contains(&one.way));
        let area = around(boxes.iter(), 400.0);
        html! {
            svg style={ "left:" (area.x) "px;top:" (area.y) "px" } width=(area.width) height=(area.height)
                viewBox={ (area.x) " " (area.y) " " (area.width) " " (area.height) } {
                @for one in wires {
                    @if let (Some(from), Some(to)) = (find(&one.way.from), find(&one.to)) {
                        (self.wire(from, &one.way, to, taken.contains(&one.way)))
                    }
                }
                @if let Some((from, way, to)) = drawn {
                    g.relay-wire data-drawn { path d=(wire(from.way_out(way), to).0) {} }
                }
            }
            (self.boxes(window, &boxes, &taken))
        }
    }

    fn wire(&self, from: &FlowBox, way: &WayOut, to: &FlowBox, taken: bool) -> Markup {
        let (line, middle) = wire(from.way_out(way), to.way_in());
        let (out, into) = (self.way_name(from, way), &to.name);
        let label = if self.needs.french { format!("Couper le fil de « {out} » vers « {into} »") } else { format!("Cut the wire from \"{out}\" to \"{into}\"") };
        html! {
            g.relay-wire id={ "relay-wire-" (way.from) "-" (way.case.as_deref().unwrap_or_default()) } data-taken[taken] {
                path.relay-wire__room d=(line) {}
                path d=(line) {}
                g data-cut role="button" tabindex="0" aria-label=(label) transform={ "translate(" (middle.x) " " (middle.y) ")" } data-act=(json(&Action::Connect(way.clone()))) {
                    circle r="9" {}
                    path d="M-3 -3L3 3M3 -3L-3 3" {}
                }
            }
        }
    }

    pub(super) fn way_name<'a>(&'a self, here: &'a FlowBox, way: &WayOut) -> &'a str {
        match &here.work {
            Work::Request | Work::Chat => self.say("Demande", "Request"),
            Work::Model(_) => self.say("S\'il laisse la demande", "If it leaves the request"),
            Work::Sort { cases } => cases.iter().find(|case| Some(&case.id) == way.case.as_ref()).map_or(self.say("Tout le reste", "All the others"), |case| &case.name),
        }
    }

    fn subtitle<'a>(&'a self, here: &'a FlowBox) -> &'a str {
        match &here.work {
            Work::Request => self.say("Arrive du chat", "Comes from the chat"),
            Work::Sort { .. } => self.say("Le premier cas qui convient", "The first case that fits"),
            Work::Chat => self.say("Avec tous ses outils", "With all its tools"),
            Work::Model(harness) => self.model_name(&harness.model),
        }
    }

    fn boxes(&self, window: &Window, boxes: &[FlowBox], taken: &HashSet<WayOut>) -> Markup {
        let models: Vec<_> = self.needs.models.iter().map(|small| small.model.clone()).collect();
        let problems = self.flow.problems(&models);
        let states = window.trial.as_ref().map(|trial| self.states(trial)).unwrap_or_default();
        let over = match &window.gesture {
            Some(Gesture::Wire { over, .. }) => over.as_deref(),
            _ => None,
        };
        html! {
            @for here in boxes {
                @let selected = window.selected.as_deref() == Some(&here.id);
                @let state = states.get(here.id.as_str());
                @let wrong: Vec<_> = problems.iter().filter(|(id, _)| *id == here.id).map(|(_, problem)| self.problem(*problem)).collect();
                @let subtitle = state.map_or(self.subtitle(here), |state| &state.text);
                @let label: Vec<_> = [here.name.as_str(), subtitle].into_iter().chain(wrong.iter().copied()).collect();
                div.relay-box id={ "relay-box-" (here.id) } role="button" tabindex="0" aria-pressed=(selected) aria-label=(label.join(", "))
                    data-kind=(here.kind()) data-state=[state.map(|state| state.kind)] data-selected[selected] data-over[over == Some(&here.id)]
                    data-grab=(json(&Grab::Box(here.id.clone()))) data-keys=(json(&keys(here)))
                    style={ "left:" (here.x) "px;top:" (here.y) "px;width:" (WIDTH) "px;height:" (here.height()) "px" } {
                    @if here.work != Work::Request { i.relay-box__in {} }
                    div.relay-box__head {
                        span.relay-box__icon { (icon(here).draw(16)) }
                        span.relay-box__name { strong { (here.name) } small title=(subtitle) { (subtitle) } }
                        @if !wrong.is_empty() { span.relay-box__wrong title=(wrong.join(". ")) { (icons::DANGER.draw(15)) } }
                    }
                    @for way in here.ways_out() {
                        div.relay-box__way id={ "relay-way-" (way.from) "-" (way.case.as_deref().unwrap_or_default()) } data-taken[taken.contains(&way)]
                            data-grab=(json(&Grab::Way(way.clone()))) style={ "top:" (here.row(&way)) "px" } {
                            @if here.work != Work::Request { span data-rest[way.case.is_none()] { (self.way_name(here, &way)) } }
                            i data-free[self.flow.after(&way).is_none()] {}
                        }
                    }
                }
            }
        }
    }

    pub(super) fn problem(&self, problem: Problem) -> &'static str {
        match problem {
            Problem::NoModel => self.say("Ce modèle n\'est plus sur cet ordinateur", "This model is no longer on this computer"),
            Problem::Alone => self.say("Aucune demande n\'arrive ici", "No request comes here"),
            Problem::Circle => self.say("La demande tournerait en rond : elle va au modèle du chat", "The request would go in circles: it goes to the model of the chat"),
        }
    }
}

fn icon(here: &FlowBox) -> icons::Icon {
    match here.work {
        Work::Request => icons::CHAT_ROUND_LINE,
        Work::Sort { .. } => icons::ROUTING,
        Work::Model(_) => icons::CPU,
        Work::Chat => icons::CLOUD,
    }
}

fn keys(here: &FlowBox) -> BTreeMap<String, Action> {
    let mut keys = BTreeMap::new();
    for (arrow, x, y) in [("ArrowLeft", -1, 0), ("ArrowRight", 1, 0), ("ArrowUp", 0, -1), ("ArrowDown", 0, 1)] {
        for (start, steps) in [("", 1), ("Shift+", 5)] {
            let step = GRID as i32 * steps;
            keys.insert(format!("{start}{arrow}"), Action::Nudge(here.id.clone(), x * step, y * step));
        }
    }
    for key in ["Enter", " "] {
        keys.insert(key.into(), Action::Select(here.id.clone()));
    }
    for key in ["Delete", "Backspace"] {
        keys.insert(key.into(), Action::Remove(here.id.clone()));
    }
    keys
}
