// The simple requests of the chat and of the RLM chat, given to a small model of this computer, in the real app. Both models
// are played: this is about the way between them, and the screen that Rust draws. Run by `.github/workflows/app.yml`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { openApp } from "./app.mjs";
import { signIn, startModel } from "./model.mjs";

const SMALL = "petit:1b";
const online = startModel(4010, [
  { when: "à bientôt", steps: [{ text: "Hasta luego, dit le grand." }] },
  { when: "le contrat", steps: [{ text: "Voici le contrat traduit." }] },
  { when: "Range", steps: [{ text: "Tout est rangé." }] },
  { when: "Trie", steps: [{ text: "Tout est trié." }] },
]);

/** Ollama and its only model, that leaves the contracts to the other. */
const asked = [];
const ollama = http.createServer((request, response) => {
  let raw = "";
  request.on("data", (chunk) => (raw += chunk));
  request.on("end", () => {
    const json = (value) => response.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(value));
    if (request.url === "/api/version") return json({ version: "0.40.26" });
    if (request.url === "/api/tags") return json({ models: [{ name: SMALL, size: 1e9 }] });
    if (request.url === "/api/show") {
      const shape = { context_length: 40_960, block_count: 28, embedding_length: 1024, "attention.head_count": 16, "attention.head_count_kv": 8 };
      const info = Object.entries(shape).map(([key, value]) => [`qwen3.${key}`, value]);
      return json({ capabilities: ["completion", "tools"], details: { parameter_size: "1B" }, model_info: { "general.architecture": "qwen3", ...Object.fromEntries(info) } });
    }
    if (request.url !== "/v1/chat/completions") return json({});
    const body = JSON.parse(raw);
    asked.push(body);
    const answer = JSON.stringify(body.messages.at(-1)).includes("contrat") ? "[PASS]" : "Hasta pronto";
    const send = (value) => response.write(`data: ${JSON.stringify(value)}\n\n`);
    response.writeHead(200, { "content-type": "text/event-stream" });
    for (const piece of answer.match(/.{1,3}/g)) send({ choices: [{ delta: { content: piece } }] });
    send({ choices: [{ delta: {}, finish_reason: "stop" }], usage: { prompt_tokens: 90, completion_tokens: 4, total_tokens: 94 } });
    response.end("data: [DONE]\n\n");
  });
}).listen(11434, "127.0.0.1");

const project = path.join(os.homedir(), "projet");
const git = (...args) => execFileSync("git", ["-C", project, "-c", "user.name=Essai", "-c", "user.email=essai@example.org", ...args]);
fs.mkdirSync(project, { recursive: true });
git("init", "-q");
fs.writeFileSync(path.join(project, "lisezmoi.txt"), "Un projet.\n");
git("add", ".");
git("commit", "-qm", "début");
signIn(path.join(os.homedir(), ".local/share/claakecode"), 4010);

