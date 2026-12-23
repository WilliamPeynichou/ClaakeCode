// Every model the Ask chat can use: OpenRouter (the phone's own key) and the subscriptions connected in
// the settings (Claude, ChatGPT, Gemini, Kimi, Mistral, Grok), which the Worker relays with the stored credentials.
// Subscription models come from the desktop catalog (models.json), so both apps offer the same list.
import builtinCatalog from "../../../../models.json";
import { pairedMac, macProvidersChanged } from "../protocol/client";
import { askApi, type ProviderAccount } from "./api";
import { getKey, listModels, streamChat, type ChatMessage, type ContentPart, type OrModel } from "./openrouter";

export type Subscription = "anthropic" | "openai" | "google" | "kimi" | "mistral" | "xai";
export type Source = "openrouter" | Subscription;
export type Model = OrModel & { source: Source; thinking?: string; maxOutput?: number };

/** `keyUrl`: where to create an API key, for providers that also accept one (the account holds either, not both). */
export const SUBSCRIPTIONS: { id: Subscription; label: string; plan: string; signIn: "paste" | "device" | "key"; keyUrl?: string }[] = [
  { id: "anthropic", label: "Claude", plan: "Pro, Max ou clé API", signIn: "paste", keyUrl: "console.anthropic.com/settings/keys" },
  { id: "openai", label: "ChatGPT", plan: "Plus, Pro ou clé API", signIn: "paste", keyUrl: "platform.openai.com/api-keys" },
  { id: "google", label: "Gemini", plan: "Compte Google ou clé API", signIn: "paste", keyUrl: "aistudio.google.com/apikey" },
  { id: "kimi", label: "Kimi", plan: "Kimi Code", signIn: "device" },
  { id: "mistral", label: "Mistral", plan: "Clé API", signIn: "key", keyUrl: "console.mistral.ai/api-keys" },
  { id: "xai", label: "Grok", plan: "Clé API", signIn: "key", keyUrl: "console.x.ai" },
];
export const subscriptionLabel = (id: string) => SUBSCRIPTIONS.find((s) => s.id === id)?.label ?? id;

type CatalogModel = { provider: string; id: string; label: string; contextWindow: number; maxOutput: number; defaultThinking?: string; supportsImages?: boolean; hidden?: boolean };

// --- Model catalog: the build-time models.json first, then the one the desktop also downloads (models.json on main) ---

const CATALOG_URL = "https://raw.githubusercontent.com/WilliamPeynichou/ClaakeCode/main/models.json";
const CATALOG_KEY = "claake.ask.modelCatalog";

const validCatalog = (value: unknown): value is { models: CatalogModel[] } =>
  Boolean(value) && (value as { format?: number }).format === 1 && Array.isArray((value as { models?: unknown }).models);

function cachedCatalog(): { models: CatalogModel[] } {
  try {
    const saved = JSON.parse(localStorage.getItem(CATALOG_KEY) ?? "null");
    if (validCatalog(saved)) return saved;
  } catch {}
  return builtinCatalog as { models: CatalogModel[] };
}

let catalog = cachedCatalog();
let catalogRefreshed = false;

/** Downloads the catalog once per launch (3 s max) and keeps it for next time; any failure keeps the current one. */
async function refreshCatalog(): Promise<void> {
  if (catalogRefreshed) return;
  catalogRefreshed = true;
  try {
    const res = await fetch(CATALOG_URL, { signal: AbortSignal.timeout(3000) });
    const fresh = await res.json();
    if (!res.ok || !validCatalog(fresh)) return;
    const changed = JSON.stringify(fresh) !== JSON.stringify(catalog);
    localStorage.setItem(CATALOG_KEY, JSON.stringify(fresh));
    catalog = fresh;
    if (changed) accountsChanged.dispatchEvent(new Event("change"));
  } catch {}
}

const SUBSCRIPTION_ID = /^(anthropic|openai|google|kimi|mistral|xai):(.+)$/;
/** Subscription models are stored as "provider:model"; OpenRouter ids ("vendor/model") never match. */
export const sourceOf = (id: string | null | undefined): Source => (SUBSCRIPTION_ID.exec(id ?? "")?.[1] as Subscription) ?? "openrouter";

let accounts: Promise<ProviderAccount[]> | null = null;
/** Fires when a subscription is connected or removed, so open chats reload their models. */
export const accountsChanged = new EventTarget();
macProvidersChanged.addEventListener("change", () => accountsChanged.dispatchEvent(new Event("change")));
/** The connected subscriptions, cached until `refreshAccounts`. */
export const connectedAccounts = () => (accounts ??= askApi.providers().catch(() => []));
export function refreshAccounts() {
  accounts = null;
  accountsChanged.dispatchEvent(new Event("change"));
  return connectedAccounts();
}

const titled = (id: string) => id.replace(/-latest$/, "").replace(/(^|-)(\w)/g, (_, dash: string, c: string) => `${dash ? " " : ""}${c.toUpperCase()}`);

