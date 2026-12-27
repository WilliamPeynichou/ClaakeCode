import assert from "node:assert/strict";
import { test } from "node:test";
import { firstAnswer, gigabytes, localTroubleOf, memoryGigabytes } from "./localAi";
import { applyLocalModels, availableModelsForProviders, fallbackModelEntry, modelRefFromId, thinkingAfter } from "./models";

const measure = (readPerSecond: number, writePerSecond: number) => ({ readPerSecond, writePerSecond, usesTools: true, memoryBytes: 1, onGraphics: 0 });

test("the wait before the first answer follows the measured speed", () => {
  assert.deepEqual(firstAnswer(measure(1_400, 60), "rlm"), { seconds: 15_000 / 1_400, pace: "good" });
  assert.equal(firstAnswer(measure(1_400, 8), "rlm").pace, "slow", "it reads fast but writes slowly");
  assert.equal(firstAnswer(measure(60, 20), "work").pace, "slow");
  assert.equal(firstAnswer(measure(15, 5), "work").pace, "tooSlow");
  assert.deepEqual(firstAnswer(measure(0, 0), "questions"), { seconds: Infinity, pace: "tooSlow" });
});

test("the models of this computer join the list only when their provider is there", () => {
  applyLocalModels([
    { engine: "local", name: "unsloth/Qwen3.5-9B-GGUF:Q4_K_M", label: "Qwen3.5-9B", sizeBytes: 1, supportsTools: true, supportsImages: false, supportsThinking: true, contextWindow: 32_768 },
    { engine: "ollama", name: "llama3.2:latest", label: "llama3.2", sizeBytes: 1, supportsTools: true, supportsImages: false, supportsThinking: false, contextWindow: 16_384 },
  ]);
  const local = availableModelsForProviders(["local", "ollama"]);
  assert.deepEqual(local.map((model) => [model.value, model.label, model.thinking.length, model.defaultThinking]), [
    ["local:unsloth/Qwen3.5-9B-GGUF:Q4_K_M", "Qwen3.5-9B", 4, "off"],
    ["ollama:llama3.2:latest", "llama3.2", 1, "off"],
  ]);
  assert.deepEqual(modelRefFromId(local[0].value), { provider: "local", name: "unsloth/Qwen3.5-9B-GGUF:Q4_K_M" });
  assert.deepEqual(availableModelsForProviders(["ollama"]).map((model) => model.provider), ["ollama"]);
  assert.deepEqual(availableModelsForProviders([]), []);
  applyLocalModels([]);
  assert.deepEqual(availableModelsForProviders(["ollama"]), []);
});

test("a model of this computer starts without thinking, and an online one at its own level", () => {
  applyLocalModels([
    { engine: "local", name: "thinker", label: "Thinker", sizeBytes: 1, supportsTools: true, supportsImages: false, supportsThinking: true, contextWindow: 32_768 },
  ]);
  const [here] = availableModelsForProviders(["local"]);
  const [online, other] = availableModelsForProviders(["anthropic"]);
  assert.equal(thinkingAfter(online.value, "medium", here), "off");
  assert.equal(thinkingAfter(here.value, "medium", here), "medium", "chosen for this model");
  assert.equal(thinkingAfter(here.value, "off", online), online.defaultThinking);
  assert.equal(thinkingAfter(online.value, "low", other), "low");
  applyLocalModels([]);
});

test("a conversation with a model of this computer never moves to an online model by itself", () => {
  const online = availableModelsForProviders(["anthropic"]);
  assert.ok(online.length > 0);
  assert.equal(fallbackModelEntry(online, "ollama:qwen3.5:9b"), undefined);
  assert.equal(fallbackModelEntry(online, "local:unsloth/Qwen3.5-9B-GGUF:Q4_K_M"), undefined);
  assert.equal(fallbackModelEntry(online, "openai:gone")?.provider, "anthropic");
  const other = { ...online[0], value: "ollama:m:1b", provider: "ollama" as const };
  assert.equal(fallbackModelEntry([...online, other], "ollama:qwen3.5:9b"), other);
});

test("the errors of Ollama are recognised", () => {
  assert.equal(localTroubleOf("provider error: Ollama is not running"), "stopped");
  assert.equal(localTroubleOf("provider error: the local engine does not start"), "engine");
  assert.equal(localTroubleOf("provider error: this model does not start here"), "engine");
  assert.equal(localTroubleOf("provider `local` is not configured or missing credentials"), "model");
  assert.equal(localTroubleOf("provider error: not enough memory for this model"), "memory");
  assert.equal(localTroubleOf("stream error: provider error: this model repeats the same words without end"), "lost");
  assert.equal(localTroubleOf("stream error: provider error: The model produced output that does not match the expected peg-native format"), "lost");
  assert.equal(localTroubleOf("provider error: overloaded"), null);
});

test("sizes are written as on the box", () => {
  assert.equal(gigabytes(6_022_236_616, "fr"), "6");
  assert.equal(gigabytes(2_019_393_189, "en"), "2");
  assert.equal(gigabytes(4_563_402_752, "fr"), "4,6");
  assert.equal(memoryGigabytes(17_179_869_184, "en"), "16");
});
