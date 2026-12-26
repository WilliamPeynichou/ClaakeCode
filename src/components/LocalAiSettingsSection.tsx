import { useCallback, useEffect, useState, type FormEvent } from "react";
import { Icon } from "@iconify/react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import { useLanguage, useT } from "../lib/i18n";
import {
  RLM_MIN_CONTEXT,
  firstAnswer,
  gigabytes,
  memoryGigabytes,
  type LocalAiDownload,
  type LocalAiMeasure,
  type LocalAiRow,
  type LocalAiState,
  type LocalAiSuggestion,
} from "../lib/localAi";
import "../styles/local-ai.css";

const GET_OLLAMA = "https://ollama.com/download";
const LIBRARY = "https://ollama.com/search?c=tools";

/** `simple`: in Claake Taff, without the words of the programmers. */
export function LocalAiSettingsSection({ simple = false }: { simple?: boolean }) {
  const t = useT().sections.localAi;
  const lang = useLanguage();
  const [state, setState] = useState<LocalAiState | null>(null);
  const [suggestions, setSuggestions] = useState<LocalAiSuggestion[]>([]);
  const [download, setDownload] = useState<LocalAiDownload | null>(null);
  /** The action that runs: its name, then the model. */
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const next = await api.localAi();
      setState(next);
      setDownload(next.download ?? null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    void api.localAiSuggestions().then(setSuggestions, () => {});
    const onFocus = () => void refresh(); // Ollama may have been installed or opened meanwhile.
    window.addEventListener("focus", onFocus);
    const progress = listen<LocalAiDownload | null>("local-ai-progress", (event) => {
      if (event.payload) setDownload(event.payload);
      else void refresh();
    });
    const changed = listen("local-ai-changed", () => {
      window.dispatchEvent(new CustomEvent("claakecode:providers-changed"));
      void refresh();
    });
    return () => {
      window.removeEventListener("focus", onFocus);
      void progress.then((stop) => stop());
      void changed.then((stop) => stop());
    };
  }, [refresh]);

  const act = async (name: string, action: () => Promise<void>) => {
    setBusy(name);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
    setBusy(null);
    await refresh();
  };

  // Can last an hour: the rest of the screen stays usable.
  const add = async (name: string) => {
    setError(null);
    setDownload({ name, received: 0, total: 0 });
    try {
      await api.addLocalModel(name);
    } catch (e) {
      setError(String(e));
    }
    await refresh();
  };

  const running = state?.ollama === "running";
  const installed = new Set(state?.models.map((model) => model.name));
  const advised = suggestions.filter((suggestion) => !installed.has(suggestion.name));

  return (
    <>
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h1 className="settings-pane__title">{t.title}</h1>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
        {running && (
          <span className="settings-pane__chip" data-tone="ok">
            <span className="settings-pane__chip-dot" />
            {t.running(state.version ?? "")}
          </span>
        )}
      </header>
      <div className="settings-pane__body local-ai">
        {error && <p className="local-ai__error" role="alert">{error}</p>}

        {state && !running && (
          <section className="local-ai__card">
            <h2>{t[state.ollama === "missing" ? "missing" : "stopped"]}</h2>
            <p>{state.ollama === "missing" ? t.missingText : t.stoppedText}</p>
            {state.ollama === "missing" ? (
              <a className="settings-pane__btn" data-primary="true" href={GET_OLLAMA}>{t.getOllama}</a>
            ) : (
              <button type="button" className="settings-pane__btn" data-primary="true" disabled={busy === "open"} onClick={() => void act("open", () => api.openOllama())}>
                {busy === "open" ? t.opening : t.open}
              </button>
            )}
          </section>
        )}

        {state && <Machine state={state} />}

        {state && (state.models.length > 0 || running) && (
          <section className="local-ai__block">
            <h2>{t.models}</h2>
            {state.models.length === 0 && <p className="local-ai__quiet">{t.noModel}</p>}
            <ul className="local-ai__models">
              {state.models.map((model) => (
                <Model
                  key={model.name}
                  model={model}
                  card={Boolean(state.machine.graphics)}
                  simple={simple}
                  running={running}
                  busy={busy}
                  act={act}
                />
              ))}
            </ul>
          </section>
        )}

        {running && (
          <section className="local-ai__block">
            <h2>{advised.length > 0 && !download ? t.suggested : t.add}</h2>
            {download ? (
              <Progress download={download} />
            ) : (
              <>
                {advised.length > 0 && (
                  <ul className="local-ai__models">
                    {advised.map((suggestion) => {
                      const disk = state.machine.freeDiskBytes ?? Infinity;
                      const refusal = suggestion.memoryBytes > state.most ? t.tooBig : suggestion.downloadBytes > disk ? t.noDisk : null;
                      return (
                        <li key={suggestion.name} className="local-ai__model" data-off={refusal ? "" : undefined}>
                          <div className="local-ai__line">
                            <span className="local-ai__name">
                              <strong>{suggestion.label}</strong>
                              <small>{suggestion.uses.map((use) => t.goodFor[use]).join(", ")} · {t.size(gigabytes(suggestion.downloadBytes, lang))}{!refusal && suggestion.memoryBytes > state.room && ` · ${t.beyondCard}`}</small>
                            </span>
                            {refusal ? (
                              <small>{refusal}</small>
                            ) : (
                              <button type="button" className="settings-pane__btn" onClick={() => void add(suggestion.name)}>{t.download}</button>
                            )}
                          </div>
                        </li>
                      );
                    })}
                  </ul>
                )}
                <AddByName onAdd={(name) => void add(name)} />
              </>
            )}
          </section>
        )}
      </div>
    </>
  );
}