function liveModel(provider: Subscription, m: { id: string; context: number; images: boolean }): Model {
  return { id: `${provider}:${m.id}`, name: titled(m.id), free: false, images: m.images, files: false, context: m.context, source: provider };
}

/** OpenRouter's list when a key is set, then each connected subscription's models. */
export async function allModels(): Promise<Model[]> {
  const connected = new Set((await connectedAccounts()).map((a) => a.provider));
  const mac = pairedMac();
  if (mac?.connection.mac) for (const provider of mac.askProviders) connected.add(provider);
  void refreshCatalog();
  // Gemini keys and Grok / Mistral accounts list what the account can use; the catalog only covers sign-in accounts.
  const live = new Map<string, Model[]>();
  for (const provider of ["google", "xai", "mistral"] as const) {
    if (connected.has(provider)) live.set(provider, (await askApi.providerModels(provider).catch(() => [])).map((m) => liveModel(provider, m)));
  }
  const own: Model[] = catalog.models
    .filter((m) => connected.has(m.provider) && !m.hidden && !["xai", "mistral"].includes(m.provider) && !live.get(m.provider)?.length)
    .map((m) => ({
      id: `${m.provider}:${m.id}`,
      name: m.label,
      free: false,
      images: m.supportsImages ?? m.provider !== "kimi",
      files: m.provider !== "kimi",
      context: m.contextWindow,
      source: m.provider as Subscription,
      thinking: m.defaultThinking,
      maxOutput: m.maxOutput,
    }));
  for (const models of live.values()) own.push(...models);
  const openrouter: Model[] = getKey() ? (await listModels().catch(() => [])).map((m) => ({ ...m, source: "openrouter" as const })) : [];
  return [...own, ...openrouter];
}

// --- Request bodies, from the OpenAI-style messages built by context.ts ---

const dataUrl = (url: string) => {
  const match = /^data:([^;]+);base64,(.*)$/s.exec(url);
  return match ? { mediaType: match[1], data: match[2] } : null;
};
const parts = (content: ChatMessage["content"]): ContentPart[] => (typeof content === "string" ? [{ type: "text", text: content }] : content);
const textOf = (content: ChatMessage["content"]) => parts(content).map((p) => (p.type === "text" ? p.text : "")).join("\n");
const unread = (name: string) => ({ type: "text" as const, text: `[Le document ${name} n'a pas pu être lu par ce modèle.]` });

function split(messages: ChatMessage[]) {
  return { system: messages.filter((m) => m.role === "system").map((m) => textOf(m.content)).join("\n\n"), turns: messages.filter((m) => m.role !== "system") };
}

function anthropicBody(model: Model, name: string, messages: ChatMessage[]) {
  const { system, turns } = split(messages);
  return {
    model: name,
    max_tokens: Math.min(model.maxOutput ?? 16_000, 32_000),
    system,
    messages: turns.map((m) => ({
      role: m.role,
      content: parts(m.content).map((p) => {
        if (p.type === "text") return { type: "text", text: p.text };
        const data = dataUrl(p.type === "image_url" ? p.image_url.url : p.file.file_data);
        if (!data) return { type: "text", text: "" };
        return p.type === "image_url"
          ? { type: "image", source: { type: "base64", media_type: data.mediaType, data: data.data } }
          : { type: "document", source: { type: "base64", media_type: "application/pdf", data: data.data } };
      }),
    })),
  };
}

function openaiBody(model: Model, name: string, messages: ChatMessage[]) {
  const { system, turns } = split(messages);
  return {
    model: name,
    instructions: system,
    input: turns.map((m) =>
      m.role === "assistant"
        ? { type: "message", role: "assistant", content: [{ type: "output_text", text: textOf(m.content) }] }
        : {
            type: "message",
            role: "user",
            content: parts(m.content).map((p) =>
              p.type === "text"
                ? { type: "input_text", text: p.text }
                : p.type === "image_url"
                  ? { type: "input_image", image_url: p.image_url.url }
                  : { type: "input_file", filename: p.file.filename, file_data: p.file.file_data },
            ),
          },
    ),
    reasoning: { effort: model.thinking === "low" ? "low" : "medium" },
  };
}

function googleBody(model: Model, name: string, messages: ChatMessage[]) {
  const { system, turns } = split(messages);
  const level = model.thinking === "low" || model.thinking === "medium" ? model.thinking : "high";
  return {
    model: name,
    request: {
      contents: turns.map((m) => ({
        role: m.role === "assistant" ? "model" : "user",
        parts: parts(m.content).map((p) => {
          if (p.type === "text") return { text: p.text };
          const data = dataUrl(p.type === "image_url" ? p.image_url.url : p.file.file_data);
          return data ? { inlineData: { mimeType: data.mediaType, data: data.data } } : { text: "" };
        }),
      })),
      systemInstruction: { role: "user", parts: [{ text: system }] },
      generationConfig: { temperature: 1, topP: 0.95, topK: 64, thinkingConfig: { includeThoughts: false, thinkingLevel: level } },
    },
  };
}

