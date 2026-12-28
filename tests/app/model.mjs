// A service with the interface of the Anthropic API, that plays answers written in advance.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const partsOf = (message) => (Array.isArray(message.content) ? message.content : [{ type: "text", text: message.content }]);
const usage = { input_tokens: 1200, cache_creation_input_tokens: 0, cache_read_input_tokens: 0, output_tokens: 40 };

/**
 * `plans`: `{ when, steps }`. The steps answer the last message of the user that contains `when`, one after the other. A step
 * is `{ tool, input }` or `{ text }`; `context` is the size of the conversation that the service then declares, in tokens.
 * `offered` collects the names of the tools that the app gives to the model. For the requests that have some: `sizes`, their
 * length, and `heard`, their last message.
 */
export function startModel(port, plans) {
  const offered = new Set();
  const sizes = [];
  const heard = [];
  const log = [];

  const answerTo = (body) => {
    const tools = (body.tools ?? []).map((tool) => tool.name);
    tools.forEach((name) => offered.add(name));
    // A title or a summary: any text will do.
    if (tools.length === 0) return { text: "Courrier" };

    const last = JSON.stringify(body.messages.at(-1).content);
    const session = /process still running: bash session (\d+)/.exec(last)?.[1];
    if (session) return { tool: "bash_input", input: { session_id: Number(session), yield_time_ms: 20_000 } };

    const asks = (message, plan) => message.role === "user" && partsOf(message).some((part) => part.type === "text" && part.text.includes(plan.when));
    const at = body.messages.findLastIndex((message) => plans.some((plan) => asks(message, plan)));
    const plan = plans.find((candidate) => at >= 0 && asks(body.messages[at], candidate));
    if (!plan) return { text: "Compris." };
    const done = body.messages.slice(at).filter((message) => message.role === "assistant" && partsOf(message).some((part) => part.type === "tool_use" && part.name !== "bash_input"));
    return plan.steps[Math.min(done.length, plan.steps.length - 1)];
  };

  const server = http.createServer((request, response) => {
    let raw = "";
    request.on("data", (chunk) => (raw += chunk));
    request.on("end", () => {
      const json = (status, value) => response.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(value));
      if (request.method !== "POST" || !request.url.startsWith("/v1/messages")) return json(404, {});
      if (request.url.includes("count_tokens")) return json(200, { input_tokens: usage.input_tokens });

      const body = JSON.parse(raw);
      for (const part of partsOf(body.messages.at(-1))) {
        if (part.type === "tool_result") log.push(`   result${part.is_error ? " (error)" : ""}: ${JSON.stringify(part.content).slice(0, 400)}`);
      }
      if (body.tools?.length) {
        sizes.push(raw.length);
        heard.push(partsOf(body.messages.at(-1)).map((part) => part.text ?? "").join("\n"));
      }
      const answer = answerTo(body);
      log.push(`${body.model}, ${body.tools?.length ?? 0} tools -> ${answer.tool ?? "text"}`);
      const block = answer.tool
        ? { type: "tool_use", id: `toolu_${Date.now()}`, name: answer.tool, input: answer.input }
        : { type: "text", text: answer.text };
      const stop_reason = answer.tool ? "tool_use" : "end_turn";
      const message = { id: "msg", type: "message", role: "assistant", model: body.model, usage: { ...usage, input_tokens: answer.context ?? usage.input_tokens } };
      if (!body.stream) return json(200, { ...message, content: [block], stop_reason });

      response.writeHead(200, { "content-type": "text/event-stream" });
      const send = (type, data = {}) => response.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`);
      send("message_start", { message: { ...message, content: [] } });
      send("content_block_start", { index: 0, content_block: answer.tool ? { ...block, input: {} } : { type: "text", text: "" } });
      send("content_block_delta", {
        index: 0,
        delta: answer.tool ? { type: "input_json_delta", partial_json: JSON.stringify(answer.input) } : { type: "text_delta", text: answer.text },
      });
      send("content_block_stop", { index: 0 });
      // The last event repeats the whole usage, as the real service does: the RLM engine reads it there.
      send("message_delta", { delta: { stop_reason }, usage: message.usage });
      send("message_stop");
      response.end();
    });
  });
  server.listen(port);
  return { offered, sizes, heard, log, stop: () => server.close() };
}

/** Signs in to the played service, in the chat and in the engine of the RLM chat. `data`: the folder of the app. */
export function signIn(data, port) {
  const engine = path.join(data, "prime/agent");
  fs.mkdirSync(engine, { recursive: true });
  fs.writeFileSync(path.join(data, "anthropic-auth.json"), JSON.stringify({
    provider: "anthropic", authMode: "oauth", tokens: { accessToken: "test", refreshToken: "test", expiresAtMs: Date.parse("2100-01-01") },
  }));
  const known = JSON.parse(fs.readFileSync(new URL("../../models.json", import.meta.url), "utf8"));
  fs.writeFileSync(path.join(engine, "models.json"), JSON.stringify({ providers: { anthropic: {
    api: "anthropic-messages", baseUrl: `http://127.0.0.1:${port}`,
    models: [...new Set(claudeModels(known))].map((id) => ({ id, name: id, input: ["text"], contextWindow: 1_000_000, maxTokens: 32_000 })),
  } } }));
}

function claudeModels(value) {
  if (Array.isArray(value)) return value.flatMap(claudeModels);
  if (typeof value === "string") return /^claude-/.test(value) ? [value] : [];
  return value && typeof value === "object" ? Object.entries(value).flatMap(([key, item]) => [...claudeModels(key), ...claudeModels(item)]) : [];
}
