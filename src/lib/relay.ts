/** Settings › Model routing: the simple requests of the chat, given to a model of this computer. */

export type RelayModel = { provider: string; name: string };

export type RelayRule = {
  name: string;
  on: boolean;
  /** Starts of words. Without any, every request fits. */
  words: string[];
  maxWords: number;
  model: RelayModel;
};

export type RelaySettings = {
  /** In the chat. The trials work without it. */
  on: boolean;
  rules: RelayRule[];
  never: string[];
  instructions: string;
  earlier: number;
  patienceSeconds: number;
};

/** Who answers a request, and why. */
export type RelayChoice =
  | { kind: "local"; rule: number; word: string | null }
  | { kind: "never"; word: string }
  | { kind: "file"; name: string }
  | { kind: "tooLong"; rule: number; words: number }
  | { kind: "noRule" };

export type RelayReply = {
  text: string;
  /** It left the request to the model of the chat. */
  passed: boolean;
  firstWordMs: number;
  durationMs: number;
  readTokens: number;
  writtenTokens: number;
};

export type RelayState = "trying" | "answered" | "passed" | "failed";

/** Shown with an answer of the chat. */
export type RelayNote = { state: RelayState; model: string; rule: string; duration_ms: number };

export type RelayResult = {
  atMs?: number;
  /** Nothing for a trial. */
  conversation?: [string, number] | null;
  prompt?: string | null;
  rule: string;
  model: string;
  state: RelayState;
  durationMs: number;
  enough: boolean | null;
};

export type RelaySummary = {
  rule: string;
  model: string;
  asked: number;
  /** Among the judged ones. */
  enough: number;
  judged: number;
  passed: number;
  failed: number;
  medianMs: number;
};

/** The results of each rule with each model, the most used first. */
export function summarize(results: readonly RelayResult[]): RelaySummary[] {
  const groups = new Map<string, RelayResult[]>();
  for (const result of results) {
    const key = JSON.stringify([result.rule, result.model]);
    groups.set(key, [...(groups.get(key) ?? []), result]);
  }
  const count = (group: RelayResult[], test: (result: RelayResult) => boolean) => group.filter(test).length;
  return [...groups.values()]
    .map((group) => ({
      rule: group[0].rule,
      model: group[0].model,
      asked: group.length,
      enough: count(group, (result) => result.enough === true),
      judged: count(group, (result) => result.enough !== null),
      passed: count(group, (result) => result.state === "passed"),
      failed: count(group, (result) => result.state === "failed"),
      medianMs: group.map((result) => result.durationMs).sort((a, b) => a - b)[Math.floor(group.length / 2)],
    }))
    .sort((a, b) => b.asked - a.asked);
}

/** The words of a field, separated by commas. */
export function wordsOf(field: string): string[] {
  return field.split(",").map((word) => word.trim()).filter(Boolean);
}

/** `850 ms`, `4,2 s`, `2 min 05`. */
export function lapse(ms: number, language: "fr" | "en"): string {
  if (ms < 1_000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) return `${(ms / 1_000).toLocaleString(language === "fr" ? "fr-FR" : "en-US", { maximumFractionDigits: 1 })} s`;
  const seconds = Math.round(ms / 1_000);
  return `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, "0")}`;
}
