//! A first project for a newcomer: documents of their trade, and nothing to prepare before the first request. The requests
//! themselves are in `src/taff/start/text.ts`.

use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::spaces::{self, Project, DOCUMENTS_DIR};
use crate::{methods, office};

struct Example {
    name: &'static str,
    goal: &'static str,
    /// Requests of `create_document`.
    documents: Vec<Value>,
}

/// Creates the example of a job (the id of its pack of methods), with the methods of this job.
pub fn create(root: &Path, job: &str, lang: &str, now_ms: u64) -> Result<Project> {
    let example = example(job, lang != "en")?;
    let project = spaces::create(root, example.name, example.goal, now_ms)?;
    for document in example.documents {
        let request: office::CreateRequest = serde_json::from_value(document)?;
        let file = project.path.join(DOCUMENTS_DIR).join(&request.path);
        fs::write(file, office::content(&project.path, &request)?.0)
            .context("unable to write the example")?;
    }
    methods::install_pack(root, job, lang, Some(&project.id), now_ms)?;
    Ok(project)
}

fn paragraphs(texts: &[&str]) -> Vec<Value> {
    texts
        .iter()
        .map(|text| json!({ "type": "paragraph", "text": text }))
        .collect()
}

fn example(job: &str, fr: bool) -> Result<Example> {
    Ok(match (job, fr) {
        ("teaching", true) => Example {
            name: "Exemple : ma classe de 4e",
            goal: "Préparer mes cours d'histoire et suivre les résultats de ma classe de 4e.",
            documents: vec![
                json!({ "path": "Notes du trimestre.xlsx", "sheets": [marks(["Élève", "Contrôle 1", "Exposé", "Contrôle 2", "Devoir maison"])] }),
                json!({ "path": "Texte à étudier.docx", "title": "La prise de la Bastille", "blocks": paragraphs(&[
                    "Au début du mois de juillet 1789, Paris a faim et Paris a peur. Le pain n'a jamais été aussi cher. Des soldats du roi arrivent autour de la ville, et beaucoup pensent qu'ils viennent chasser l'Assemblée nationale.",
                    "Le 12 juillet, on apprend que Louis XVI a renvoyé Necker, un ministre aimé du peuple. Dans les jardins du Palais-Royal, un jeune avocat, Camille Desmoulins, monte sur une table et appelle les Parisiens à prendre les armes.",
                    "Le 14 juillet au matin, la foule trouve des fusils aux Invalides, mais pas de poudre. Il y en a dans la Bastille, une vieille forteresse qui sert de prison. Elle ne garde plus que sept prisonniers, mais elle reste le symbole du pouvoir sans limite du roi.",
                    "Le gouverneur, le marquis de Launay, discute, hésite, puis fait tirer. Après plusieurs heures de combat, il se rend. Une centaine d'assaillants sont morts. Dans les jours qui suivent, la forteresse est démolie pierre par pierre.",
                    "Le roi retire ses troupes et rappelle Necker. Pour la première fois, le peuple de Paris a changé le cours des événements. L'année suivante, le 14 juillet devient une fête : la fête de la Fédération.",
                ]) }),
            ],
        },
        ("teaching", false) => Example {
            name: "Example: my history class",
            goal: "Prepare my history lessons and follow the results of my class.",
            documents: vec![
                json!({ "path": "Marks of the term.xlsx", "sheets": [marks(["Student", "Test 1", "Talk", "Test 2", "Homework"])] }),
                json!({ "path": "Text to study.docx", "title": "The storming of the Bastille", "blocks": paragraphs(&[
                    "At the beginning of July 1789, Paris is hungry and Paris is afraid. Bread has never been so expensive. The king's soldiers gather around the city, and many believe that they come to chase away the National Assembly.",
                    "On 12 July, people learn that Louis XVI has dismissed Necker, a minister they like. In the gardens of the Palais-Royal, a young lawyer, Camille Desmoulins, climbs on a table and calls on Parisians to take up arms.",
                    "On the morning of 14 July, the crowd finds rifles at the Invalides, but no powder. There is some in the Bastille, an old fortress used as a prison. It holds only seven prisoners, but it remains the symbol of the king's unlimited power.",
                    "The governor, the marquis de Launay, talks, hesitates, then opens fire. After several hours of fighting, he surrenders. About a hundred attackers are dead. In the following days, the fortress is pulled down stone by stone.",
                    "The king withdraws his troops and calls Necker back. For the first time, the people of Paris have changed the course of events. A year later, 14 July becomes a celebration.",
                ]) }),
            ],
        },
        ("coaching", true) => Example {
            name: "Exemple : mes clients",
            goal: "Préparer mes séances de coaching, écrire les bilans et suivre mes clients.",
            documents: vec![
                json!({ "path": "Suivi de Camille.docx", "title": "Suivi de Camille", "blocks": [
                    { "type": "paragraph", "text": "Objectif de départ : oser parler en réunion et préparer sa candidature au poste de responsable d'équipe." },
                    { "type": "heading", "text": "Séance 1, 9 septembre" },
                    { "type": "paragraph", "text": "Camille coupe court dès qu'on la contredit. Elle repère trois réunions où elle s'est tue alors qu'elle connaissait la réponse. Exercice : prendre la parole une fois par réunion, dans les cinq premières minutes." },
                    { "type": "heading", "text": "Séance 2, 30 septembre" },
                    { "type": "paragraph", "text": "Exercice fait quatre fois sur six. Sa voix monte quand elle est interrompue. Travail sur la respiration et sur une phrase pour reprendre la parole : « Je termine mon idée. » Elle a parlé du poste à sa cheffe." },
                    { "type": "heading", "text": "Séance 3, 21 octobre" },
                    { "type": "paragraph", "text": "Grosse semaine, peu d'exercices. Doute sur sa légitimité : « Les autres sont là depuis plus longtemps. » Nous avons listé ses cinq réussites de l'année. Entretien pour le poste prévu le 18 novembre." },
                ] }),
                json!({ "path": "Clients et séances.xlsx", "sheets": [{
                    "name": "Clients", "header": ["Client", "Séances prévues", "Séances faites", "Prix de la séance", "Déjà payé", "Dernière séance"],
                    "formats": [null, null, null, "0 €", "0 €", "dd/mm/yyyy"], "rows": clients(),
                }] }),
            ],
        },
        ("coaching", false) => Example {
            name: "Example: my clients",
            goal: "Prepare my coaching sessions, write reviews and follow my clients.",
            documents: vec![
                json!({ "path": "Notes on Camille.docx", "title": "Notes on Camille", "blocks": [
                    { "type": "paragraph", "text": "First goal: dare to speak in meetings, and prepare an application for a team leader position." },
                    { "type": "heading", "text": "Session 1, 9 September" },
                    { "type": "paragraph", "text": "Camille stops as soon as someone disagrees. She finds three meetings where she kept silent although she knew the answer. Exercise: speak once in each meeting, in the first five minutes." },
                    { "type": "heading", "text": "Session 2, 30 September" },
                    { "type": "paragraph", "text": "Exercise done four times out of six. Her voice rises when she is interrupted. We work on breathing and on a sentence to take the floor again: \"Let me finish my idea.\" She has told her manager about the position." },
                    { "type": "heading", "text": "Session 3, 21 October" },
                    { "type": "paragraph", "text": "A heavy week, few exercises. She doubts: \"The others have been here longer.\" We listed her five successes of the year. Interview for the position on 18 November." },
                ] }),
                json!({ "path": "Clients and sessions.xlsx", "sheets": [{
                    "name": "Clients", "header": ["Client", "Planned sessions", "Sessions done", "Price of a session", "Already paid", "Last session"],
                    "formats": [null, null, null, "0 €", "0 €", "dd/mm/yyyy"], "rows": clients(),
                }] }),
            ],
        },
        ("administration", true) => Example {
            name: "Exemple : le secrétariat",
            goal: "Écrire les courriers, tenir les tableaux et préparer les réunions du service.",
            documents: vec![
                json!({ "path": "Modèle de courrier.docx", "blocks": [
                    { "type": "paragraph", "text": [{ "text": "Centre culturel des Tilleuls", "bold": true }, { "text": "\n12 rue des Tilleuls, 44000 Nantes" }] },
                    { "type": "paragraph", "text": "[NOM]\n[ADRESSE]" },
                    { "type": "paragraph", "text": "Nantes, le [DATE]" },
                    { "type": "paragraph", "text": [{ "text": "Objet : ", "bold": true }, { "text": "[OBJET]" }] },
                    { "type": "paragraph", "text": "[CIVILITÉ]," },
                    { "type": "paragraph", "text": "[MESSAGE]" },
                    { "type": "paragraph", "text": "Nous restons à votre disposition pour toute question, et vous prions d'agréer nos salutations distinguées." },
                    { "type": "paragraph", "text": [{ "text": "Le secrétariat", "italic": true }] },
                ] }),
                json!({ "path": "Inscriptions.xlsx", "sheets": [{
                    "name": "Inscriptions", "header": ["Nom", "Adresse", "Activité", "Date d'inscription", "Montant", "Justificatif de domicile"],
                    "formats": [null, null, null, "dd/mm/yyyy", "0 €", null], "rows": registrations(["Théâtre", "Dessin", "Chorale", "Yoga"], ["oui", "non"]),
                }] }),
            ],
        },
        ("administration", false) => Example {
            name: "Example: the office",
            goal: "Write the letters, keep the tables and prepare the meetings of the office.",
            documents: vec![
                json!({ "path": "Letter template.docx", "blocks": [
                    { "type": "paragraph", "text": [{ "text": "Lime Tree Arts Centre", "bold": true }, { "text": "\n12 Lime Tree Street" }] },
                    { "type": "paragraph", "text": "[NAME]\n[ADDRESS]" },
                    { "type": "paragraph", "text": "[DATE]" },
                    { "type": "paragraph", "text": [{ "text": "Subject: ", "bold": true }, { "text": "[SUBJECT]" }] },
                    { "type": "paragraph", "text": "[GREETING]," },
                    { "type": "paragraph", "text": "[MESSAGE]" },
                    { "type": "paragraph", "text": "Please contact us if you have any question. Yours sincerely," },
                    { "type": "paragraph", "text": [{ "text": "The office", "italic": true }] },
                ] }),
                json!({ "path": "Registrations.xlsx", "sheets": [{
                    "name": "Registrations", "header": ["Name", "Address", "Activity", "Registered on", "Amount", "Proof of address"],
                    "formats": [null, null, null, "dd/mm/yyyy", "0 €", null], "rows": registrations(["Theatre", "Drawing", "Choir", "Yoga"], ["yes", "no"]),
                }] }),
            ],
        },
        _ => bail!("there is no example for this job"),
    })
}

