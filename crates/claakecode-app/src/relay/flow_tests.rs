use super::*;

fn small(name: &str) -> ModelRef {
    ModelRef::new("local", name)
}

/// The boxes that sort the request, with why, then the model of this computer that receives it.
fn way(flow: &Flow, text: &str) -> (Vec<Why>, Option<String>) {
    let mut walk = flow.walk(None, text);
    let model = walk.next_model().map(|(here, _)| here.id.clone());
    (walk.sorted.into_iter().map(|sorted| sorted.why).collect(), model)
}

fn words(words: &[&str]) -> Test {
    Test::Words { words: words.iter().map(|word| word.to_string()).collect() }
}

/// request → sort → one model per case; the rest goes to the chat.
fn flow(cases: Vec<(&str, Test, Option<usize>)>) -> Flow {
    let place = |id: &str, work| FlowBox { id: id.into(), name: id.into(), x: 0, y: 0, work };
    let wire = |from: &str, case: Option<&str>, to: &str| Wire { way: WayOut::new(from, case), to: to.into() };
    let model = |name: &str| Work::Model(Harness { model: small(name), instructions: String::new(), earlier: 0, patience_seconds: 5 });
    let mut boxes = vec![place("request", Work::Request), place("chat", Work::Chat)];
    let mut wires = vec![wire("request", None, "sort"), wire("sort", None, "chat")];
    for (id, ..) in &cases {
        boxes.push(place(&format!("{id} model"), model(id)));
        wires.push(wire("sort", Some(id), &format!("{id} model")));
    }
    let cases = cases.into_iter().map(|(id, test, max_words)| Case { id: id.into(), name: id.to_uppercase(), test, max_words }).collect();
    boxes.push(place("sort", Work::Sort { cases }));
    Flow { boxes, wires }
}

#[test]
fn a_sort_takes_the_first_case_that_fits() {
    let flow = flow(vec![
        ("file", Test::File, None),
        ("translate", words(&["tradui", "translate"]), Some(12)),
        ("correct", words(&["corrige l'orthographe"]), Some(40)),
        ("short", Test::Any, Some(6)),
    ]);
    let word = |word: &str| Why::Word { word: word.into() };
    let file = |name: &str| Why::File { name: name.into() };
    for (request, why, model) in [
        ("Traduis « bonjour » en anglais", word("tradui"), "translate"),
        ("Peux-tu TRADUIRE ceci en espagnol : à bientôt ?", word("tradui"), "translate"),
        ("Corrige l’orthographe : « je sui la »", word("corrige l'orthographe"), "correct"),
        ("Quelle heure est-il à Tokyo ?", Why::Any, "short"),
        ("Traduis README.md en anglais", file("README.md"), "file"),
        ("Résume https://claake.com/blog", file("https://claake.com/blog"), "file"),
        ("Que fait src/lib/relay ?", file("src/lib/relay"), "file"),
    ] {
        assert_eq!(way(&flow, request), (vec![why], Some(format!("{model} model"))), "{request}");
    }
    for request in ["Et/ou", "Le 12/09/2026.", "Pi vaut 3.14", "jean@exemple.fr", "Les fruits, e.g. une pomme"] {
        assert_eq!(way(&flow, request).0, [Why::Any], "{request}");
    }
    for (request, case, words) in [
        ("Le produit intraduisible se vend bien mieux que tous les autres", "SHORT", 11),
        ("Traduis un deux trois quatre cinq six sept huit neuf dix onze douze", "TRANSLATE", 13),
    ] {
        assert_eq!(way(&flow, request), (vec![Why::TooLong { case: case.into(), words }], None), "{request}");
    }
}

#[test]
fn the_text_that_a_request_is_about_does_not_choose_its_way() {
    let flow = flow(vec![("project", words(&["projet"]), None), ("file", Test::File, None), ("translate", words(&["tradui"]), None)]);
    let pasted = format!("Traduis ce texte : {} projet.md", "mot ".repeat(30));
    for (request, model) in [
        ("Traduis « le projet est en retard » en anglais", "translate"),
        ("Traduis \"voir projet.md\" puis “le projet” en anglais", "translate"),
        (&pasted, "translate"),
        ("Traduis le projet « Tilleuls »", "project"),
        ("Traduis projet.md", "project"),
        ("Traduis notes.md", "file"),
        // Never closed: these words count.
        ("Traduis « le projet", "project"),
    ] {
        assert_eq!(way(&flow, request).1, Some(format!("{model} model")), "{request}");
    }
}

