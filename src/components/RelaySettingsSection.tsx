import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import { useLanguage, useT } from "../lib/i18n";
import type { ModelEntry } from "../lib/models";
import { BOX_WIDTH, around, boxHeight, lapse, wayIn, wayOut, wirePath, type RelayFlow, type RelayPlan, type RelayResults } from "../lib/relay";
import type { ConversationEventPayload } from "../types";
import { RelayDialog } from "./relay/RelayDialog";
import "../styles/local-ai.css";
import "../styles/relay.css";

/** `models`: those of the chat, to compare with. */
export function RelaySettingsSection({ workspacePath, models, onOpenLocalAi }: { workspacePath: string; models: readonly ModelEntry[]; onOpenLocalAi: () => void }) {
  const t = useT().sections.relay;
  const french = useLanguage() === "fr";
  const [plan, setPlan] = useState<RelayPlan | null | undefined>(undefined);
  const [past, setPast] = useState<RelayFlow[]>([]);
  const [results, setResults] = useState<RelayResults | null>(null);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => void api.relayResults().then(setResults, (e) => setError(String(e))), []);
  useEffect(() => void api.relayPlan(french).then(setPlan, (e) => setError(String(e))), [french]);
  useEffect(() => {
    refresh();
    // The chat, next to the settings, adds its own.
    const finished = listen<ConversationEventPayload>("agent-event", ({ payload }) => payload.event.type === "turn_finished" && refresh());
    return () => void finished.then((stop) => stop());
  }, [refresh]);

  // Until the user changes something, nothing is saved: these are the boxes of the current language.
  const flow = plan && (plan.saved ?? plan.suggested);
  const save = (next: RelayFlow) => {
    setPlan((plan) => plan && { ...plan, saved: next });
    api.saveRelayFlow(next).then(
      (problems) => {
        setError(null);
        setPlan((plan) => plan && { ...plan, problems });
      },
      (e) => setError(String(e)),
    );
  };
  const change = (next: RelayFlow) => {
    if (!flow) return;
    setPast([...past, flow]);
    save(next);
  };
  const undo = () => {
    save(past[past.length - 1]);
    setPast(past.slice(0, -1));
  };

  return (
    <>
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h1 className="settings-pane__title">{t.title} <span className="settings-pane__chip">{t.chip}</span></h1>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
      </header>
      <div className="settings-pane__body local-ai relay">
        {error && <p className="local-ai__error" role="alert">{error}</p>}
        {plan === null && (
          <div className="local-ai__card">
            <p>{t.noModel}</p>
            <button type="button" className="settings-pane__btn" data-primary="true" onClick={onOpenLocalAi}>{t.openLocalAi}</button>
          </div>
        )}
        {plan && flow && (
          <>
            <label className="relay__switch">
              <input type="checkbox" checked={flow.on} onChange={(event) => change({ ...flow, on: event.target.checked })} />
              <span>{t.inChat}<small>{t.inChatHint}</small></span>
            </label>
            <section className="local-ai__block">
              <h2>{t.way}</h2>
              <small>{t.wayHint}</small>
              <button type="button" className="relay__picture" onClick={() => setOpen(true)}>
                <Picture flow={flow} />
                <span className="settings-pane__btn" data-primary="true">{t.open}</span>
              </button>
            </section>
            <Results results={results} onForget={() => void api.relayForget().then(refresh, (e) => setError(String(e)))} />
            {open && (
              <RelayDialog
                plan={plan} flow={flow} models={models} workspacePath={workspacePath} earlier={results?.trials ?? []}
                onChange={change} onUndo={past.length ? undo : undefined} onJudged={refresh} onClose={() => { setOpen(false); refresh(); }}
              />
            )}
          </>
        )}
      </div>
    </>
  );
}

function Picture({ flow }: { flow: RelayFlow }) {
  const area = around(flow.boxes, 12);
  const find = (id: string) => flow.boxes.find((box) => box.id === id);
  return (
    <svg viewBox={`${area.x} ${area.y} ${area.width} ${area.height}`} aria-hidden="true">
      {flow.wires.map((wire) => {
        const [from, to] = [find(wire.from), find(wire.to)];
        return from && to && <path key={`${wire.from} ${wire.case}`} d={wirePath(wayOut(from, wire.case), wayIn(to)).line} />;
      })}
      {flow.boxes.map((box) => (
        <rect key={box.id} data-kind={box.kind} x={box.x} y={box.y} width={BOX_WIDTH} height={boxHeight(box)} rx={18} />
      ))}
    </svg>
  );
}

function Results({ results, onForget }: { results: RelayResults | null; onForget: () => void }) {
  const t = useT().sections.relay;
  const lang = useLanguage();
  if (!results) return null;
  return (
    <section className="local-ai__block">
      <h2>{t.results}</h2>
      {results.rows.length === 0 ? (
        <p className="local-ai__quiet">{t.noResult}</p>
      ) : (
        <>
          <div className="relay__table">
            <table>
              <thead>
                <tr><th>{t.columns.rule}</th><th>{t.columns.asked}</th><th>{t.columns.enough}</th><th>{t.columns.passed}</th><th>{t.columns.time}</th></tr>
              </thead>
              <tbody>
                {results.rows.map((row) => (
                  <tr key={`${row.rule} ${row.model}`}>
                    <td>{row.rule || "—"}<small>{row.model}</small></td>
                    <td>{row.asked}</td>
                    <td>{row.judged ? t.enoughOf(row.enough, row.judged) : "—"}</td>
                    <td>{t.passedAndFailed(row.passed, row.failed)}</td>
                    <td>{lapse(row.medianMs, lang)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <button type="button" className="local-ai__another" onClick={onForget}>{t.forget}</button>
        </>
      )}
    </section>
  );
}
