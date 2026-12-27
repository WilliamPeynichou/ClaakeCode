/** Models that run on this computer, through Ollama (Settings › Local AI). */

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

export type LocalAiUse = "questions" | "documents" | "code";

export type LocalAiSuggestion = {
  name: string;
  label: string;
  downloadBytes: number;
  memoryBytes: number;
  uses: LocalAiUse[];
};

export type LocalAiDownload = { name: string; received: number; total: number };

export type LocalAiState = {
  ollama: "missing" | "stopped" | "running";
  version?: string | null;
  machine: {
    chip: string;
    memoryBytes: number;
    graphics?: { name: string; memoryBytes: number; shared: boolean } | null;
    freeDiskBytes?: number | null;
  };
  /** Memory a model can take at full speed, then at all. */
  room: number;
  most: number;
  models: LocalAiRow[];
  download?: LocalAiDownload | null;
};

/** What the model reads before its first answer, in tokens: the instructions and the tools of Claake. */
export const FIRST_READING = { questions: 2_200, work: 7_000, rlm: 15_000 } as const;

/** Same limit as the backend (`RLM_MIN_CONTEXT`). */
export const RLM_MIN_CONTEXT = 131_072;

export type Pace = "good" | "slow" | "tooSlow";

/** Time before the first answer of a new conversation. The next ones are faster: only what is new is read. */
export function firstAnswer(measure: LocalAiMeasure, use: keyof typeof FIRST_READING): { seconds: number; pace: Pace } {
  const seconds = measure.readPerSecond > 0 ? FIRST_READING[use] / measure.readPerSecond : Infinity;
  if (seconds > 180 || measure.writePerSecond < 3) return { seconds, pace: "tooSlow" };
  return { seconds, pace: seconds <= 20 && measure.writePerSecond >= 15 ? "good" : "slow" };
}

/** The end of an error of Ollama, in the words of the backend (`ServerError`). */
export function localTroubleOf(message: string): "stopped" | "memory" | "model" | "repeats" | null {
  if (message.includes("Ollama is not running")) return "stopped";
  if (message.includes("not enough memory for this model")) return "memory";
  if (message.includes("this model repeats the same words without end")) return "repeats";
  // The second one: no model of this computer is left in Claake.
  if (message.includes("this model does not exist") || message.includes("provider `ollama` is not configured")) return "model";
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
