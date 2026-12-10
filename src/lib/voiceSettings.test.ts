import { test } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_GEMINI_MODEL,
  VOICE_GEMINI_MODELS,
  engineLabel,
  readVoiceEngine,
  readVoiceGeminiModel,
  readWhisperModel,
  saveVoiceEngine,
  saveVoiceGeminiModel,
  saveWhisperModel,
} from "./voiceSettings";

const store = new Map<string, string>();
Object.assign(globalThis, {
  localStorage: {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  },
});

test("settings default to Apple, base Whisper and the default Gemini model", () => {
  store.clear();
  assert.equal(readVoiceEngine(), "apple");
  assert.equal(readWhisperModel(), "base");
  assert.equal(readVoiceGeminiModel(), DEFAULT_GEMINI_MODEL);
  assert.ok(VOICE_GEMINI_MODELS.some((m) => m.id === DEFAULT_GEMINI_MODEL));
});

test("saved choices round-trip and unknown values are ignored", () => {
  saveVoiceEngine("apple-gemini");
  saveWhisperModel("small");
  saveVoiceGeminiModel("gemini-4-neon");
  assert.equal(readVoiceEngine(), "apple-gemini");
  assert.equal(readWhisperModel(), "small");
  assert.equal(readVoiceGeminiModel(), "gemini-4-neon");
  store.set("claake.voiceEngine", "bogus");
  store.set("claake.whisperModel", "huge");
  store.set("claake.voiceGeminiModel", "gemini-9");
  assert.equal(readVoiceEngine(), "apple");
  assert.equal(readWhisperModel(), "base");
  assert.equal(readVoiceGeminiModel(), DEFAULT_GEMINI_MODEL);
});

test("without Apple speech the label is always Whisper", () => {
  assert.equal(engineLabel("apple", false, "small", "gemini-4-argon"), "Whisper Small");
  assert.equal(engineLabel("apple-gemini", true, "base", "gemini-4-argon"), "Apple + Gemini 4 Argon");
});