/** Kimi, Mistral and Grok speak the OpenAI chat format; PDFs are not read there. */
function chatBody(model: Model, name: string, messages: ChatMessage[]) {
  return {
    model: name,
    messages: messages.map((m) =>
      typeof m.content === "string"
        ? m
        : { ...m, content: m.content.map((p) => (p.type === "file" ? unread(p.file.filename) : p.type === "image_url" && !model.images ? unread("image") : p)) },
    ),
  };
}

// --- Streaming ---

/** Calls `onData(event, data)` for each server-sent event; stops early when it returns true. */
async function readEvents(res: Response, onData: (event: string, data: string) => boolean | void): Promise<void> {
  const reader = res.body!.pipeThrough(new TextDecoderStream()).getReader();
  let buffer = "";
  let event = "";
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return;
    buffer += value;
    let newline: number;
    while ((newline = buffer.indexOf("\n")) >= 0) {
      const line = buffer.slice(0, newline).replace(/\r$/, "");
      buffer = buffer.slice(newline + 1);
      if (line.startsWith("event:")) event = line.slice(6).trim();
      else if (line.startsWith("data:")) {
        if (onData(event, line.slice(5).trim())) {
          void reader.cancel();
          return;
        }
      } else if (!line) event = "";
    }
  }
}

type Delta = (data: any, event: string) => string | undefined;
const DELTAS: Record<Subscription, Delta> = {
  anthropic: (d) => (d.type === "content_block_delta" && d.delta?.type === "text_delta" ? d.delta.text : undefined),
  openai: (d) => (d.type === "response.output_text.delta" ? d.delta : undefined),
  google: (d) =>
    ((d.response ?? d).candidates?.[0]?.content?.parts as { text?: string; thought?: boolean }[] | undefined)
      ?.filter((p) => !p.thought && p.text)
      .map((p) => p.text)
      .join(""),
  kimi: (d) => d.choices?.[0]?.delta?.content,
  mistral: (d) => d.choices?.[0]?.delta?.content,
  xai: (d) => d.choices?.[0]?.delta?.content,
};

function streamError(source: Subscription, d: any): string | undefined {
  if (source === "anthropic" && d.type === "error") return d.error?.message;
  if (source === "openai" && (d.type === "error" || d.type === "response.failed")) return d.error?.message ?? d.response?.error?.message ?? d.message;
  return d.error ? (typeof d.error === "string" ? d.error : d.error.message) : undefined;
}

/** Streams a completion from the model's source; resolves with the full text. */
export async function streamModel({ model, messages, signal, onDelta }: {
  model: Model;
  messages: ChatMessage[];
  signal: AbortSignal;
  onDelta(text: string): void;
}): Promise<string> {
  if (model.source === "openrouter") {
    const key = getKey();
    if (!key) throw new Error("Connecte OpenRouter dans les réglages pour utiliser ce modèle.");
    return streamChat({ key, model: model.id, messages, signal, onDelta });
  }
  const source = model.source;
  const name = model.id.slice(source.length + 1);
  const body =
    source === "anthropic" ? anthropicBody(model, name, messages)
    : source === "openai" ? openaiBody(model, name, messages)
    : source === "google" ? googleBody(model, name, messages)
    : chatBody(model, name, messages);
  const mac = pairedMac();
  const account = (await connectedAccounts()).find((a) => a.provider === source);
  // API-key accounts keep using the Worker, even when the Mac has a ChatGPT subscription.
  const viaMac = account?.label !== "Clé API" && mac?.connection.mac && mac.askProviders.includes(source);
  const res = viaMac ? await mac.askProvider(source, body, signal) : await fetch(`/v1/providers/${source}/chat`, {
    method: "POST",
    signal,
    credentials: "same-origin",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!res.ok || !res.body) {
    const detail = (await res.json().catch(() => null)) as { error?: { code?: string; message?: string } } | null;
    if (source === "openai" && detail?.error?.code === "provider_blocked") {
      throw new Error("ChatGPT bloque les appels depuis le serveur Claake. Allume ton ordinateur avec Claake Code ouvert, ou utilise une clé API.");
    }
    throw new Error(detail?.error?.message || `${subscriptionLabel(source)} a répondu ${res.status}.`);
  }
  let full = "";
  let failure: string | undefined;
  await readEvents(res, (event, raw) => {
    if (raw === "[DONE]") return true;
    let data: any;
    try {
      data = JSON.parse(raw);
    } catch {
      return;
    }
    failure = streamError(source, data);
    if (failure) return true;
    const delta = DELTAS[source](data, event);
    if (delta) {
      full += delta;
      onDelta(full);
    }
  });
  if (failure) throw new Error(`${subscriptionLabel(source)} : ${failure}`);
  return full;
}
