/** What became of a request given to a small model of this computer: shown with the answer of the chat. */
export type RelayNote = { state: "trying" | "answered" | "passed" | "failed"; model: string; rule: string; duration_ms: number };

/** `850 ms`, `4,2 s`, `2 min 05`. */
export function lapse(ms: number, language: "fr" | "en"): string {
  if (ms < 1_000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) return `${(ms / 1_000).toLocaleString(language === "fr" ? "fr-FR" : "en-US", { maximumFractionDigits: 1 })} s`;
  const seconds = Math.round(ms / 1_000);
  return `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, "0")}`;
}