#[test]
fn a_model_that_leaves_a_request_gives_it_to_the_next_box() {
    let mut flow = flow(vec![("translate", words(&["tradui"]), None), ("short", Test::Any, Some(6))]);
    flow.connect(WayOut::new("translate model", None), Some("short model"));
    let mut walk = flow.walk(None, "Traduis");
    let first = walk.next_model().unwrap();
    assert_eq!((first.0.id.as_str(), first.1.model.name.as_str(), walk.rule), ("translate model", "translate", "TRANSLATE"));
    assert_eq!(walk.next_model().unwrap().0.id, "short model");
    assert!(walk.next_model().is_none());
    // From a box, as if a wire led to it.
    let mut walk = flow.walk(Some("short model"), "Traduis");
    assert_eq!((walk.next_model().unwrap().0.id.as_str(), walk.rule), ("short model", ""));
}

#[test]
fn a_request_never_turns_in_circles() {
    let mut flow = flow(vec![("translate", words(&["tradui"]), None)]);
    flow.connect(WayOut::new("translate model", None), Some("sort"));
    let mut walk = flow.walk(None, "Traduis");
    assert!(walk.next_model().is_some());
    assert!(walk.next_model().is_none());
    assert_eq!(flow.problems(&[small("translate")]), [("translate model", Problem::Circle), ("sort", Problem::Circle)]);
}

#[test]
fn a_wire_that_is_missing_leads_to_the_model_of_the_chat() {
    let mut flow = flow(vec![("translate", words(&["tradui"]), None)]);
    flow.wires.retain(|wire| wire.way.case.is_none());
    assert_eq!(way(&flow, "Traduis").1, None);
    assert_eq!(flow.problems(&[]), [("translate model", Problem::NoModel), ("translate model", Problem::Alone)]);
    flow.boxes.clear();
    assert_eq!(way(&flow, "Traduis"), (Vec::new(), None));
}

#[test]
fn the_suggested_one_works_in_both_languages() {
    for (french, simple, others) in [
        (true, ["Traduis « à bientôt » en espagnol", "Réécris ce mail", "Résume : la réunion a eu lieu", "C'est quoi une API ?"], ["Traduis ce fichier", "Résume notes/lundi.md", "C'est quoi la dernière version de React ?"]),
        (false, ["Translate this", "Proofread: helo", "Summarize: the meeting took place", "What does ASAP mean?"], ["Translate this file", "Summarize notes/monday.md", "What is the price of gold?"]),
    ] {
        let flow = Flow::suggested(small("tiny"), french);
        assert_eq!(flow.problems(&[small("tiny")]), []);
        for request in simple {
            assert_eq!(way(&flow, request).1.as_deref(), Some("small"), "{request}");
        }
        for request in others {
            assert_eq!(way(&flow, request).1, None, "{request}");
        }
        let kept: Flow = serde_json::from_value(serde_json::to_value(&flow).unwrap()).unwrap();
        assert_eq!(kept, flow);
    }
}

#[test]
fn a_way_out_has_one_wire_that_goes_with_its_case_or_its_box() {
    let mut flow = flow(vec![("file", Test::File, None), ("short", Test::Any, Some(6))]);
    let wires = |flow: &Flow| flow.wires.iter().map(|wire| format!("{} {}", wire.way.case.as_deref().unwrap_or(&wire.way.from), wire.to)).collect::<Vec<_>>();
    flow.connect(WayOut::new("sort", Some("file")), Some("chat"));
    assert_eq!(wires(&flow), ["request sort", "sort chat", "short short model", "file chat"]);
    flow.connect(WayOut::new("request", None), None);
    let Work::Sort { cases } = &mut flow.boxes.last_mut().unwrap().work else { panic!() };
    cases.remove(0);
    flow.boxes.retain(|here| here.id != "short model");
    flow.drop_loose_wires();
    assert_eq!(wires(&flow), ["sort chat"]);
}
