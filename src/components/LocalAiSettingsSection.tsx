import { useCallback, useEffect, useState, type FormEvent } from "react";
import { Icon } from "@iconify/react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import { useLanguage, useT } from "../lib/i18n";
import {
  HEAVY_WITHOUT_CARD,
  RLM_MIN_CONTEXT,
  firstAnswer,
  gigabytes,
  memoryGigabytes,
  type LocalAiDownload,
  type LocalAiEngine,
  type LocalAiMeasure,
  type LocalAiRow,
  type LocalAiState,
  type LocalAiSuggestion,
  type LocalEngine,
} from "../lib/localAi";
import "../styles/local-ai.css";

const GET_OLLAMA = "https://ollama.com/download";
const LIBRARIES = {
  // The list of the makers of the engine: anyone can publish on the site.
  local: "https://huggingface.co/ggml-org/models",
  ollama: "https://ollama.com/search?c=tools",
};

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
  const add = async (engine: LocalEngine, name: string) => {
    setError(null);
    setDownload({ engine, name, received: 0, total: 0 });
    try {
      await api.addLocalModel(engine, name);
    } catch (e) {
      setError(String(e));
    }
    await refresh();
  };

  const models = (id: LocalEngine, engine: LocalAiEngine, tooMuch: number) => (
    <Models engine={engine} id={id} most={tooMuch} card={Boolean(state?.machine.graphics)} simple={simple} busy={busy} act={act} add={download ? null : add} />
  );
  const progress = (id: LocalEngine) => download?.engine === id && <Progress download={download} />;

  return (
    <>
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h1 className="settings-pane__title">{t.title}</h1>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
      </header>
      <div className="settings-pane__body local-ai">
        {error && <p className="local-ai__error" role="alert">{error}</p>}
        {state && (
          <>
            <Machine state={state} />
            {state.local.state !== "missing" && (
              <section className="local-ai__block">
                <h2>{t.models}</h2>
                {state.local.state === "stopped" && <p className="local-ai__warning">{t.noEngine}</p>}
                {models("local", state.local, state.most)}
                {progress("local")}
                {state.local.state === "running" && !download && (
                  <Advice state={state} suggestions={suggestions} simple={simple} onAdd={(name) => void add("local", name)} />
                )}
              </section>
            )}
            {!(simple && state.ollama.state === "missing") && (
              <section className="local-ai__block">
                <div className="local-ai__line">
                  <h2>{t.ollama}</h2>
                  {state.ollama.state === "running" && (
                    <span className="settings-pane__chip" data-tone="ok">
                      <span className="settings-pane__chip-dot" />
                      {t.running(state.ollama.version ?? "")}
                    </span>
                  )}
                </div>
                {state.ollama.state === "missing" && (
                  <p className="local-ai__quiet">{t.ollamaText} <a href={GET_OLLAMA}>{t.getOllama}</a></p>
                )}
                {state.ollama.state === "stopped" && (
                  <div className="local-ai__card">
                    <strong>{t.stopped}</strong>
                    <p>{t.stoppedText}</p>
                    <button type="button" className="settings-pane__btn" data-primary="true" disabled={busy === "open"} onClick={() => void act("open", () => api.openOllama())}>
                      {busy === "open" ? t.opening : t.open}
                    </button>
                  </div>
                )}
                {models("ollama", state.ollama, Infinity)}
                {progress("ollama")}
                {state.ollama.state === "running" && !download && <AddByName engine="ollama" onAdd={(name) => void add("ollama", name)} />}
              </section>
            )}
          </>
        )}
      </div>
    </>
  );
}

type Act = (name: string, action: () => Promise<void>) => Promise<void>;