fn marks(header: [&str; 5]) -> Value {
    let marks = [
        ("Adam", 14.0, 15.0, 13.5, 16.0),
        ("Chloé", 17.0, 18.0, 16.5, 18.0),
        ("Emma", 11.0, 13.0, 12.0, 14.0),
        ("Hugo", 8.0, 12.0, 7.5, 9.0),
        ("Inès", 15.0, 14.0, 16.0, 17.0),
        ("Jules", 9.5, 11.0, 12.5, 13.0),
        ("Léa", 12.0, 16.0, 11.5, 15.0),
        ("Malik", 13.0, 17.0, 14.0, 12.0),
        ("Nora", 16.0, 15.5, 10.0, 11.0),
        ("Paul", 6.0, 10.0, 9.0, 8.0),
        ("Sofia", 18.0, 17.5, 19.0, 18.5),
        ("Tom", 10.0, 9.0, 11.0, 12.5),
    ];
    let rows: Vec<Value> = marks
        .iter()
        .map(|(name, a, b, c, d)| json!([name, a, b, c, d]))
        .collect();
    json!({ "name": "Notes", "header": header, "rows": rows })
}

fn clients() -> Value {
    json!([
        ["Camille Morel", 6, 3, 80, 240, { "date": "2026-10-21" }],
        ["Driss Benali", 4, 4, 80, 160, { "date": "2026-11-04" }],
        ["Élodie Garnier", 8, 2, 70, 140, { "date": "2026-07-15" }],
        ["Farid Amrani", 5, 5, 80, 400, { "date": "2026-10-28" }],
        ["Julie Caron", 6, 1, 70, 0, { "date": "2026-06-30" }],
        ["Marc Petit", 3, 2, 90, 90, { "date": "2026-11-12" }],
        ["Sarah Cohen", 10, 7, 70, 490, { "date": "2026-11-17" }],
    ])
}