function Machine({ state }: { state: LocalAiState }) {
  const t = useT().sections.localAi;
  const lang = useLanguage();
  const { chip, memoryBytes, graphics, freeDiskBytes } = state.machine;
  const facts = [
    chip,
    t.memory(memoryGigabytes(memoryBytes, lang)),
    graphics?.shared ? null : graphics ? t.card(graphics.name, memoryGigabytes(graphics.memoryBytes, lang)) : t.noCard,
    freeDiskBytes == null ? null : t.freeDisk(gigabytes(freeDiskBytes, lang)),
  ];
  return (
    <section className="local-ai__block">
      <h2>{t.machine}</h2>
      <p>{facts.filter(Boolean).join(" · ")}</p>
      <p className="local-ai__quiet">
        {(graphics && !graphics.shared ? t.roomOnCard : t.room)(memoryGigabytes(state.room, lang))}
        {!graphics && ` ${t.slowChip}`}
      </p>
    </section>
  );
}

function Model({ model, card, simple, running, busy, act }: {
  model: LocalAiRow;
  card: boolean;
  simple: boolean;
  running: boolean;
  busy: string | null;
  act: (name: string, action: () => Promise<void>) => Promise<void>;
}) {
  const t = useT().sections.localAi;
  const common = useT().common;
  const lang = useLanguage();
  const [removing, setRemoving] = useState(false);
  const { name, contextWindow, measure } = model;
  const used = contextWindow !== null;
  const locked = !running || busy !== null;
  const facts = [simple ? null : model.parameters, t.size(gigabytes(model.sizeBytes, lang))];
  return (
    <li className="local-ai__model" data-used={used ? "" : undefined}>
      <div className="local-ai__line">
        <span className="local-ai__name">
          <strong>{name.replace(/:latest$/, "")}</strong>
          <small>{facts.filter(Boolean).join(" · ")}</small>
        </span>
        {model.fitsClaake && (
          <button
            type="button"
            className="settings-pane__btn"
            data-primary={used ? undefined : "true"}
            disabled={locked}
            onClick={() => void act(`use ${name}`, () => (used ? api.stopUsingLocalModel(name) : api.useLocalModel(name)))}
          >
            {used ? t.stopUsing : t.use}
          </button>
        )}
        <button type="button" className="local-ai__trash" disabled={locked} aria-label={t.remove(name)} title={t.remove(name)} onClick={() => setRemoving(true)}>
          <Icon icon="solar:trash-bin-trash-linear" width={14} height={14} />
        </button>
      </div>
      {removing && (
        <div className="local-ai__line" role="alertdialog" aria-label={t.remove(name)}>
          <span className="local-ai__name">{t.removeAsk(gigabytes(model.sizeBytes, lang))}</span>
          <button type="button" className="settings-pane__btn" onClick={() => setRemoving(false)}>{common.cancel}</button>
          <button type="button" className="settings-pane__btn" data-tone="danger" disabled={locked} onClick={() => void act(`delete ${name}`, () => api.deleteLocalModel(name))}>
            {t.removeConfirm}
          </button>
        </div>
      )}
      {!model.fitsClaake && <p className="local-ai__quiet">{model.supportsTools ? t.tooShort : t.noTools}</p>}
      {used && !simple && model.contexts.length > 1 && (
        <label className="local-ai__length">
          <span>{t.length}</span>
          <select value={contextWindow} disabled={locked} onChange={(event) => void act(`use ${name}`, () => api.useLocalModel(name, Number(event.target.value)))}>
            {model.contexts.map(({ tokens, memoryBytes }) => (
              <option key={tokens} value={tokens}>{t.lengthOption(((tokens / 1024) * 1000).toLocaleString(lang === "fr" ? "fr-FR" : "en-US"), memoryGigabytes(memoryBytes, lang))}</option>
            ))}
          </select>
        </label>
      )}
      {used && measure && <Speed measure={measure} context={contextWindow} card={card} simple={simple} />}
      {used && (
        <button type="button" className="settings-pane__btn local-ai__test" title={t.testHint} disabled={locked} onClick={() => void act(`test ${name}`, () => api.measureLocalModel(name))}>
          {busy === `test ${name}` ? t.testing : measure ? t.testAgain : t.test}
        </button>
      )}
    </li>
  );
}

