// A large RLM chat at rest, with the real engine: the app compacts it by itself after two minutes, and it goes on. Only the
// model is played. Run by `.github/workflows/app.yml`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { openApp } from "./app.mjs";
import { startModel } from "./model.mjs";

const REST_MS = 120_000;
/** Longer than what the engine keeps word for word. */
const LONG = "Le projet avance bien, voici encore un détail. ".repeat(2500);

const model = startModel(4010, [
  { when: "Raconte le début", steps: [{ text: `${LONG} Fin du début.` }] },
  { when: "Raconte la suite", steps: [{ text: `${LONG} Fin de la suite.` }] },
  { when: "Où en es-tu", steps: [{ text: "Tout est prêt.", context: 320_000 }] },
  { when: "On continue", steps: [{ text: "Je continue." }] },
]);

const project = path.join(os.homedir(), "projet");
const git = (...args) => execFileSync("git", ["-C", project, "-c", "user.name=Essai", "-c", "user.email=essai@example.org", ...args]);
fs.mkdirSync(project, { recursive: true });
git("init", "-q");
fs.writeFileSync(path.join(project, "lisezmoi.txt"), "Un projet.\n");
git("add", ".");
git("commit", "-qm", "début");

const data = path.join(os.homedir(), ".local/share/claakecode");
const agent = path.join(data, "prime/agent");
fs.mkdirSync(agent, { recursive: true });
fs.writeFileSync(path.join(data, "anthropic-auth.json"), JSON.stringify({
  provider: "anthropic", authMode: "oauth", tokens: { accessToken: "test", refreshToken: "test", expiresAtMs: Date.parse("2100-01-01") },
}));
const known = JSON.parse(fs.readFileSync(new URL("../../models.json", import.meta.url), "utf8"));
fs.writeFileSync(path.join(agent, "models.json"), JSON.stringify({ providers: { anthropic: {
  api: "anthropic-messages", baseUrl: "http://127.0.0.1:4010",
  models: [...new Set(claudeModels(known))].map((id) => ({ id, name: id, input: ["text"], contextWindow: 1_000_000, maxTokens: 32_000 })),
} } }));

function claudeModels(value) {
  if (Array.isArray(value)) return value.flatMap(claudeModels);
  if (typeof value === "string") return /^claude-/.test(value) ? [value] : [];
  return value && typeof value === "object" ? Object.entries(value).flatMap(([key, item]) => [...claudeModels(key), ...claudeModels(item)]) : [];
}

const app = await openApp(path.resolve("target/debug/claakecode"), "shots");
try {
  await app.startWith({ "claake.mode": "code", "claakecode.lastWorkspace": project });
  await app.until("the tabs of the chat", () => app.count('.chat-surface-tab[data-surface="rlm"]'), 60_000);
  await app.tap('//*[contains(@class, "chat-surface-tab")][@data-surface="rlm"]');
  await app.tap('//button[contains(@class, "rlm-empty__cta")]');
  await app.until("a new RLM chat", async () => !(await app.count(".rlm-empty__cta")), 60_000);
  for (const [question, answer] of [["Raconte le début", "Fin du début."], ["Raconte la suite", "Fin de la suite."], ["Où en es-tu ?", "Tout est prêt."]]) {
    await app.say(question);
    await app.sees(answer, 240_000);
  }
  const answered = Date.now();
  await app.shot("rlm-1-answered");
  await app.until("the compaction at rest", () => app.count(".compaction-marker"), REST_MS + 120_000);
  assert.ok(Date.now() - answered > REST_MS - 5_000, "not before two minutes");
  await app.shot("rlm-2-compacted");

  const before = Math.max(...model.sizes);
  await app.say("On continue");
  await app.sees("Je continue.", 120_000);
  assert.ok(model.sizes.at(-1) < before * 0.8, `the engine goes on from the summary: ${model.sizes}`);
  assert.equal(await app.count(".compaction-marker"), 1);
  await app.shot("rlm-3-goes-on");
  console.log("ok");
} finally {
  console.log(model.log.join("\n"), "\n", model.sizes);
  await app.close();
  model.stop();
}
