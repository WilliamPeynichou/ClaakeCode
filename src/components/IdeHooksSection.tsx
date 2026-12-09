import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { messages, useT } from "../lib/i18n";

type HookEvent = "beforeCommit" | "filesChanged" | "turnFinished";
type Hook = {
  id: string;
  name: string;
  event: HookEvent;
  program: string;
  args: string[];
  enabled: boolean;
  timeoutSecs: number;
};
type HookRun = {
  id: string;
  hookName: string;
  event: HookEvent;
  status: "running" | "succeeded" | "failed" | "timedOut" | "cancelled";
  durationMs: number;
  exitCode?: number | null;
  error?: string | null;
  output: string;
};

const eventLabels = (): Record<HookEvent, string> => {
  const t = messages().sections.ideHooks;
  return { beforeCommit: t.eventBeforeCommit, filesChanged: t.eventFilesChanged, turnFinished: t.eventTurnFinished };
};

const commandLine = (hook: Hook) => [hook.program, ...hook.args].join(" ");

/** Local commands run by the IDE itself on an event. Nothing here is read from the repository. */
export function IdeHooksSection({ workspacePath }: { workspacePath: string }) {
  const t = useT().sections.ideHooks;
  const EVENT_LABEL = eventLabels();
  const [hooks, setHooks] = useState<Hook[]>([]);
  const [runs, setRuns] = useState<HookRun[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<Hook[]>([]);
  const input = { workspacePath };

  const loadRuns = useCallback(
    () => invoke<HookRun[]>("ide_hooks_runs", { input }).then((r) => setRuns([...r].reverse())).catch(() => undefined),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [workspacePath],
  );

  useEffect(() => {
    invoke<Hook[]>("ide_hooks_list", { input })
      .then((list) => {
        setHooks(list);
        setSaved(list);
      })
      .catch((err) => setError(String(err)));
    void loadRuns();
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listen("ide-hooks-run-changed", () => void loadRuns()).then((fn) => (cancelled ? fn() : (unlisten = fn)));
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workspacePath, loadRuns]);

  const update = (id: string, patch: Partial<Hook>) =>
    setHooks((list) => list.map((hook) => (hook.id === id ? { ...hook, ...patch } : hook)));

  const add = () =>
    setHooks((list) => [
      ...list,
      { id: `hook-${Date.now()}`, name: t.newHook, event: "filesChanged", program: "", args: [], enabled: false, timeoutSecs: 60 },
    ]);

  const save = async () => {
    const newlyEnabled = hooks.filter((hook) => {
      const before = saved.find((s) => s.id === hook.id);
      return hook.enabled && (!before?.enabled || commandLine(before) !== commandLine(hook));
    });
    if (newlyEnabled.length > 0) {
      const lines = newlyEnabled.map((hook) => `• ${hook.name}: ${commandLine(hook)}`).join("\n");
      if (!window.confirm(t.confirmEnable(lines))) return;
    }
    try {
      const next = await invoke<Hook[]>("ide_hooks_save", { input: { workspacePath, hooks } });
      setHooks(next);
      setSaved(next);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  };

  const dirty = JSON.stringify(hooks) !== JSON.stringify(saved);

  return (
    <>
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h1 className="settings-pane__title">{t.title}</h1>
          <p className="settings-pane__subtitle">
            {t.subtitle}
          </p>
        </div>
        <div className="settings-pane__actions">
          <button type="button" className="settings-pane__btn" onClick={add}>{t.addHook}</button>
          <button type="button" className="settings-pane__btn" onClick={() => void save()} disabled={!dirty}>{t.save}</button>
        </div>
      </header>
      <div className="settings-pane__body">
        {error && <p role="alert">{error}</p>}
        {hooks.length === 0 && <p>{t.none}</p>}
        {hooks.map((hook, index) => (
          <fieldset key={hook.id} className="ide-hook">
            <div className="ide-hook__row">
              <input value={hook.name} onChange={(e) => update(hook.id, { name: e.target.value })} aria-label={t.name} />
              <select value={hook.event} onChange={(e) => update(hook.id, { event: e.target.value as HookEvent })} aria-label={t.event}>
                {(Object.keys(EVENT_LABEL) as HookEvent[]).map((event) => (
                  <option key={event} value={event}>{EVENT_LABEL[event]}</option>
                ))}
              </select>
            </div>
            <div className="ide-hook__row">
              <input value={hook.program} placeholder={t.commandPlaceholder} onChange={(e) => update(hook.id, { program: e.target.value })} aria-label={t.command} />
              <input
                type="number"
                min={1}
                max={600}
                value={hook.timeoutSecs}
                onChange={(e) => update(hook.id, { timeoutSecs: Number(e.target.value) })}
                aria-label={t.timeoutLabel}
                title={t.timeoutTitle}
              />
            </div>
            <textarea
              rows={Math.max(2, hook.args.length)}
              value={hook.args.join("\n")}
              placeholder={t.argsPlaceholder}
              onChange={(e) => update(hook.id, { args: e.target.value === "" ? [] : e.target.value.split("\n") })}
              aria-label={t.arguments}
            />
            <div className="ide-hook__row">
              <label>
                <input type="checkbox" checked={hook.enabled} onChange={(e) => update(hook.id, { enabled: e.target.checked })} /> {t.enabled}
              </label>
              <button type="button" className="settings-pane__btn" disabled={index === 0} onClick={() => setHooks((l) => { const c = [...l]; [c[index - 1], c[index]] = [c[index], c[index - 1]]; return c; })}>{t.up}</button>
              <button type="button" className="settings-pane__btn" onClick={() => setHooks((l) => l.filter((h) => h.id !== hook.id))}>{t.remove}</button>
            </div>
          </fieldset>
        ))}
        <h2>{t.recentRuns}</h2>
        {runs.length === 0 && <p>{t.noRuns}</p>}
        {runs.map((run) => (
          <details key={run.id} className="ide-hook__run" data-status={run.status}>
            <summary>
              {run.hookName} · {run.status}
              {run.exitCode != null ? t.exit(run.exitCode) : ""} · {run.durationMs} ms
              {run.status === "running" && (
                <button type="button" className="settings-pane__btn" onClick={(e) => { e.preventDefault(); void invoke("ide_hooks_cancel", { input: { workspacePath, runId: run.id } }); }}>{t.cancel}</button>
              )}
            </summary>
            {run.error && <p role="alert">{run.error}</p>}
            <pre>{run.output || t.noOutput}</pre>
          </details>
        ))}
      </div>
    </>
  );
}
