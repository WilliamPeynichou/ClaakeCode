// A new user of Taff, from the first launch to a document back at its earlier version, in the real app. Only the model is
// played. Run by `.github/workflows/app.yml`; the files it makes are read from the disk.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { openApp, wait } from "./app.mjs";
import { startModel } from "./model.mjs";

const TEMPLATE = "Documents/Modèle de courrier.docx";
const LETTER = "Creations/Courrier Awa Diallo.docx";
const DEADLINE = "avant le 15 janvier 2027";
const fields = {
  "[NOM]": "Mme Awa Diallo", "[ADRESSE]": "8 rue du Port, 44000 Nantes", "[DATE]": "23 décembre 2026", "[OBJET]": "pièce manquante",
  "[CIVILITÉ]": "Madame", "[MESSAGE]": "Il manque un justificatif de domicile à votre dossier.",
};
const chart = [
  "import collections, sys, openpyxl, matplotlib.pyplot as plot",
  "rows = openpyxl.load_workbook('Documents/Inscriptions.xlsx').active.iter_rows(min_row=2, values_only=True)",
  "count = collections.Counter(row[2] for row in rows)",
  "plot.bar(list(count), list(count.values()))",
  "plot.savefig('Creations/inscriptions.png')",
  "print(sys.executable)",
].join("; ");

const model = startModel(4010, [
  { when: "Remplis le modèle de courrier", steps: [
    { tool: "read_document", input: { path: TEMPLATE } },
    { tool: "edit_document", input: { path: TEMPLATE, save_as: path.basename(LETTER), changes: Object.entries(fields).map(([find, by]) => ({ type: "replace", find, by })) } },
    { text: "Le courrier est prêt." },
  ] },
  { when: "Ajoute un délai", steps: [
    { tool: "edit_document", input: { path: LETTER, changes: [{ type: "insert", after: "Il manque un justificatif", texts: [`Merci de l'envoyer ${DEADLINE}.`] }] } },
    { text: "Le délai est ajouté." },
  ] },
  { when: "Fais un diaporama", steps: [
    { tool: "create_document", input: { path: "Inscriptions.pptx", title: "Les inscriptions", slides: [{ title: "À retenir", blocks: [{ type: "bullets", items: ["Deux lignes en double"] }], notes: "Aller vite." }] } },
    { text: "Le diaporama est prêt." },
  ] },
  { when: "Fais un graphique", steps: [{ tool: "bash", input: { command: `python3 -c "${chart}"` } }, { text: "Le graphique est prêt." }] },
  { when: "Remets la version", steps: [{ tool: "restore_document", input: { path: LETTER, version: 1 } }, { text: "La version est remise." }] },
]);

// Someone who is signed in already.
const data = path.join(os.homedir(), ".local/share/claakecode");
fs.mkdirSync(data, { recursive: true });
fs.writeFileSync(path.join(data, "anthropic-auth.json"), JSON.stringify({
  provider: "anthropic", authMode: "oauth", tokens: { accessToken: "test", refreshToken: "test", expiresAtMs: Date.parse("2100-01-01") },
}));

const projects = path.join(os.homedir(), "Claake Taff/Projets");
const file = (name) => path.join(projects, fs.readdirSync(projects)[0], name);
const words = (name) => execFileSync("unzip", ["-p", file(name), "word/document.xml"], { encoding: "utf8" }).replace(/<[^>]+>/g, "");
const button = (label) => `//button[contains(normalize-space(.), "${label}")]`;
const tab = (label) => `//*[@role="tab"][contains(., "${label}")]`;

const app = await openApp(path.resolve("target/debug/claakecode"), "shots");
try {
  await app.sees("Que faire avec Claake ?", 60_000);
  await app.shot("1-choice");
  await app.tap(button("Travailler sur mes documents"));
  await app.sees("Ton premier résultat");
  await app.tap(button("Je gère un secrétariat"));
  await app.shot("2-examples");
  await app.tap(button("Remplir un courrier"));
  await app.until("the request, already written", async () => (await app.written()).includes("Mme Awa Diallo"));

  const template = words(TEMPLATE);
  await app.say();
  await app.sees("Le courrier est prêt.", 90_000);
  assert.ok(words(LETTER).includes("Mme Awa Diallo") && !words(LETTER).includes("["), "the letter is filled");
  assert.equal(words(TEMPLATE), template, "the template did not change");
  await app.say("Ajoute un délai de réponse");
  await app.sees("Le délai est ajouté.", 60_000);
  assert.ok(words(LETTER).includes(DEADLINE));
  await app.say("Fais un diaporama des inscriptions");
  await app.sees("Le diaporama est prêt.", 60_000);
  assert.ok(fs.existsSync(file("Creations/Inscriptions.pptx")));

  // With the Python of the app. The command is isolated: it must not ask for an agreement.
  await app.say("Fais un graphique des inscriptions");
  await app.sees("Le graphique est prêt.", 240_000);
  assert.ok(fs.existsSync(file("Creations/inscriptions.png")));
  assert.match(model.log.join("\n"), /claakecode\/python\/python-[^/]+\/bin\/python3/);
  await app.shot("3-conversation");

  await app.tap(tab("Créations"));
  await wait(1000);
  await app.tap(`//*[@aria-label="Versions : ${path.basename(LETTER)}"]`);
  await app.tap(button("Revenir à celle-ci"));
  await app.sees("C'est fait");
  await app.shot("4-versions");
  assert.ok(!words(LETTER).includes(DEADLINE) && words(LETTER).includes("Mme Awa Diallo"), "the letter is back before the deadline");
  await app.tap(`//dialog${button("Fermer")}`);
  await app.tap(tab("Conversations"));
  await app.say("Remets la version d'avant du courrier");
  await app.sees("La version est remise.", 60_000);
  assert.ok(words(LETTER).includes(DEADLINE), "Claaky can go back too");

  await app.tap('//*[contains(@class, "app-mode")]//button[contains(., "Recherche")]');
  await wait(2000);
  await app.say("Que dit la recherche sur la lecture ?");
  await app.sees("Compris.", 60_000);
  await app.shot("5-research");
  // A tool can exist and never reach the model.
  const expected = ["read_document", "create_document", "edit_document", "restore_document", "plan_request", "search_papers", "read_paper"];
  assert.deepEqual(expected.filter((name) => !model.offered.has(name)), []);
  console.log("ok");
} finally {
  console.log(model.log.join("\n"));
  await app.close();
  model.stop();
}
