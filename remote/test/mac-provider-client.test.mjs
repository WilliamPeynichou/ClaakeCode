// Exercise the real PWA transport with browser primitives and an encrypted, in-memory Mac.
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import ts from "typescript";

const asModule = (source) => `data:text/javascript;base64,${Buffer.from(source).toString("base64")}`;
const transpile = (file) => ts.transpileModule(fs.readFileSync(new URL(file, import.meta.url), "utf8"), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext },
}).outputText;
const cryptoUrl = asModule(transpile("../app/src/protocol/crypto.ts"));
const clientUrl = asModule(transpile("../app/src/protocol/client.ts").replace('"./crypto"', JSON.stringify(cryptoUrl)));
const wire = await import(cryptoUrl);
const { RemoteClient } = await import(clientUrl);

const session = { pcId: "pc", deviceId: "phone", deviceToken: "test-token", deviceSecret: Buffer.alloc(32, 7).toString("base64") };
const key = await wire.importDeviceKey(session.deviceSecret);
let socket;
let onCommand;
const commands = [];
class Socket {
  static OPEN = 1;
  static CLOSED = 3;
  readyState = 1;
  constructor() { socket = this; }
  send(raw) {
    const frame = JSON.parse(raw);
    if (frame.kind !== "phone_cipher") return;
    void wire.decryptJson(key, frame.envelope).then(async (envelope) => {
      commands.push(envelope);
      if (envelope.command.type === "presence") {
        await reply({ type: "response", request_id: envelope.requestId, ok: true, data: { askProviders: ["openai"] } });
      }
      await onCommand?.(envelope);
    });
  }
  close() { this.readyState = 3; }
}
async function reply(payload) {
  const envelope = await wire.encryptJson(key, payload);
  socket.onmessage({ data: JSON.stringify({ kind: "pc_cipher", envelope }) });
}
async function setup() {
  Object.assign(globalThis, { WebSocket: Socket,
    location: { protocol: "https:", host: "localhost" },
    localStorage: { getItem: () => JSON.stringify(session), setItem() {}, removeItem() {} },
    document: { visibilityState: "visible", addEventListener() {}, removeEventListener() {} },
    window: { setTimeout, clearTimeout, setInterval, clearInterval, addEventListener() {}, removeEventListener() {} },
  });
  let ready;
  const status = new Promise((resolve) => { ready = resolve; });
  const client = new RemoteClient({ connection() {}, payload() {}, revoked() {} });
  const { macProvidersChanged } = await import(clientUrl);
  macProvidersChanged.addEventListener("change", () => { if (client.askProviders.includes("openai")) ready(); }, { once: true });
  await client.start();
  socket.onopen();
  socket.onmessage({ data: JSON.stringify({ kind: "pc_status", reachable: true }) });
  await status;
  return client;
}

test("PWA reads Mac SSE bytes in order, preserves UTF-8, and correlates requests", async () => {
  const client = await setup();
  try {
    onCommand = async ({ requestId, command }) => {
      if (command.type !== "ask_provider_call") return;
      assert.equal(command.provider, "openai");
      const bytes = Buffer.from(`data: ${JSON.stringify({ delta: command.body.text })}\n\n`);
      for (let offset = 0; offset < bytes.length; offset += 3) {
        await reply({ type: "ask_provider_stream", request_id: requestId, chunk: bytes.subarray(offset, offset + 3).toString("base64") });
      }
      await reply({ type: "ask_provider_stream", request_id: requestId, done: true });
    };
    const values = ["Bonjour 🍀 é", "Deuxième réponse 🦊"];
    const responses = await Promise.all(values.map((text) => client.askProvider("openai", { text }, new AbortController().signal)));
    assert.deepEqual(await Promise.all(responses.map((r) => r.text())), values.map((delta) => `data: ${JSON.stringify({ delta })}\n\n`));
  } finally { client.stop(); onCommand = undefined; }
});