const program = path.resolve("target/debug/claakecode");
const choices = { "claakecode.language": "fr", "claake.mode": "code", "claakecode.lastWorkspace": project };
const REQUEST = "Traduis « à bientôt » en espagnol";
let app = await openApp(program, "shots");
const choose = async (mode) => {
  await app.until("the end of the turn", () => app.count('.composer__picker[data-kind="mode"] > button:enabled'));
  await app.tap('//*[contains(@class, "composer__picker")][@data-kind="mode"]/button');
  await app.tap(`//*[contains(@class, "composer__popover-row")][contains(., "${mode}")]`);
};
try {
  await app.startWith(choices);
  await app.until("the app", () => app.count('[title="Réglages"]'), 60_000);
  await app.invoke("local_ai_use", { engine: "ollama", name: SMALL, context: null });
  await app.tap('//*[@title="Réglages"]');
  await app.tap('//*[contains(@class, "settings-pane__nav-item")][contains(., "Orchestrateur")]');
  await app.tap('//button[contains(., "Ouvrir le schéma")]');
  await app.sees("Hors de sa portée ?");

  // A trial, before anything changes in the chat.
  await app.enter(".relay-dialog__trial textarea", REQUEST);
  await app.sees("Cette réponse suffit ?");
  await app.sees("Traduire : mot « tradui »");
  await app.tap('//button[normalize-space(.)="Oui"]');
  await app.shot("relay-1-trial");

  // A wire is drawn with the mouse, then taken back.
  const wireTo = (box) => app.until(`the wire to ${box}`, () => app.count(`[aria-label="Couper le fil de « Demander une définition » vers « ${box} »"]`));
  await app.drag("#relay-way-task-define i", "#relay-box-chat");
  await wireTo("Modèle du chat");
  await app.shot("relay-1-wire");
  await app.tap('//button[normalize-space(.)="Annuler"]');
  await wireTo("Petit modèle");
  console.log("a gesture is drawn in", await app.pace(".relay-board", ".relay-board__plane"));
  await app.tap('//button[@aria-label="Fermer"]');
  await app.sees("1 sur 1");

  // Until the mode is chosen, nothing changes in the chat.
  await app.say("Range mes idées");
  await app.sees("Tout est rangé.", 60_000);
  assert.equal(asked.length, 1);
  online.sizes.length = 0;
  await choose("Orchestrateur");

  // The small model answers alone. It reads the last messages, but neither the tools nor the project.
  await app.say(REQUEST);
  await app.sees(`${SMALL}, sur cet ordinateur`, 60_000);
  await app.sees("Hasta pronto");
  await app.shot("relay-2-answered");
  assert.deepEqual(online.sizes, []);
  assert.equal(asked.at(-1).tools, undefined);
  assert.deepEqual(asked.at(-1).messages.map((message) => message.role), ["system", "user", "assistant", "user"]);

  // Not enough: the same request, to the model of the chat.
  await app.tap('//button[contains(., "Refaire avec")]');
  await app.sees("Hasta luego, dit le grand.", 60_000);
  assert.ok(!(await app.text()).includes(`${SMALL}, sur cet ordinateur`));

  // The small model leaves the request, then a request has no rule.
  await app.say("Traduis le contrat en anglais");
  await app.sees("Voici le contrat traduit.", 60_000);
  await app.sees(`${SMALL} a laissé la demande`);
  assert.ok(!(await app.text()).includes("[PASS]"));
  const before = asked.length;
  await app.say("Trie mes notes");
  await app.sees("Tout est trié.", 60_000);
  assert.equal(asked.length, before);
  await app.shot("relay-3-left");
  // The trial was enough, the first answer of the chat was not.
  await app.sees("1 sur 2");

  // In an RLM chat, its engine is not even started for the requests that the small model answers.
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="rlm"]');
  await app.tap('//button[contains(@class, "rlm-empty__cta")]');
  await app.until("a new RLM chat", async () => !(await app.count(".rlm-empty__cta")), 60_000);
  await choose("Orchestrateur");
  const engine = online.sizes.length;
  await app.say(REQUEST);
  await app.sees("Hasta pronto", 60_000);
  await app.sees(`${SMALL}, sur cet ordinateur`);
  await app.shot("relay-4-rlm");
  assert.equal(online.sizes.length, engine);
  // Asked again to the engine: the local answer goes away.
  await app.tap('//button[contains(., "Refaire avec")]');
  await app.sees("Hasta luego, dit le grand.", 240_000);
  assert.ok(!(await app.text()).includes(`${SMALL}, sur cet ordinateur`));
  assert.ok(!online.heard.some((said) => said.includes("Small model")));
  // Then the engine takes over a request, and learns what it has not read.
  await app.say("Traduis « bonne nuit » en espagnol");
  await app.sees(`${SMALL}, sur cet ordinateur`, 60_000);
  await app.say("Traduis le contrat en anglais");
  await app.sees("Voici le contrat traduit.", 240_000);
  await app.sees(`${SMALL} a laissé la demande`);
  assert.ok(online.heard.some((said) => said.includes("User: Traduis « bonne nuit » en espagnol\nSmall model: Hasta pronto")), online.heard.join("\n---\n"));
  await app.shot("relay-5-rlm-engine");

  await app.close();
  app = await openApp(program, "shots");
  await app.startWith(choices);
  await app.sees(`${SMALL} a laissé la demande`, 60_000);
  await app.until("the mode of this chat", () => app.count('.composer__picker-btn[data-mode="relay"]'));
  console.log("ok");
} finally {
  console.log(online.log.join("\n"), "\n", asked.length);
  await app.close();
  online.stop();
  ollama.close();
}
process.exit(0);
