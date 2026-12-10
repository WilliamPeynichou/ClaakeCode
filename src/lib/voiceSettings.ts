import { GEMINI_API_PROVIDER_ID, MODELS } from "./models";

/** macOS: "apple" (on-device Speech), "apple-server" (Apple servers allowed), "apple-gemini" (Apple live text, Gemini corrects each phrase); else Whisper. */
export type VoiceEngine = "apple" | "apple-server" | "apple-gemini" | "whisper";
export type WhisperModelId = "base" | "small" | "large-v3-turbo";

export const WHISPER_MODELS: { id: WhisperModelId; label: string; livePartials: boolean }[] = [
  { id: "base", label: "Base", livePartials: true },
  { id: "small", label: "Small", livePartials: false },
  { id: "large-v3-turbo", label: "Large v3 Turbo", livePartials: false },
];

/** The Gemini API models of the chat catalog. */
export const VOICE_GEMINI_MODELS = MODELS.filter((m) => m.provider === GEMINI_API_PROVIDER_ID).map((m) => ({
  id: m.value.slice(GEMINI_API_PROVIDER_ID.length + 1),
  label: m.label,
}));

/** The model most keys can reach: the free tier of the Google sign-in offers it too. */
export const DEFAULT_GEMINI_MODEL = "gemini-4-hydrogen";

const ENGINE_KEY = "claake.voiceEngine";
const WHISPER_MODEL_KEY = "claake.whisperModel";
const GEMINI_MODEL_KEY = "claake.voiceGeminiModel";

export function readVoiceEngine(): VoiceEngine {
  const saved = localStorage.getItem(ENGINE_KEY);
  return saved === "apple-server" || saved === "apple-gemini" || saved === "whisper" ? saved : "apple";
}

export function saveVoiceEngine(engine: VoiceEngine) {
  localStorage.setItem(ENGINE_KEY, engine);
}

export function readWhisperModel(): WhisperModelId {
  const saved = localStorage.getItem(WHISPER_MODEL_KEY);
  return WHISPER_MODELS.find((m) => m.id === saved)?.id ?? WHISPER_MODELS[0].id;
}

export function saveWhisperModel(model: WhisperModelId) {
  localStorage.setItem(WHISPER_MODEL_KEY, model);
}

export function readVoiceGeminiModel(): string {
  const saved = localStorage.getItem(GEMINI_MODEL_KEY);
  return VOICE_GEMINI_MODELS.find((m) => m.id === saved)?.id ?? DEFAULT_GEMINI_MODEL;
}

export function saveVoiceGeminiModel(model: string) {
  localStorage.setItem(GEMINI_MODEL_KEY, model);
}

/** The engine as shown in the voice bar. */
export function engineLabel(engine: VoiceEngine, appleAvailable: boolean, whisper: WhisperModelId, gemini: string): string {
  if (!appleAvailable || engine === "whisper") return `Whisper ${WHISPER_MODELS.find((m) => m.id === whisper)?.label ?? whisper}`;
  if (engine === "apple-gemini") return `Apple + ${VOICE_GEMINI_MODELS.find((m) => m.id === gemini)?.label ?? gemini}`;
  return "Apple";
}
