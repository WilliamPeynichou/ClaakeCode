import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { api } from "../../lib/ipc";
import { useT } from "../../lib/i18n";
import { modelIdFromRef, type ModelEntry } from "../../lib/models";
import { boxHeight, connect, type Point, type RelayBox, type RelayFlow, type RelayPlan, type RelayProblem } from "../../lib/relay";
import { RelayBoard, type WayOut } from "./RelayBoard";
import { RelayInspector } from "./RelayInspector";
import { RelayTrialPanel, useBoxStates, useRelayTrial, waysTaken } from "./RelayTrial";

const PANEL = 330;

type Props = {
  plan: RelayPlan;
  flow: RelayFlow;
  models: readonly ModelEntry[];
  workspacePath: string;
  /** The requests of the last trials. */
  earlier: readonly string[];
  onChange: (flow: RelayFlow) => void;
  onUndo?: () => void;
  onJudged: () => void;
  onClose: () => void;
};

/** The whole window: the boxes, the settings of one of them, and a request to try. */
export function RelayDialog({ plan, flow, models, workspacePath, earlier, onChange, onUndo, onJudged, onClose }: Props) {
  const t = useT().sections.relay;
  const dialog = useRef<HTMLDialogElement>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ way: WayOut; at: Point; screen: Point } | null>(null);
  const [prompt, setPrompt] = useState("");
  const { trial, run, close } = useRelayTrial();
  const states = useBoxStates(flow, trial);
  const running = trial !== null && !trial.ended;
  const box = flow.boxes.find((box) => box.id === selected);
  useEffect(() => dialog.current?.showModal(), []);

  const problems = useMemo(() => {
    const found = new Map<string, RelayProblem[]>();
    for (const [id, problem] of plan.problems) found.set(id, [...(found.get(id) ?? []), problem]);
    return found;
  }, [plan.problems]);

  const select = (id: string | null) => {
    setMenu(null);
    setSelected(id);
    if (!id) close();
  };
  const tryIt = (start: string | null) => {
    if (running || !prompt.trim()) return;
    setSelected(null);
    void run(flow, start, prompt.trim());
  };
  const add = (kind: "sort" | "model", from?: { way: WayOut; at: Point }) => {
    const small = plan.suggested.boxes.find((box) => box.kind === "model")!;
    const right = Math.max(...flow.boxes.map((box) => box.x));
    const place = { id: crypto.randomUUID(), name: t.boxes[kind].name, x: from?.at.x ?? right, y: from?.at.y ?? Math.max(...flow.boxes.map((box) => box.y + boxHeight(box))) + 30 };
    const next: RelayBox = kind === "sort"
      ? { ...place, kind, cases: [{ id: crypto.randomUUID(), name: t.panel.newCase, test: "words", words: [], maxWords: null }] }
      : { ...(small as Extract<RelayBox, { kind: "model" }>), ...place };
    const added = { ...flow, boxes: [...flow.boxes, { ...next, x: Math.round(next.x / 10) * 10, y: Math.round((next.y - (from ? 25 : 0)) / 10) * 10 }] };
    onChange(from ? connect(added, from.way.from, from.way.case, next.id) : added);
    select(next.id);
  };
  const choices = (["model", "sort"] as const).map((kind) => ({ kind, label: t.add[kind], icon: kind === "sort" ? "solar:routing-2-linear" : "solar:cpu-linear" }));
  const modelName = (box: RelayBox) => {
    if (box.kind !== "model") return "";
    return plan.models.find(([model]) => modelIdFromRef(model) === modelIdFromRef(box.model))?.[1] ?? box.model.name;
  };

  return (
    <dialog
      ref={dialog} className="relay-dialog local-ai" aria-label={t.way} onClose={onClose}
      onCancel={(event) => {
        if (!menu) return;
        event.preventDefault();
        setMenu(null);
      }}
      onKeyDown={(event) => {
        if (event.key !== "z" || !(event.metaKey || event.ctrlKey) || event.shiftKey || (event.target as HTMLElement).closest("input, textarea")) return;
        event.preventDefault();
        onUndo?.();
      }}
    >
      <header className="relay-dialog__head">
        <h2>{t.way}</h2>
        {choices.map(({ kind, label, icon }) => <button key={kind} type="button" className="settings-pane__btn" onClick={() => add(kind)}><Icon icon={icon} />{label}</button>)}
        <button type="button" className="settings-pane__btn" disabled={!onUndo} onClick={onUndo}>{t.undo}</button>
        <button type="button" className="settings-pane__btn" onClick={() => { select(null); onChange({ ...plan.suggested, on: flow.on }); }}>{t.restart}</button>
        <button type="button" className="local-ai__trash relay-dialog__close" aria-label={t.close} title={t.close} onClick={() => dialog.current?.close()}><Icon icon="solar:close-circle-linear" width={18} height={18} /></button>
      </header>
      <div className="relay-dialog__body" onPointerDown={(event) => !(event.target as HTMLElement).closest("[role=menu]") && setMenu(null)}>
        <RelayBoard
          flow={flow} modelName={modelName} problems={problems} states={states} taken={trial ? waysTaken(flow, trial) : []} selected={selected} covered={box || trial ? PANEL : 0}
          onSelect={select} onChange={onChange} onDrop={(way, at, screen) => setMenu({ way, at, screen })}
        >
          {menu && (
            <div className="relay-dialog__menu" role="menu" style={{ left: menu.screen.x, top: menu.screen.y }}>
              {choices.map(({ kind, label, icon }) => <button key={kind} type="button" role="menuitem" autoFocus={kind === "model"} onClick={() => add(kind, menu)}><Icon icon={icon} />{label}</button>)}
            </div>
          )}
        </RelayBoard>
        {(box || trial) && (
          <aside className="relay-panel" style={{ width: PANEL }} aria-label={box ? t.panel.settingsOf(box.name) : t.trial.title}>
            {box ? <RelayInspector key={box.id} box={box} flow={flow} models={plan.models} workspacePath={workspacePath} canTry={Boolean(prompt.trim()) && !running} onTry={() => tryIt(box.id)} onChange={onChange} />
              : trial && <RelayTrialPanel trial={trial} flow={flow} plan={plan} models={models} onJudged={onJudged} />}
          </aside>
        )}
      </div>
      <form className="relay-dialog__trial" onSubmit={(event) => { event.preventDefault(); tryIt(null); }}>
        {!prompt && !trial && (
          <div className="relay-dialog__examples">
            {(earlier.length ? earlier.slice(0, 3) : t.trial.examples).map((example) => <button key={example} type="button" className="settings-pane__btn" onClick={() => setPrompt(example)}>{example}</button>)}
          </div>
        )}
        <textarea
          aria-label={t.trial.title} rows={2} value={prompt} placeholder={t.trial.placeholder} onChange={(event) => setPrompt(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
            event.preventDefault();
            tryIt(null);
          }}
        />
        {running ? <button type="button" className="settings-pane__btn" onClick={() => void api.relayStop()}>{t.trial.stop}</button>
          : <button type="submit" className="settings-pane__btn" data-primary="true" disabled={!prompt.trim()}>{t.trial.run}</button>}
      </form>
    </dialog>
  );
}
