import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../../lib/ipc";
import { useLanguage, useT } from "../../lib/i18n";
import { modelIdFromRef, modelRefFromId, runsHere, type ModelEntry } from "../../lib/models";
import { lapse, type RelayFlow, type RelayPlan, type RelayReply, type RelaySmall, type RelayStep, type RelayTrialEvent, type RelayWhy } from "../../lib/relay";
import type { BoxState, WayOut } from "./RelayBoard";

export type Trial = {
  request: string;
  /** The only box that is tried. */
  start: string | null;
  steps: RelayStep[];
  /** The model that answers now, and what it has written. */
  asking: string | null;
  text: string;
  ended: boolean;
  error?: string;
};

export function useRelayTrial() {
  const [trial, setTrial] = useState<Trial | null>(null);
  const last = useRef(0);
  useEffect(() => () => void api.relayStop(), []);
  const run = useCallback(async (flow: RelayFlow, start: string | null, request: string) => {
    const id = ++last.current;
    const update = (part: (trial: Trial) => Partial<Trial>) => setTrial((trial) => (trial && last.current === id && !trial.ended ? { ...trial, ...part(trial) } : trial));
    const tell = (event: RelayTrialEvent) => update((trial) => {
      if (event.type === "step") return { steps: [...trial.steps, event.step], asking: null, text: "" };
      return event.type === "asking" ? { asking: event.id, text: "" } : { text: trial.text + event.delta };
    });
    setTrial({ request, start, steps: [], asking: null, text: "", ended: false });
    try {
      const steps = await api.relayTry(flow, start, request, tell);
      update((trial) => ({ steps: steps ?? trial.steps, asking: null, ended: true }));
    } catch (error) {
      update(() => ({ asking: null, ended: true, error: String(error) }));
    }
  }, []);
  return { trial, run, close: () => setTrial(null) };
}

/** The ways out that the request of a trial took. */
export function waysTaken(flow: RelayFlow, trial: Trial): WayOut[] {
  const request = flow.boxes.find((box) => box.kind === "request");
  const ways: WayOut[] = trial.start || !request ? [] : [{ from: request.id, case: null }];
  for (const step of trial.steps) {
    if (step.kind === "sorted") ways.push({ from: step.id, case: step.case });
    else if (step.kind !== "chat" && !(step.kind === "replied" && !step.reply.passed)) ways.push({ from: step.id, case: null });
  }
  return ways;
}

type Texts = ReturnType<typeof useT>["sections"]["relay"];

function whyText(why: RelayWhy, t: Texts): string {
  switch (why.kind) {
    case "word": return t.why.word(why.word);
    case "file": return t.why.file(why.name);
    case "any": return t.why.any;
    case "tooLong": return t.why.tooLong(why.case, why.words);
    case "noCase": return t.why.noCase;
  }
}

/** What each box shows during a trial. */
export function useBoxStates(flow: RelayFlow, trial: Trial | null): Map<string, BoxState> {
  const t = useT().sections.relay;
  const lang = useLanguage();
  const states = new Map<string, BoxState>();
  for (const step of trial?.steps ?? []) {
    if (step.kind === "sorted") states.set(step.id, { text: whyText(step.why, t), state: "done" });
    else if (step.kind === "replied") {
      const time = lapse(step.reply.durationMs, lang);
      states.set(step.id, step.reply.passed ? { text: t.trial.left(time), state: "left" } : { text: t.trial.answered(time), state: "done" });
    } else if (step.kind === "chat") {
      for (const box of flow.boxes) if (box.kind === "chat") states.set(box.id, { text: t.trial.chat, state: "done" });
    } else states.set(step.id, { text: step.kind === "absent" ? t.problems.noModel : t.trial.failed, state: "left" });
  }
  if (trial?.asking) states.set(trial.asking, { text: trial.text ? t.trial.writing : t.trial.reading, state: "running" });
  return states;
}

