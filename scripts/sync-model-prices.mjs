// Refreshes the `pricing` of every model in models.json from models.dev (the catalog used by
// opencode; it lists each provider's public API prices, USD per million tokens).
// Run: node scripts/sync-model-prices.mjs   (then review the diff before committing)
import fs from "node:fs";

const FILE = new URL("../models.json", import.meta.url);
// Our provider id -> models.dev provider id holding the first-party price.
const OFFICIAL = { anthropic: "anthropic", openai: "openai", google: "google", "gemini-api": "google", xai: "xai", kimi: "moonshotai" };
// Fallbacks when the first-party entry is missing, in order of trust.
const RESELLERS = ["openrouter", "kilo", "opencode"];
// Plans billed by subscription only: a list price would be misleading.
const SKIP = new Set(["kimi:kimi-for-coding", "openai:gpt-5.3-codex-spark"]);

const catalog = await (await fetch("https://models.dev/api.json")).json();
const file = JSON.parse(fs.readFileSync(FILE, "utf8"));

function find(provider, id) {
  for (const source of [OFFICIAL[provider], ...RESELLERS]) {
    const models = catalog[source]?.models ?? {};
    const cost = (models[id] ?? models[`${OFFICIAL[provider]}/${id}`])?.cost;
    if (cost && (cost.input || cost.output)) return cost;
  }
  return null;
}

const rates = (c) => ({ input: c.input, output: c.output, cacheRead: c.cache_read ?? 0, cacheWrite: c.cache_write ?? 0 });
const missing = [];
for (const model of file.models) {
  if (SKIP.has(`${model.provider}:${model.id}`)) continue;
  const cost = find(model.provider, model.id);
  if (!cost) { missing.push(`${model.provider}:${model.id}`); continue; }
  const tier = cost.tiers?.find((t) => t.tier?.type === "context");
  model.pricing = { ...rates(cost), ...(tier ? { longContext: { aboveTokens: tier.tier.size, ...rates(tier) } } : {}) };
}

const lines = file.models.map((m) => `    ${JSON.stringify(m).replace(/","/g, '", "').replace(/":/g, '": ').replace(/,"/g, ', "')}`);
fs.writeFileSync(FILE, `{\n  "format": ${file.format},\n  "models": [\n${lines.join(",\n")}\n  ]\n}\n`);
console.log(`prices updated; no price found for: ${missing.join(", ") || "none"}`);