function Speed({ measure, context, card, simple }: { measure: LocalAiMeasure; context: number; card: boolean; simple: boolean }) {
  const t = useT().sections.localAi;
  const lang = useLanguage();
  const uses = simple ? (["work"] as const) : (["questions", "work", "rlm"] as const);
  const duration = (seconds: number) => (seconds < 90 ? t.seconds(Math.max(1, Math.round(seconds))) : t.minutes(Math.round(seconds / 60)));
  const onCard = Math.round(measure.onGraphics * 100);
  return (
    <div className="local-ai__speed">
      <ul>
        {uses.map((use) => {
          const { seconds, pace } = firstAnswer(measure, use);
          const short = use === "rlm" && context < RLM_MIN_CONTEXT;
          return (
            <li key={use} className="local-ai__line" data-pace={short ? undefined : pace}>
              <span className="local-ai__name">
                {simple ? t.firstAnswer : t.uses[use]}
                <small>{short ? t.rlmTooShort : Number.isFinite(seconds) && t.wait(duration(seconds))}</small>
              </span>
              {!short && <strong>{t.paces[pace]}</strong>}
            </li>
          );
        })}
      </ul>
      {!simple && <p className="local-ai__quiet">{t.after(measure.writePerSecond.toLocaleString(lang === "fr" ? "fr-FR" : "en-US", { maximumFractionDigits: 0 }))}</p>}
      {!measure.usesTools && <p className="local-ai__warning">{t.failedTool}</p>}
      {card && onCard < 99 && <p className="local-ai__quiet">{t.partCard(onCard)}</p>}
    </div>
  );
}

function Progress({ download }: { download: LocalAiDownload }) {
  const t = useT().sections.localAi;
  const lang = useLanguage();
  const part = download.total > 0 ? download.received / download.total : 0;
  return (
    <div className="local-ai__download">
      <div className="local-ai__line">
        <span className="local-ai__name">
          <strong>{t.downloading(download.name)}</strong>
          <small>{download.total > 0 ? t.progress(Math.floor(part * 100), gigabytes(download.received, lang), gigabytes(download.total, lang)) : t.starting}</small>
        </span>
        <button type="button" className="settings-pane__btn" onClick={() => void api.stopLocalDownload()}>{t.stop}</button>
      </div>
      <progress value={part} max={1} aria-label={t.downloading(download.name)} />
    </div>
  );
}

function AddByName({ onAdd }: { onAdd: (name: string) => void }) {
  const t = useT().sections.localAi;
  const [name, setName] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (name.trim()) onAdd(name.trim());
  };
  return (
    <form className="local-ai__add" onSubmit={submit}>
      <input type="text" value={name} placeholder={t.addHint} aria-label={t.addHint} spellCheck={false} autoCapitalize="off" autoCorrect="off" onChange={(event) => setName(event.target.value)} />
      <button type="submit" className="settings-pane__btn" data-primary="true" disabled={!name.trim()}>{t.download}</button>
      <a href={LIBRARY}>{t.library}</a>
    </form>
  );
}