/** What each box did, in words, then what the user thinks of the answer. */
export function RelayTrialPanel({ trial, flow, plan, models, onJudged }: { trial: Trial; flow: RelayFlow; plan: RelayPlan; models: readonly ModelEntry[]; onJudged: () => void }) {
  const t = useT().sections.relay;
  const lang = useLanguage();
  const [enough, setEnough] = useState<boolean | null>(null);
  useEffect(() => setEnough(null), [trial.request, trial.start, trial.ended]);
  const nameOf = (id: string) => flow.boxes.find((box) => box.id === id)?.name ?? "";
  const labelOf = (id: string) => {
    const box = flow.boxes.find((box) => box.id === id);
    const found = box?.kind === "model" && plan.models.find(([model]) => modelIdFromRef(model) === modelIdFromRef(box.model));
    return found ? found[1] : "";
  };
  const numbers = (reply: RelayReply) => <small>{t.trial.numbers(lapse(reply.firstWordMs, lang), lapse(reply.durationMs, lang), reply.readTokens, reply.writtenTokens)}</small>;
  const last = trial.steps.at(-1);
  const answer = trial.ended && last?.kind === "replied" && !last.reply.passed ? last : null;
  const small = answer && flow.boxes.find((box): box is RelaySmall => box.id === answer.id && box.kind === "model");

  return (
    <>
      <h2>{trial.request}</h2>
      <ol className="relay-steps" aria-live="polite">
        {trial.steps.map((step, index) => (
          <li key={index}>
            {step.kind === "chat" ? <><strong>{t.boxes.chat.name}</strong><p>{t.trial.chatHelp}</p></> : (
              <>
                <strong>{nameOf(step.id)}</strong>
                {step.kind === "sorted" && <p>{[flow.boxes.flatMap((box) => (box.id === step.id && box.kind === "sort" ? box.cases : [])).find((one) => one.id === step.case)?.name ?? t.rest, whyText(step.why, t)].join(" : ")}</p>}
                {step.kind === "absent" && <p>{t.problems.noModel}</p>}
                {step.kind === "failed" && <p className="local-ai__warning">{step.error}</p>}
                {step.kind === "replied" && (
                  <>
                    <small>{step.model}</small>
                    <p className="relay-steps__text">{step.reply.passed ? t.trial.passed(step.reply.text.trim()) : step.reply.text}</p>
                    {numbers(step.reply)}
                    {step.id === small?.id && step.reply.firstWordMs > small.patienceSeconds * 1_000 && <p className="local-ai__warning">{t.trial.tooSlow(small.patienceSeconds)}</p>}
                  </>
                )}
              </>
            )}
          </li>
        ))}
        {trial.asking && <li><strong>{nameOf(trial.asking)}</strong><small>{labelOf(trial.asking)}</small><p className="relay-steps__text">{trial.text || t.trial.reading}</p></li>}
      </ol>
      {trial.error && <p className="local-ai__error" role="alert">{trial.error}</p>}
      {answer && small && (
        <>
          <div className="relay-panel__line" role="group" aria-label={t.trial.enough}>
            <span>{t.trial.enough}</span>
            {[true, false].map((verdict) => (
              <button
                key={String(verdict)} type="button" className="settings-pane__btn" aria-pressed={enough === verdict} disabled={enough !== null}
                onClick={() => {
                  setEnough(verdict);
                  void api.relayJudge({ prompt: trial.request, rule: answer.rule, model: answer.model, state: "answered", durationMs: answer.reply.durationMs, enough: verdict }).then(onJudged);
                }}
              >
                {verdict ? t.trial.yes : t.trial.no}
              </button>
            ))}
          </div>
          <Compare key={trial.request + trial.steps.length} small={small} request={trial.request} plan={plan} models={models} numbers={numbers} />
        </>
      )}
    </>
  );
}

/** The same request to another model, that is told the same. */
function Compare({ small, request, plan, models, numbers }: { small: RelaySmall; request: string; plan: RelayPlan; models: readonly ModelEntry[]; numbers: (reply: RelayReply) => JSX.Element }) {
  const t = useT().sections.relay.trial;
  const [against, setAgainst] = useState("");
  const [reply, setReply] = useState<RelayReply | string | null>(null);
  const last = useRef("");
  const others = [
    ...plan.models.map(([model, label]) => ({ value: modelIdFromRef(model) as string, label })).filter(({ value }) => value !== modelIdFromRef(small.model)),
    ...models.filter((model) => !runsHere(model.provider)),
  ];
  const ask = async (value: string) => {
    if (against && !reply) void api.relayStop();
    last.current = value;
    setAgainst(value);
    setReply(null);
    if (!value) return;
    const { model, instructions, earlier, patienceSeconds } = small;
    const answer = await api.relayCompare({ model, instructions, earlier, patienceSeconds }, modelRefFromId(value), request).catch(String);
    if (last.current === value) setReply(answer);
  };
  return (
    <div className="relay-steps relay-steps--other">
      <label className="relay-panel__field">
        <span>{t.compare}</span>
        <select value={against} onChange={(event) => void ask(event.target.value)}>
          <option value="">{t.nobody}</option>
          {others.map((model) => <option key={model.value} value={model.value}>{model.label}</option>)}
        </select>
      </label>
      {against && (typeof reply === "string" ? <p className="local-ai__warning">{reply}</p> : <><p className="relay-steps__text">{reply ? (reply.passed ? t.passed(reply.text.trim()) : reply.text) : t.reading}</p>{reply && numbers(reply)}</>)}
    </div>
  );
}