/// Two lines are double, one has no address and one no amount.
fn registrations(activities: [&str; 4], [yes, no]: [&str; 2]) -> Value {
    let [theatre, drawing, choir, yoga] = activities;
    json!([
        ["Awa Diallo", "8 rue du Port", theatre, { "date": "2026-09-03" }, 120, no],
        ["Bruno Lefèvre", "15 avenue Foch", choir, { "date": "2026-09-03" }, 90, yes],
        ["Carla Nunes", null, drawing, { "date": "2026-09-05" }, 110, yes],
        ["David Olivier", "3 place du Marché", yoga, { "date": "2026-09-08" }, 100, yes],
        ["Awa Diallo", "8 rue du Port", theatre, { "date": "2026-09-09" }, 120, no],
        ["Élise Robin", "27 rue des Lilas", yoga, { "date": "2026-09-10" }, null, yes],
        ["François Tran", "6 impasse du Lac", choir, { "date": "2026-09-14" }, 90, no],
        ["Hélène Weber", "41 rue de la Gare", drawing, { "date": "2026-09-15" }, 110, yes],
        ["Bruno Lefevre", "15 av. Foch", choir, { "date": "2026-09-21" }, 90, yes],
        ["Imane Saidi", "9 rue du Moulin", theatre, { "date": "2026-09-22" }, 120, yes],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_opens_with_documents_that_claaky_can_read() {
        let root = tempfile::tempdir().unwrap();
        for lang in ["fr", "en"] {
            for job in ["teaching", "coaching", "administration"] {
                let project = create(root.path(), job, lang, 1).unwrap();
                let mut documents = 0;
                for entry in fs::read_dir(project.path.join(DOCUMENTS_DIR)).unwrap() {
                    let path = format!(
                        "{DOCUMENTS_DIR}/{}",
                        entry.unwrap().file_name().to_string_lossy()
                    );
                    let request = serde_json::from_value(json!({ "path": path })).unwrap();
                    assert!(
                        office::read_document(&project.path, &request)
                            .unwrap()
                            .len()
                            > 200,
                        "{path}"
                    );
                    documents += 1;
                }
                assert_eq!(documents, 2);
                assert!(
                    methods::prompt_section(root.path(), &project.path).is_some(),
                    "{job}"
                );
            }
        }
        assert!(create(root.path(), "astronaut", "fr", 1).is_err());
    }
}