function Models({ id, engine, most, card, simple, busy, act, add }: {
  id: LocalEngine;
  engine: LocalAiEngine;
  /** Memory that no conversation may go beyond. */
  most: number;
  card: boolean;
  simple: boolean;
  busy: string | null;
  act: Act;
  /** Null during a download: there is one at a time. */
  add: ((engine: LocalEngine, name: string) => void) | null;
}) {
  const t = useT().sections.localAi;
  if (engine.models.length + engine.unfinished.length === 0) {
    return engine.state === "running" && add ? <p className="local-ai__quiet">{t.noModel}</p> : null;
  }
  return (
    <ul className="local-ai__models">
      {engine.models.map((model) => (
        <Model key={model.name} id={id} model={model} most={most} card={card} simple={simple} running={engine.state === "running"} busy={busy} act={act} />
      ))}
      {add && engine.unfinished.map((name) => (
        <li key={name} className="local-ai__model">
          <div className="local-ai__line">
            <span className="local-ai__name">
              <strong>{name}</strong>
              <small>{t.unfinished}</small>
            </span>
            <button type="button" className="settings-pane__btn" data-primary="true" disabled={busy !== null} onClick={() => add(id, name)}>{t.resume}</button>
            <Trash label={t.remove(name)} disabled={busy !== null} onPress={() => void act(`delete ${name}`, () => api.deleteLocalModel(id, name))} />
          </div>
        </li>
      ))}
    </ul>
  );
}