test("PWA propagates Mac failures, aborts upstream, and clears stale capabilities", async () => {
  const client = await setup();
  try {
    onCommand = async ({ requestId, command }) => {
      if (command.type === "ask_provider_call") await reply({ type: "ask_provider_stream", request_id: requestId,
        error: { code: "provider_error", message: "Reconnecte ChatGPT sur ton Mac." } });
    };
    const failed = await client.askProvider("openai", {}, new AbortController().signal);
    await assert.rejects(failed.text(), /Reconnecte ChatGPT/);
    let cancelled;
    const cancellation = new Promise((resolve) => { cancelled = resolve; });
    onCommand = async ({ requestId, command }) => {
      if (command.type === "ask_provider_cancel") {
        cancelled(command.request_id);
        await reply({ type: "response", request_id: requestId, ok: true, data: { cancelled: true } });
      }
    };
    const abort = new AbortController();
    const response = await client.askProvider("openai", {}, abort.signal);
    abort.abort();
    await assert.rejects(response.text(), { name: "AbortError" });
    assert.match(await cancellation, /^ask_/);
    const interrupted = await client.askProvider("openai", {}, new AbortController().signal);
    socket.onmessage({ data: JSON.stringify({ kind: "pc_status", reachable: false }) });
    await assert.rejects(interrupted.text(), /connexion avec ton ordinateur a été coupée/);
    // WebSocket frames are deliberately processed in a serial promise queue.
    await client.frameQueue;
    assert.deepEqual(client.askProviders, []);
    await assert.rejects(client.askProvider("openai", {}, new AbortController().signal), /pas disponible/);
  } finally { client.stop(); onCommand = undefined; }
});

const modelSource = transpile("../app/src/ask/models.ts")
  .replace('import builtinCatalog from "../../../../models.json";', 'const builtinCatalog = { models: [] };')
  .replace('"../protocol/client"', JSON.stringify(clientUrl))
  .replace('import { askApi } from "./api";', 'const askApi = { providers: async () => globalThis.testAccounts ?? [] };')
  .replace(/import \{[^;]+\} from "\.\/openrouter";/, 'const getKey = () => null; const listModels = async () => []; const streamChat = () => { throw new Error("unexpected OpenRouter call"); };');

test("Ask selects the Mac subscription, keeps API keys on Worker, and explains a blocked Worker", async () => {
  const client = await setup();
  const realFetch = globalThis.fetch;
  try {
    globalThis.testAccounts = [];
    const models = await import(asModule(modelSource));
    const calls = [];
    globalThis.fetch = async (url) => {
      calls.push(url);
      return new Response(JSON.stringify({ error: { code: "provider_blocked", message: "blocked" } }), { status: 403 });
    };
    onCommand = async ({ requestId, command }) => {
      if (command.type !== "ask_provider_call") return;
      assert.equal(command.body.model, "gpt-6");
      const chunk = Buffer.from(`data: ${JSON.stringify({ type: "response.output_text.delta", delta: "Via ton Mac" })}\n\ndata: [DONE]\n\n`).toString("base64");
      await reply({ type: "ask_provider_stream", request_id: requestId, chunk });
      await reply({ type: "ask_provider_stream", request_id: requestId, done: true });
    };
    const request = { model: { id: "openai:gpt-6", source: "openai" }, messages: [{ role: "user", content: "Bonjour" }], signal: new AbortController().signal, onDelta() {} };
    assert.equal(await models.streamModel(request), "Via ton Mac");
    assert.deepEqual(calls, []);
    globalThis.testAccounts = [{ provider: "openai", label: "Clé API" }];
    await models.refreshAccounts();
    await assert.rejects(models.streamModel(request), /Allume ton ordinateur avec Claake Code ouvert, ou utilise une clé API/);
    assert.deepEqual(calls, ["/v1/providers/openai/chat"]);
    globalThis.testAccounts = [{ provider: "openai", label: null }];
    await models.refreshAccounts();
    socket.onmessage({ data: JSON.stringify({ kind: "pc_status", reachable: false }) });
    await client.frameQueue;
    await assert.rejects(models.streamModel(request), /ChatGPT bloque les appels depuis le serveur Claake/);
    assert.equal(calls.length, 2);
    client.stop();
    assert.deepEqual(client.askProviders, []);
  } finally { client.stop(); onCommand = undefined; globalThis.fetch = realFetch; delete globalThis.testAccounts; }
});
