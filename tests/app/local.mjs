// Models that run on this computer, in the real app and without any account. Nothing is played: the engine of Claake, Ollama
// and the models are real, and the app downloads the models itself. Run by `.github/workflows/app.yml` on Linux and Windows.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { openApp, wait } from "./app.mjs";

/** Small, and still able to use tools and to hold the long conversation of an RLM chat. */
const MODEL = "LiquidAI/LFM3-1.7B-GGUF:Q4_K_M";
const OLLAMA_MODEL = "qwen3:0.6b";

const windows = process.platform === "win32";
const project = path.join(os.homedir(), "projet");
const git = (...args) => execFileSync("git", ["-C", project, "-c", "user.name=Essai", "-c", "user.email=essai@example.org", ...args]);
fs.mkdirSync(project, { recursive: true });
git("init", "-q");
fs.writeFileSync(path.join(project, "lisezmoi.txt"), "Un projet.\n");
git("add", ".");
git("commit", "-qm", "début");

const button = (label) => `//button[contains(normalize-space(.), "${label}")]`;
const end = (name) => (windows ? execFileSync("taskkill", ["/F", "/T", "/IM", `${name}.exe`]) : execFileSync("pkill", ["-x", name]));

const choices = { "claakecode.language": "fr", "claake.mode": "code", "claakecode.lastWorkspace": project };
const program = path.resolve("target/debug", windows ? "claakecode.exe" : "claakecode");
let app = await openApp(program, "shots");
// So small a model may lose its way in the tools: the beginning of its answer is enough. An error is not an answer.
const answers = () => app.count('.chat-col .md, .chat-col [class*="tool-card"]:not([data-error])');
/** Asks something in the open chat, then frees the engine: it answers one conversation at a time. */
const ask = async (words, shot) => {
  const before = await answers();
  const start = Date.now();
  await app.say(words);
  await app.until(`an answer to "${words}"`, async () => (await answers()) > before, 900_000);
  const seconds = Math.round((Date.now() - start) / 1000);
  console.log(`${shot}: ${seconds} s`);
  await app.shot(shot);
  if ((await app.text()).includes("Arrêter")) await app.tap(button("Arrêter")).catch(() => {});
  return seconds;
};
const openLocalAi = async () => {
  await app.until("the app", () => app.count('[title="Réglages"]'), 60_000);
  await app.tap('//*[@title="Réglages"]');
  await app.tap(`//*[contains(@class, "settings-pane__nav-item")][contains(., "IA locale")]`);
};
const bothModels = async () => (await app.text()).split("Retirer de Claake").length === 3;
const add = async (model) => {
  await app.enter(".local-ai__add input", model);
  await app.sees(`Téléchargement de ${model}`);
};
try {
  await app.startWith(choices);
  await openLocalAi();

  // With nothing to install: the engine of Claake.
  await app.sees("Aucun modèle sur cet ordinateur");
  await app.shot("local-1-empty");
  if ((await app.text()).includes("Un autre modèle")) await app.tap(button("Un autre modèle"));
  await add(MODEL);
  await app.sees("Retirer de Claake", 900_000);
  await app.tap(button("Tester"));
  await app.sees("Retester", 300_000);
  await app.shot("local-2-tested");
  console.log((await app.text()).split("\n").filter((line) => /Go|attente|tokens|Rapide|Lent|lent/.test(line)).join("\n"));
  // The boxes of the requests, on a screen that Rust draws.
  await app.tap(`//*[contains(@class, "settings-pane__nav-item")][contains(., "Orchestrateur")]`);
  await app.tap(button("Ouvrir le schéma"));
  await app.sees("Hors de sa portée ?");
  console.log("a gesture is drawn in", await app.pace(".relay-board", ".relay-board__plane"));
  await app.enter(".relay-dialog__trial textarea", "Traduis « bonjour » en anglais");
  await app.until("the end of the trial", async () => /Cette réponse suffit|Laisse la demande/.test(await app.text()), 300_000);
  await app.shot("local-2-boxes");
  await app.tap('//button[@aria-label="Fermer"]');
  await app.tap(`//*[contains(@class, "settings-pane__nav-item")][contains(., "IA locale")]`);
  await ask("Say hello in one word.", "local-3-chat");
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="rlm"]');
  await app.tap('//button[contains(@class, "rlm-empty__cta")]');
  await app.until("a new RLM chat", async () => !(await app.count(".rlm-empty__cta")), 60_000);
  await ask("Say hello in one word.", "local-4-rlm");
  // An engine that has crashed starts again with the next message.
  end("llama-server");
  await wait(1000);
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="chat"]');
  const everything = await ask("Say goodbye in one word.", "local-5-again");
  // Another chat has the same instructions and the same tools: the engine does not read them again.
  await app.tap('//button[@title="Nouvelle conversation"]');
  await app.until("a new chat", async () => (await answers()) === 0, 60_000);
  const little = await ask("Say hi in one word.", "local-5-another-chat");
  assert.ok(little < everything / 2, `${little} s, after ${everything} s`);

  // Then Ollama, which this computer has too.
  await app.tap(button("Ouvrir Ollama"));
  await app.sees("en marche", 60_000);
  await add(OLLAMA_MODEL);
  await app.until("the model of Ollama", bothModels, 600_000);
  await app.tap('//*[contains(@class, "composer__picker")][@data-kind="model"]//button');
  await app.tap(`//*[contains(@class, "composer__popover-row")][contains(., "${OLLAMA_MODEL}")]`);
  await ask("Say thank you in one word.", "local-6-ollama");
  const loaded = (await (await fetch("http://127.0.0.1:11434/api/ps")).json()).models.map((model) => [model.name, model.context_length]);
  assert.deepEqual(loaded, [[`claake/${OLLAMA_MODEL}`, 32_768]]);
  // On Windows, the application takes its program with it.
  end(windows ? "ollama app" : "ollama");
  await wait(2000);
  await app.say("And now?");
  await app.sees("qui fait tourner ce modèle, est arrêté", 60_000);
  await app.until("the end of the turn", async () => !(await app.text()).includes("en cours"));
  await app.shot("local-7-stopped");
  await app.tap(button("Ouvrir Ollama"));
  await app.sees("Ollama est ouvert", 60_000);

  // The next day, everything is still in its place.
  await app.close();
  try {
    end("claakecode");
  } catch {
    // It has ended with its window.
  }
  await wait(3000);
  app = await openApp(program, "shots");
  // The driver of Windows forgets them.
  await app.startWith(choices);
  await openLocalAi();
  await app.until("both models, after a new start", bothModels, 60_000);
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="rlm"]');
  await app.sees("Say hello in one word.");
  await wait(3000);
  await ask("Say hello again in one word.", "local-8-next-day");
  console.log("ok");
} catch (error) {
  console.log(error);
  const data = windows ? path.join(process.env.LOCALAPPDATA, "williampeynichou/claakecode/data") : path.join(os.homedir(), ".local/share/claakecode");
  console.log(fs.readFileSync(path.join(data, "local-ai/engine.log"), "utf8").slice(-6000));
  throw error;
} finally {
  await app.close();
}