/** The models that Claake advises, then any other one. */
function Advice({ state, suggestions, simple, onAdd }: { state: LocalAiState; suggestions: LocalAiSuggestion[]; simple: boolean; onAdd: (name: string) => void }) {
  const t = useT().sections.localAi;
  const lang = useLanguage();
  const [another, setAnother] = useState(false);
  const here = new Set([...state.local.models.map((model) => model.name), ...state.local.unfinished]);
  const advised = suggestions.filter((suggestion) => !here.has(suggestion.name));
  return (
    <>
      {advised.length > 0 && (
        <>
          <h3>{t.suggested}</h3>
          <ul className="local-ai__models">
            {advised.map((suggestion) => {
              const disk = state.machine.freeDiskBytes ?? Infinity;
              const refusal = suggestion.memoryBytes > state.most ? t.tooBig : suggestion.downloadBytes > disk ? t.noDisk : null;
              const slow = suggestion.memoryBytes > state.room ? t.beyondCard : !state.machine.graphics && suggestion.downloadBytes > HEAVY_WITHOUT_CARD ? t.withoutCard : null;
              const facts = [suggestion.uses.map((use) => t.goodFor[use]).join(", "), t.size(gigabytes(suggestion.downloadBytes, lang)), refusal ? null : slow];
              return (
                <li key={suggestion.name} className="local-ai__model" data-off={refusal ? "" : undefined}>
                  <div className="local-ai__line">
                    <span className="local-ai__name">
                      <strong>{suggestion.label}</strong>
                      <small>{facts.filter(Boolean).join(" · ")}</small>
                    </span>
                    {refusal ? (
                      <small>{refusal}</small>
                    ) : (
                      <button type="button" className="settings-pane__btn" onClick={() => onAdd(suggestion.name)}>{t.download}</button>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
        </>
      )}
      {another || (!simple && advised.length === 0) ? (
        <AddByName engine="local" onAdd={onAdd} />
      ) : (
        <button type="button" className="local-ai__another" onClick={() => setAnother(true)}>{t.another}</button>
      )}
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

function Trash({ label, disabled, onPress }: { label: string; disabled: boolean; onPress: () => void }) {
  return (
    <button type="button" className="local-ai__trash" disabled={disabled} aria-label={label} title={label} onClick={onPress}>
      <Icon icon="solar:trash-bin-trash-linear" width={14} height={14} />
    </button>
  );
}

function Model({ id, model, most, card, simple, running, busy, act }: {
  id: LocalEngine;
  model: LocalAiRow;
  most: number;
  card: boolean;
  simple: boolean;
  running: boolean;
  busy: string | null;
  act: Act;
}) {
  const t = useT().sections.localAi;
  const common = useT().common;
  const lang = useLanguage();
  const [removing, setRemoving] = useState(false);
  const { name, label, contextWindow, measure } = model;
  const used = contextWindow !== null;
  const locked = !running || busy !== null;
  const size = model.sizeBytes ? gigabytes(model.sizeBytes, lang) : null;
  const facts = [simple ? null : model.parameters, size && t.size(size)];
  return (
    <li className="local-ai__model" data-used={used ? "" : undefined}>
      <div className="local-ai__line">
        <span className="local-ai__name">
          <strong title={name}>{label}</strong>
          <small>{facts.filter(Boolean).join(" · ")}</small>
        </span>
        {model.fitsClaake && (
          <button
            type="button"
            className="settings-pane__btn"
            data-primary={used ? undefined : "true"}
            disabled={locked}
            onClick={() => void act(`use ${name}`, () => (used ? api.stopUsingLocalModel(id, name) : api.useLocalModel(id, name)))}
          >
            {used ? t.stopUsing : busy === `use ${name}` ? t.starting : t.use}
          </button>
        )}
        <Trash label={t.remove(label)} disabled={locked} onPress={() => setRemoving(true)} />
      </div>
      {removing && (
        <div className="local-ai__line" role="alertdialog" aria-label={t.remove(label)}>
          <span className="local-ai__name">{size ? t.removeAsk(size) : `${t.remove(label)} ?`}</span>
          <button type="button" className="settings-pane__btn" onClick={() => setRemoving(false)}>{common.cancel}</button>
          <button type="button" className="settings-pane__btn" data-tone="danger" disabled={locked} onClick={() => void act(`delete ${name}`, () => api.deleteLocalModel(id, name))}>
            {t.removeConfirm}
          </button>
        </div>
      )}
      {!model.fitsClaake && <p className="local-ai__quiet">{size === null ? t.unreadable : model.supportsTools ? t.tooShort : t.noTools}</p>}
      {used && !simple && model.contexts.length > 1 && (
        <label className="local-ai__length">
          <span>{t.length}</span>
          <select value={contextWindow} disabled={locked} onChange={(event) => void act(`use ${name}`, () => api.useLocalModel(id, name, Number(event.target.value)))}>
            {model.contexts.map(({ tokens, memoryBytes }) => (
              <option key={tokens} value={tokens} disabled={memoryBytes > most && tokens !== contextWindow}>{t.lengthOption(((tokens / 1024) * 1000).toLocaleString(lang === "fr" ? "fr-FR" : "en-US"), memoryGigabytes(memoryBytes, lang))}</option>
            ))}
          </select>
        </label>
      )}
      {used && measure && <Speed measure={measure} context={contextWindow} card={card} simple={simple} />}
      {used && (
        <button type="button" className="settings-pane__btn local-ai__test" title={t.testHint} disabled={locked} onClick={() => void act(`test ${name}`, () => api.measureLocalModel(id, name))}>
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
  // Once it is here, the engine of Claake starts it to know it.
  const ready = part >= 1;
  return (
    <div className="local-ai__download">
      <div className="local-ai__line">
        <span className="local-ai__name">
          <strong>{t.downloading(download.name)}</strong>
          <small>{download.total > 0 && !ready ? t.progress(Math.floor(part * 100), gigabytes(download.received, lang), gigabytes(download.total, lang)) : t.starting}</small>
        </span>
        {!ready && <button type="button" className="settings-pane__btn" onClick={() => void api.stopLocalDownload()}>{t.stop}</button>}
      </div>
      <progress value={part} max={1} aria-label={t.downloading(download.name)} />
    </div>
  );
}

function AddByName({ engine, onAdd }: { engine: LocalEngine; onAdd: (name: string) => void }) {
  const t = useT().sections.localAi;
  const [name, setName] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (name.trim()) onAdd(name.trim());
  };
  return (
    <form className="local-ai__add" onSubmit={submit}>
      <input type="text" value={name} placeholder={t.addHint[engine]} aria-label={t.addHint[engine]} spellCheck={false} autoCapitalize="off" autoCorrect="off" onChange={(event) => setName(event.target.value)} />
      <button type="submit" className="settings-pane__btn" data-primary="true" disabled={!name.trim()}>{t.download}</button>
      <a href={LIBRARIES[engine]}>{t.library[engine]}</a>
    </form>
  );
}
