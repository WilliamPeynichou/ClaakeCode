// A model that runs on this computer, in the real app and without any account. Nothing is played: Ollama and the model are
// real, and the app downloads the model itself. Run by `.github/workflows/app.yml`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { openApp, wait } from "./app.mjs";

/** Small, and still able to use tools and to hold the long conversation of an RLM chat. */
const MODEL = "llama3.2:1b";

const project = path.join(os.homedir(), "projet");
const git = (...args) => execFileSync("git", ["-C", project, "-c", "user.name=Essai", "-c", "user.email=essai@example.org", ...args]);
fs.mkdirSync(project, { recursive: true });
git("init", "-q");
fs.writeFileSync(path.join(project, "lisezmoi.txt"), "Un projet.\n");
git("add", ".");
git("commit", "-qm", "début");

const button = (label) => `//button[contains(normalize-space(.), "${label}")]`;
/** The models that Ollama has in memory, with the length of conversation it opened. */
const loaded = async () => (await (await fetch("http://127.0.0.1:11434/api/ps")).json()).models.map((model) => [model.name, model.context_length]);

const app = await openApp(path.resolve("target/debug/claakecode"), "shots");
try {
  await app.startWith({ "claake.mode": "code", "claakecode.lastWorkspace": project });
  await app.until("the app", () => app.count('[title="Réglages"]'), 60_000);
  await app.tap('//*[@title="Réglages"]');
  await app.tap(`//*[contains(@class, "settings-pane__nav-item")][contains(., "IA locale")]`);
  await app.sees("Ollama est arrêté");
  await app.tap(button("Ouvrir Ollama"));
  await app.sees("en marche", 60_000);

  await app.enter(".local-ai__add input", MODEL);
  await app.sees(`Téléchargement de ${MODEL}`);
  await app.shot("local-1-download");
  await app.sees("Retirer de Claake", 900_000);
  await app.tap(button("Tester"));
  await app.sees("Retester", 300_000);
  await app.shot("local-2-tested");
  console.log((await app.text()).split("\n").filter((line) => /Go|attente|tokens|Rapide|Lent|lent/.test(line)).join("\n"));

  // So small a model may lose its way in the tools: the beginning of its answer is enough.
  const answers = () => app.count('.chat-col .md, .chat-col [class*="tool-card"]');
  await app.say("Say hello in one word.");
  await app.until("an answer of the chat", answers, 900_000);
  await app.shot("local-3-chat");
  assert.deepEqual(await loaded(), [[`claake/${MODEL}`, 131_072]]);
  // Ollama answers one conversation at a time.
  if ((await app.text()).includes("Arrêter")) await app.tap(button("Arrêter")).catch(() => {});

  // The engine calls Ollama by itself.
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="rlm"]');
  await app.tap('//button[contains(@class, "rlm-empty__cta")]');
  await app.until("a new RLM chat", async () => !(await app.count(".rlm-empty__cta")), 60_000);
  await app.say("Say hello in one word.");
  await app.until("an answer of the RLM chat", answers, 900_000);
  await app.shot("local-4-rlm");
  assert.deepEqual(await loaded(), [[`claake/${MODEL}`, 131_072]]);

  execFileSync("pkill", ["-x", "ollama"]);
  await wait(2000);
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="chat"]');
  await app.say("And now?");
  await app.sees("qui fait tourner ce modèle, est arrêté", 30_000);
  await app.shot("local-5-stopped");
  await app.tap(button("Ouvrir Ollama"));
  await app.sees("Ollama est ouvert", 60_000);
  console.log("ok");
} finally {
  await app.close();
}
