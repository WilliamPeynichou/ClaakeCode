import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { api, type PythonRuntimeStatus, type RlmMemoryEntry } from "../lib/ipc";
import { LessonsSection } from "./LessonsSection";
import { messages, useT } from "../lib/i18n";

function formatBytes(bytes: number) {
  const t = messages().sections.python;
  if (bytes < 1024 * 1024) return t.bytesKb(Math.round(bytes / 1024));
  return t.bytesMb((bytes / (1024 * 1024)).toFixed(1));
}

/**
 * What the RLM agent has learned and saved (Prime's persisted harness): readable, editable and
 * deletable here. Variables Python are volatile; these entries survive restarts and new chats.
 */
function RlmMemoryList() {
  const t = useT().sections.python;
  const KIND_LABEL: Record<RlmMemoryEntry["kind"], string> = {
    memory: t.kindMemory,
    skill: t.kindSkill,
    prompt: t.kindPrompt,
    subagent: t.kindSubagent,
  };
  const [entries, setEntries] = useState<RlmMemoryEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [scope, setScope] = useState("all");
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState({ title: "", content: "" });
  const [confirming, setConfirming] = useState<string | null>(null);
  const keyOf = (e: RlmMemoryEntry) => `${e.scope}|${e.kind}|${e.id}`;

  const load = useCallback(async () => {
    try {
      setEntries(await api.listRlmMemories());
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  const scopes = Array.from(new Map((entries ?? []).map((e) => [e.scope, e.scopeLabel])).entries());
  const shown = (entries ?? []).filter((e) => scope === "all" || e.scope === scope);

  const save = async (e: RlmMemoryEntry) => {
    try {
      await api.editRlmMemory({ scope: e.scope, kind: e.kind, id: e.id, ...draft });
      setEditing(null);
      await load();
    } catch (err) {
      setError(String(err));
    }
  };
  const remove = async (e: RlmMemoryEntry) => {
    try {
      await api.deleteRlmMemory({ scope: e.scope, kind: e.kind, id: e.id });
      setConfirming(null);
      await load();
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <section className="python-runtime__packages rlm-memory" aria-labelledby="rlm-memory-title">
      <div className="python-runtime__packages-head">
        <h2 id="rlm-memory-title">{t.memoryTitle(shown.length)}</h2>
        <div className="rlm-memory__tools">
          <select value={scope} onChange={(e) => setScope(e.target.value)} aria-label={t.scope}>
            <option value="all">{t.allScopes}</option>
            {scopes.map(([id, label]) => (
              <option key={id} value={id}>
                {id === "global" ? t.scopeGlobal : t.scopeChat(label)}
              </option>
            ))}
          </select>
          <button type="button" className="settings-pane__btn" onClick={() => void load()}>
            <Icon icon="solar:refresh-linear" width={13} height={13} />
            <span>{t.reload}</span>
          </button>
        </div>
      </div>
      <p className="python-runtime__muted">
        {t.memoryIntro}
      </p>
      {error && <p className="python-runtime__error" role="alert">{error}</p>}
      {entries && shown.length === 0 && (
        <p className="python-runtime__muted">{t.memoryEmpty}</p>
      )}
      <ul className="rlm-memory__list">
        {shown.map((e) => {
          const key = keyOf(e);
          const isEditing = editing === key;
          return (
            <li key={key} className="rlm-memory__item">
              <div className="rlm-memory__meta">
                <span className="rlm-memory__badge">{KIND_LABEL[e.kind]}</span>
                <span className="rlm-memory__badge" data-scope={e.scope === "global" ? "global" : "chat"}>
                  {e.scope === "global" ? t.scopeGlobal : t.scopeChat(e.scopeLabel)}
                </span>
                <span className="python-runtime__muted">
                  {e.source === "user" ? t.editedByYou : e.source || t.agent} ·{" "}
                  {e.updatedAt ? new Date(e.updatedAt).toLocaleString() : "—"} · v{e.version}
                </span>
              </div>
              {isEditing ? (
                <div className="rlm-memory__edit">
                  <input
                    value={draft.title}
                    onChange={(ev) => setDraft({ ...draft, title: ev.target.value })}
                    aria-label={t.titleField}
                  />
                  <textarea
                    rows={5}
                    value={draft.content}
                    onChange={(ev) => setDraft({ ...draft, content: ev.target.value })}
                    aria-label={t.contentField}
                  />
                  <div className="rlm-memory__row">
                    <button type="button" className="settings-pane__btn" onClick={() => void save(e)}>
                      {t.save}
                    </button>
                    <button type="button" className="settings-pane__btn" onClick={() => setEditing(null)}>
                      {t.cancel}
                    </button>
                  </div>
                </div>
              ) : (
                <>
                  <strong className="rlm-memory__title">{e.title}</strong>
                  <p className="rlm-memory__content">{e.content}</p>
                  <div className="rlm-memory__row">
                    <button
                      type="button"
                      className="settings-pane__btn"
                      onClick={() => {
                        setEditing(key);
                        setDraft({ title: e.title, content: e.content });
                      }}
                    >
                      {t.edit}
                    </button>
                    {confirming === key ? (
                      <>
                        <button type="button" className="settings-pane__btn" onClick={() => void remove(e)}>
                          {t.confirmDelete}
                        </button>
                        <button type="button" className="settings-pane__btn" onClick={() => setConfirming(null)}>
                          {t.cancel}
                        </button>
                      </>
                    ) : (
                      <>
                      <button
                        type="button"
                        className="settings-pane__btn"
                        title={t.proposeTitle}
                        onClick={() =>
                          void api.importPrimeMemory(e.title, e.content).then(
                            () => setError(null),
                            (err) => setError(String(err)),
                          )
                        }
                      >
                        {t.propose}
                      </button>
                      <button type="button" className="settings-pane__btn" onClick={() => setConfirming(key)}>
                        {t.delete}
                      </button>
                      </>
                    )}
                  </div>
                </>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/**
 * Settings view of the persistent Python environment. A single engine backs it: Prime's kernel,
 * used by the RLM chat (and later by Auto Compute). Read-only except restart.
 */
/** Global "Apprentissage et rappel Claake" switch (D1). Always shown, even if the runtime status fails. */
function LearningToggle() {
  const t = useT().sections.python;
  const [learning, setLearning] = useState(true);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void api.getLearningEnabled().then(setLearning).catch((err) => setError(String(err)));
  }, []);
  const toggle = async (enabled: boolean) => {
    setLearning(enabled);
    try {
      await api.setLearningEnabled(enabled);
      setError(null);
    } catch (err) {
      setLearning(!enabled);
      setError(String(err));
    }
  };
  return (
    <section className="python-runtime__packages" aria-labelledby="rlm-learning-title">
      <h2 id="rlm-learning-title">
        <label>
          <input type="checkbox" checked={learning} onChange={(e) => void toggle(e.target.checked)} />{" "}
          {t.learningToggle}
        </label>
      </h2>
      <p className="python-runtime__muted">
        {t.learningHint}
      </p>
      {error && <p className="python-runtime__error" role="alert">{error}</p>}
    </section>
  );
}

export function PythonRuntimeSection() {
  const t = useT().sections.python;
  const [status, setStatus] = useState<PythonRuntimeStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [filter, setFilter] = useState("");

  const refresh = useCallback(async () => {
    try {
      setStatus(await api.getPythonRuntimeStatus());
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 5000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const restart = async () => {
    setBusy(true);
    try {
      await api.restartPythonRuntime();
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const env = status?.env;
  const packages = (env?.packages ?? []).filter((p) =>
    p.name.toLowerCase().includes(filter.trim().toLowerCase()),
  );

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
          <button
            type="button"
            className="settings-pane__btn"
            onClick={() => void refresh()}
            disabled={busy}
          >
            <Icon icon="solar:refresh-linear" width={13} height={13} />
            <span>{t.refresh}</span>
          </button>
          <button
            type="button"
            className="settings-pane__btn"
            onClick={() => void restart()}
            disabled={busy || !status?.running}
            title={t.restartTitle}
          >
            <Icon icon="solar:restart-linear" width={13} height={13} />
            <span>{t.restart}</span>
          </button>
        </div>
      </header>
      <div className="settings-pane__body python-runtime">
        {error && <p className="python-runtime__error" role="alert">{error}</p>}
        <LearningToggle />
        <LessonsSection />
        {!status ? (
          <p className="python-runtime__muted">{t.loading}</p>
        ) : (
          <>
            <dl className="python-runtime__grid">
              <dt>{t.engine}</dt>
              <dd>
                <span className="python-runtime__dot" data-on={status.running ? "true" : "false"} />
                {status.running ? t.running : t.stopped}
              </dd>
              <dt>{t.activeSessions}</dt>
              <dd>{status.activeSessions}</dd>
              <dt>{t.python}</dt>
              <dd>{env?.installed ? env.pythonVersion ?? t.unknown : t.notInstalled}</dd>
              <dt>{t.size}</dt>
              <dd>{env?.installed ? formatBytes(env.sizeBytes) : "—"}</dd>
              <dt>{t.location}</dt>
              <dd>
                <code>{env?.venvPath}</code>
              </dd>
              <dt>{t.providers}</dt>
              <dd>{status.connectedProviders.length ? status.connectedProviders.join(", ") : "—"}</dd>
            </dl>
            <p className="python-runtime__muted">
              {t.localExec}
            </p>
            <RlmMemoryList />
            <div className="python-runtime__packages">
              <div className="python-runtime__packages-head">
                <h2>{t.packages(env?.packages.length ?? 0)}</h2>
                <input
                  type="search"
                  placeholder={t.filterPlaceholder}
                  value={filter}
                  onChange={(e) => setFilter(e.target.value)}
                  aria-label={t.filterLabel}
                />
              </div>
              {env?.installed ? (
                <ul>
                  {packages.map((p) => (
                    <li key={p.name}>
                      <span>{p.name}</span>
                      <span className="python-runtime__muted">{p.version}</span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="python-runtime__muted">
                  {t.envHint}
                </p>
              )}
            </div>
          </>
        )}
      </div>
    </>
  );
}
