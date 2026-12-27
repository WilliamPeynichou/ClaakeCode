/** Models that run on this computer (Settings › Local AI): with the engine of Claake, or with Ollama. */

export type LocalEngine = "local" | "ollama";

export type LocalAiMeasure = {
  readPerSecond: number;
  writePerSecond: number;
  usesTools: boolean;
  memoryBytes: number;
  /** Part of the model on the graphics card, from 0 to 1. */
  onGraphics: number;
};

export type LocalAiModel = {
  name: string;
  label: string;
  sizeBytes: number;
  parameters?: string | null;
  supportsTools: boolean;
  supportsImages: boolean;
  supportsThinking: boolean;
  /** Length of its conversations, in tokens; null when Claake does not use the model. */
  contextWindow: number | null;
  measure?: LocalAiMeasure | null;
};

export type LocalAiRow = LocalAiModel & {
  /** Uses tools and holds a conversation long enough. */
  fitsClaake: boolean;
  contexts: { tokens: number; memoryBytes: number }[];
};

/** A model chosen for Claake. */
export type LocalAiUsed = LocalAiModel & { engine: LocalEngine };

export type LocalAiEngine = {
  state: "missing" | "stopped" | "running";
  /** Only for Ollama. */
  version?: string | null;
  models: LocalAiRow[];
  /** Names of the models whose download can go on. */
  unfinished: string[];
};

export type LocalAiUse = "questions" | "documents" | "code";

export type LocalAiSuggestion = {
  name: string;
  label: string;
  downloadBytes: number;
  memoryBytes: number;
  uses: LocalAiUse[];
};

export type LocalAiDownload = { engine: LocalEngine; name: string; received: number; total: number };

export type LocalAiState = {
  local: LocalAiEngine;
  ollama: LocalAiEngine;
  machine: {
    chip: string;
    memoryBytes: number;
    graphics?: { name: string; memoryBytes: number; shared: boolean } | null;
    freeDiskBytes?: number | null;
  };
  /** Memory a model can take at full speed, then at all. */
  room: number;
  most: number;
  download?: LocalAiDownload | null;
};

/** What the model reads before its first answer, in tokens: the instructions and the tools of Claake. */
export const FIRST_READING = { questions: 2_200, work: 7_000, rlm: 15_000 } as const;

/** Same limit as the backend (`RLM_MIN_CONTEXT`). */
export const RLM_MIN_CONTEXT = 131_072;

/** A larger file writes only about three words per second on the processor alone: measured with 5.7 GB on four cores. */
export const HEAVY_WITHOUT_CARD = 4e9;

export type Pace = "good" | "slow" | "tooSlow";

/** Time before the first answer of a new conversation. The next ones are faster: only what is new is read. */
export function firstAnswer(measure: LocalAiMeasure, use: keyof typeof FIRST_READING): { seconds: number; pace: Pace } {
  const seconds = measure.readPerSecond > 0 ? FIRST_READING[use] / measure.readPerSecond : Infinity;
  if (seconds > 180 || measure.writePerSecond < 3) return { seconds, pace: "tooSlow" };
  return { seconds, pace: seconds <= 20 && measure.writePerSecond >= 15 ? "good" : "slow" };
}

/** What an error of an engine means. Its words are those of the backend (`EngineError`). */
export function localTroubleOf(message: string): "stopped" | "engine" | "memory" | "model" | "lost" | null {
  if (message.includes("Ollama is not running")) return "stopped";
  if (message.includes("the local engine does not start") || message.includes("this model does not start here")) return "engine";
  if (message.includes("not enough memory for this model")) return "memory";
  // The second one: a tool call that the engine of Claake could not read.
  if (message.includes("this model repeats the same words without end") || message.includes("output that does not match the expected")) return "lost";
  // Here, no model of this computer is left in Claake.
  if (message.includes("this model does not exist") || /provider `(local|ollama)` is not configured/.test(message)) return "model";
  return null;
}

/** Size of a file or a disk, with one decimal below ten. */
export function gigabytes(bytes: number, language: "fr" | "en"): string {
  return round(bytes / 1e9, language);
}

/** Memory: a computer sold with 16 GB has 2^34 bytes. */
export function memoryGigabytes(bytes: number, language: "fr" | "en"): string {
  return round(bytes / 2 ** 30, language);
}

function round(value: number, language: "fr" | "en"): string {
  return value.toLocaleString(language === "fr" ? "fr-FR" : "en-US", { maximumFractionDigits: value < 10 ? 1 : 0 });
}
