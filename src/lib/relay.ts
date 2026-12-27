/**
 * Settings › Model routing: the boxes that a request of the chat goes through. Rust chooses the way, asks the models and
 * counts the results: here, only what the screen draws.
 */

export type RelayModel = { provider: string; name: string };

/** All that a small model is told. */
export type RelayHarness = { model: RelayModel; instructions: string; earlier: number; patienceSeconds: number };

export type RelayTest = { test: "words"; words: string[] } | { test: "file" } | { test: "any" };
export type RelayCase = { id: string; name: string; maxWords: number | null } & RelayTest;

type Place = { id: string; name: string; x: number; y: number };
export type RelaySort = Place & { kind: "sort"; cases: RelayCase[] };
export type RelaySmall = Place & { kind: "model" } & RelayHarness;
export type RelayBox = (Place & { kind: "request" | "chat" }) | RelaySort | RelaySmall;

/** From a way out to a box. `case`: the one of a sort, or nothing for the only way out and for the rest. */
export type RelayWire = { from: string; case: string | null; to: string };

export type RelayFlow = {
  /** In the chat. The trials work without it. */
  on: boolean;
  boxes: RelayBox[];
  wires: RelayWire[];
};

export type RelayProblem = "noModel" | "alone" | "circle";

export type RelayPlan = {
  /** Nothing before the first change. */
  saved: RelayFlow | null;
  suggested: RelayFlow;
  models: [RelayModel, string][];
  problems: [string, RelayProblem][];
};

export type RelayWhy =
  | { kind: "word"; word: string }
  | { kind: "file"; name: string }
  | { kind: "any" }
  | { kind: "tooLong"; case: string; words: number }
  | { kind: "noCase" };

export type RelayReply = {
  text: string;
  /** It left the request. */
  passed: boolean;
  firstWordMs: number;
  durationMs: number;
  readTokens: number;
  writtenTokens: number;
};

/** What a box did with the request of a trial. */
export type RelayStep =
  | { kind: "sorted"; id: string; case: string | null; why: RelayWhy }
  | { kind: "replied"; id: string; rule: string; model: string; reply: RelayReply }
  | { kind: "absent"; id: string }
  | { kind: "failed"; id: string; error: string }
  | { kind: "chat" };

export type RelayTrialEvent = { type: "step"; step: RelayStep } | { type: "asking"; id: string } | { type: "text"; delta: string };

export type RelayState = "trying" | "answered" | "passed" | "failed";

/** Shown with an answer of the chat. */
export type RelayNote = { state: RelayState; model: string; rule: string; duration_ms: number };

/** What the user thinks of a trial. */
export type RelayVerdict = { prompt: string; rule: string; model: string; state: "answered"; durationMs: number; enough: boolean };

export type RelayResults = {
  rows: { rule: string; model: string; asked: number; enough: number; judged: number; passed: number; failed: number; medianMs: number }[];
  /** The requests of the last trials. */
  trials: string[];
};

export const BOX_WIDTH = 190;
const HEAD = 50;
const ROW = 26;

export type Point = { x: number; y: number };

/** The ways out of a box, with their height in it. */
export function waysOut(box: RelayBox): { case: string | null; y: number }[] {
  if (box.kind === "chat") return [];
  if (box.kind === "request") return [{ case: null, y: HEAD / 2 }];
  const cases = box.kind === "sort" ? box.cases.map((one) => one.id) : [];
  return [...cases, null].map((id, row) => ({ case: id, y: HEAD + ROW * (row + 0.5) }));
}

export function boxHeight(box: RelayBox): number {
  return box.kind === "chat" || box.kind === "request" ? HEAD : HEAD + ROW * waysOut(box).length + 8;
}

/** Where a wire leaves a box. */
export function wayOut(box: RelayBox, from: string | null): Point {
  const way = waysOut(box).find((way) => way.case === from);
  return { x: box.x + BOX_WIDTH, y: box.y + (way?.y ?? HEAD / 2) };
}

/** Where the wires come in. */
export function wayIn(box: RelayBox): Point {
  return { x: box.x, y: box.y + HEAD / 2 };
}

/** Straight on, then a turn just before the box: the wires that go to the same box meet there. */
export function wirePath(from: Point, to: Point): { line: string; middle: Point } {
  const turn = to.x - 30;
  if (turn - from.x < 14) {
    const pull = Math.max(50, Math.abs(to.x - from.x) / 2);
    return { line: `M${from.x} ${from.y}C${from.x + pull} ${from.y} ${to.x - pull} ${to.y} ${to.x} ${to.y}`, middle: { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 } };
  }
  const bend = Math.max(-12, Math.min(12, (to.y - from.y) / 2));
  const round = Math.abs(bend);
  return {
    line: `M${from.x} ${from.y}H${turn - round}Q${turn} ${from.y} ${turn} ${from.y + bend}V${to.y - bend}Q${turn} ${to.y} ${turn + round} ${to.y}H${to.x}`,
    middle: { x: (from.x + turn) / 2, y: from.y },
  };
}

/** The rectangle around the boxes. */
export function around(boxes: readonly RelayBox[], margin: number): { x: number; y: number; width: number; height: number } {
  const x = Math.min(...boxes.map((box) => box.x)) - margin;
  const y = Math.min(...boxes.map((box) => box.y)) - margin;
  return {
    x, y,
    width: Math.max(...boxes.map((box) => box.x + BOX_WIDTH)) + margin - x,
    height: Math.max(...boxes.map((box) => box.y + boxHeight(box))) + margin - y,
  };
}

/** One wire for each way out: a new one takes the place of the old one. */
export function connect(flow: RelayFlow, from: string, way: string | null, to: string | null): RelayFlow {
  const wires = flow.wires.filter((wire) => wire.from !== from || wire.case !== way);
  return { ...flow, wires: to ? [...wires, { from, case: way, to }] : wires };
}

export function leadsTo(flow: RelayFlow, from: string, way: string | null): string | null {
  return flow.wires.find((wire) => wire.from === from && wire.case === way)?.to ?? null;
}

export function replaceBox(flow: RelayFlow, box: RelayBox): RelayFlow {
  const ways = waysOut(box).map((way) => way.case);
  return {
    ...flow,
    boxes: flow.boxes.map((other) => (other.id === box.id ? box : other)),
    // A case that is removed takes its wire away.
    wires: flow.wires.filter((wire) => wire.from !== box.id || ways.includes(wire.case)),
  };
}

export function removeBox(flow: RelayFlow, id: string): RelayFlow {
  return {
    ...flow,
    boxes: flow.boxes.filter((box) => box.id !== id),
    wires: flow.wires.filter((wire) => wire.from !== id && wire.to !== id),
  };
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
