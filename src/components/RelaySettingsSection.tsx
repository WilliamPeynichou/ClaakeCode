import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import { useLanguage, useT } from "../lib/i18n";
import { modelIdFromRef, modelRefFromId, runsHere, type ModelEntry } from "../lib/models";
import { lapse, summarize, wordsOf, type RelayChoice, type RelayModel, type RelayReply, type RelayResult, type RelayRule, type RelaySettings } from "../lib/relay";
import type { ConversationEventPayload } from "../types";
import "../styles/local-ai.css";
import "../styles/relay.css";

const EARLIER = [0, 2, 4, 8];
const PATIENCE = [10, 30, 60, 120, 300];
const SHOWN_TRIALS = 8;

type Side = { model: RelayModel; text: string; reply?: RelayReply; error?: string };

/** `models`: those of the chat, on this computer or online. */
export function RelaySettingsSection({ workspacePath, models, onOpenLocalAi }: { workspacePath: string; models: readonly ModelEntry[]; onOpenLocalAi: () => void }) {
  const t = useT().sections.relay;
  const [saved, setSaved] = useState<RelaySettings | null | undefined>(undefined);
  const [results, setResults] = useState<RelayResult[]>([]);
  const [error, setError] = useState<string | null>(null);
  const small = models.filter((model) => runsHere(model.provider));
  const first = small[0] && modelRefFromId(small[0].value);

  const refresh = useCallback(() => void api.relayResults().then(setResults, (e) => setError(String(e))), []);
  useEffect(() => {
    void api.relaySettings().then(setSaved, (e) => setError(String(e)));
    refresh();
    // The chat, next to the settings, adds its own.
    const finished = listen<ConversationEventPayload>("agent-event", ({ payload }) => payload.event.type === "turn_finished" && refresh());
    return () => void finished.then((stop) => stop());
  }, [refresh]);

  // Until the user changes something, nothing is saved: these are the ones of the current language.
  const suggested: RelaySettings | undefined = first && {
    on: false,
    rules: t.defaults.rules.map((rule) => ({ ...rule, on: true, model: first })),
    never: t.defaults.never,
    instructions: t.defaults.instructions,
    earlier: 4,
    patienceSeconds: 30,
  };
  const settings = saved === null ? suggested : saved;
  const change = (part: Partial<RelaySettings>) => {
    if (!settings) return;
    const next = { ...settings, ...part };
    setSaved(next);
    setError(null);
    api.saveRelaySettings(next).catch((e) => setError(String(e)));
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
        {!first && (
          <div className="local-ai__card">
            <p>{t.noModel}</p>
            <button type="button" className="settings-pane__btn" data-primary="true" onClick={onOpenLocalAi}>{t.openLocalAi}</button>
          </div>
        )}
        {first && settings && (
          <>
            <label className="relay__switch">
              <input type="checkbox" checked={settings.on} onChange={(event) => change({ on: event.target.checked })} />
              <span>{t.inChat}<small>{t.inChatHint}</small></span>
            </label>
            <Trial settings={settings} models={models} first={first} results={results} onJudged={refresh} />
            <Results results={results} onForget={() => void api.relayForget().then(refresh, (e) => setError(String(e)))} />
            <Rules settings={settings} small={small} change={change} />
            <Harness settings={settings} workspacePath={workspacePath} change={change} />
          </>
        )}
      </div>
    </>
  );
}

function Rules({ settings, small, change }: { settings: RelaySettings; small: readonly ModelEntry[]; change: (part: Partial<RelaySettings>) => void }) {
  const t = useT().sections.relay;
  const { rules } = settings;
  const update = (index: number, part: Partial<RelayRule>) => change({ rules: rules.map((rule, at) => (at === index ? { ...rule, ...part } : rule)) });
  return (
    <section className="local-ai__block">
      <h2>{t.rules}</h2>
      <small>{t.rulesHint}</small>
      <ul className="local-ai__models">
        {rules.map((rule, index) => {
          const value = modelIdFromRef(rule.model);
          return (
            <li key={index} className="local-ai__model" data-off={rule.on ? undefined : ""}>
              <div className="local-ai__line">
                <input type="checkbox" checked={rule.on} aria-label={t.ruleOn(rule.name)} onChange={(event) => update(index, { on: event.target.checked })} />
                <Field label={t.ruleName} value={rule.name} onChange={(name) => update(index, { name })} className="relay__name" />
                <button type="button" className="local-ai__trash" aria-label={t.remove(rule.name)} title={t.remove(rule.name)} onClick={() => change({ rules: rules.filter((_, at) => at !== index) })}>
                  <Icon icon="solar:trash-bin-minimalistic-linear" />
                </button>
              </div>
              <Field label={t.words} value={rule.words.join(", ")} placeholder={t.anyRequest} onChange={(words) => update(index, { words: wordsOf(words) })} />
              <div className="local-ai__line">
                <label className="local-ai__length">
                  <span>{t.upTo}</span>
                  <input type="number" min={1} max={5000} value={rule.maxWords} onChange={(event) => update(index, { maxWords: Math.max(1, Math.round(Number(event.target.value))) })} />
                  <span>{t.wordCount}</span>
                </label>
                <label className="local-ai__length">
                  <span>{t.model}</span>
                  <select value={value} onChange={(event) => update(index, { model: modelRefFromId(event.target.value) })}>
                    {!small.some((model) => model.value === value) && <option value={value}>{t.gone(rule.model.name)}</option>}
                    {small.map((model) => <option key={model.value} value={model.value}>{model.label}</option>)}
                  </select>
                </label>
              </div>
            </li>
          );
        })}
      </ul>
      <button type="button" className="settings-pane__btn relay__add" onClick={() => change({ rules: [...rules, { name: t.newRule, on: true, words: [], maxWords: 25, model: modelRefFromId(small[0].value) }] })}>{t.add}</button>
      <label className="relay__field">
        <span>{t.never}</span>
        <Field label={t.never} value={settings.never.join(", ")} onChange={(words) => change({ never: wordsOf(words) })} />
      </label>
    </section>
  );
}

/** Saved when the user leaves it: a list of words is not cut while it is written. */
function Field({ label, value, placeholder, className, onChange }: { label: string; value: string; placeholder?: string; className?: string; onChange: (value: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const save = () => {
    if (draft !== value) onChange(draft.trim());
  };
  return (
    <input
      type="text" className={className} aria-label={label} title={label} value={draft} placeholder={placeholder} spellCheck={false}
      onChange={(event) => setDraft(event.target.value)} onBlur={save}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
      }}
    />
  );
}

function Harness({ settings, workspacePath, change }: { settings: RelaySettings; workspacePath: string; change: (part: Partial<RelaySettings>) => void }) {
  const t = useT().sections.relay;
  const lang = useLanguage();
  const [draft, setDraft] = useState(settings.instructions);
  const [weights, setWeights] = useState<[number, number] | null>(null);
  useEffect(() => setDraft(settings.instructions), [settings.instructions]);
  useEffect(() => {
    let current = true;
    void api.relayWeights(settings, workspacePath).then((next) => current && setWeights(next), () => {});
    return () => void (current = false);
  }, [settings.instructions, workspacePath]);
  const number = (count: number) => count.toLocaleString(lang === "fr" ? "fr-FR" : "en-US");
  return (
    <section className="local-ai__block">
      <h2>{t.harness}</h2>
      <textarea aria-label={t.instructions} rows={5} value={draft} onChange={(event) => setDraft(event.target.value)} onBlur={() => draft !== settings.instructions && change({ instructions: draft })} />
      {weights && <small>{t.weight(number(weights[0]), number(weights[1]))}</small>}
      <div className="local-ai__line">
        <label className="local-ai__length">
          <span>{t.earlier}</span>
          <select value={settings.earlier} onChange={(event) => change({ earlier: Number(event.target.value) })}>
            {EARLIER.map((count) => <option key={count}>{count}</option>)}
          </select>
        </label>
        <label className="local-ai__length">
          <span>{t.patience}</span>
          <select value={settings.patienceSeconds} onChange={(event) => change({ patienceSeconds: Number(event.target.value) })}>
            {PATIENCE.map((count) => <option key={count} value={count}>{t.seconds(count)}</option>)}
          </select>
        </label>
      </div>
    </section>
  );
}

function Trial({ settings, models, first, results, onJudged }: { settings: RelaySettings; models: readonly ModelEntry[]; first: RelayModel; results: RelayResult[]; onJudged: () => void }) {
  const t = useT().sections.relay;
  const lang = useLanguage();
  const [prompt, setPrompt] = useState("");
  const [against, setAgainst] = useState("");
  const [choice, setChoice] = useState<RelayChoice | null>(null);
  const [sides, setSides] = useState<Side[]>([]);
  const [enough, setEnough] = useState<boolean | null>(null);
  const [asked, setAsked] = useState("");
  const label = (model: RelayModel) => models.find((entry) => entry.value === modelIdFromRef(model))?.label ?? model.name;
  const running = sides.some((side) => !side.reply && !side.error);

  useEffect(() => {
    const words = listen<{ model: RelayModel; delta: string }>("relay-trial", ({ payload }) => {
      const id = modelIdFromRef(payload.model);
      setSides((sides) => sides.map((side) => (modelIdFromRef(side.model) === id && !side.reply ? { ...side, text: side.text + payload.delta } : side)));
    });
    return () => {
      void words.then((stop) => stop());
      void api.relayStop();
    };
  }, []);

  const rule = choice?.kind === "local" || choice?.kind === "tooLong" ? settings.rules[choice.rule] : null;
  const run = async () => {
    const request = prompt.trim();
    const next = await api.relayChoose(settings, request);
    const rule = next.kind === "local" ? settings.rules[next.rule] : null;
    const small = rule?.model ?? first;
    setChoice(next);
    setAsked(request);
    setEnough(null);
    setSides([small, ...(against ? [modelRefFromId(against)] : [])].map((model) => ({ model, text: "" })));
    const ask = async (model: RelayModel, at: number) => {
      const done = (part: Partial<Side>) => setSides((sides) => sides.map((side, index) => (index === at ? { ...side, ...part } : side)));
      try {
        const reply = await api.relayTry(settings, model, request);
        done({ reply, text: reply.text });
        return reply;
      } catch (e) {
        done({ error: String(e) });
      }
    };
    const [reply] = await Promise.all([ask(small, 0), against ? ask(modelRefFromId(against), 1) : undefined]);
    // Nothing to judge: it is a result of its own.
    if (reply?.passed) await keep(request, rule, small, reply, null);
  };
  const keep = async (prompt: string, rule: RelayRule | null, model: RelayModel, reply: RelayReply, enough: boolean | null) => {
    await api.relayJudge({ prompt, rule: rule?.name ?? "", model: label(model), state: reply.passed ? "passed" : "answered", durationMs: reply.durationMs, enough });
    onJudged();
  };

  const why = choice && {
    local: () => choice.kind === "local" && t.choice.local(rule?.name ?? "", choice.word),
    never: () => choice.kind === "never" && t.choice.never(choice.word),
    file: () => choice.kind === "file" && t.choice.file(choice.name),
    tooLong: () => choice.kind === "tooLong" && t.choice.tooLong(rule?.name ?? "", choice.words),
    noRule: () => t.choice.noRule,
  }[choice.kind]();
  const local = sides[0];
  const earlier = [...new Set(results.flatMap((result) => result.prompt ?? []).reverse())].slice(0, SHOWN_TRIALS);

  return (
    <section className="local-ai__block">
      <h2>{t.trial}</h2>
      <textarea
        aria-label={t.trial} rows={3} value={prompt} placeholder={t.placeholder} onChange={(event) => setPrompt(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey) || running || !prompt.trim()) return;
          event.preventDefault();
          void run();
        }}
      />
      {!prompt && (
        <div className="local-ai__line">
          {t.examples.map((example) => <button key={example} type="button" className="settings-pane__btn" onClick={() => setPrompt(example)}>{example}</button>)}
        </div>
      )}
      <div className="local-ai__line">
        {running ? (
          <button type="button" className="settings-pane__btn" onClick={() => void api.relayStop()}>{t.stop}</button>
        ) : (
          <button type="button" className="settings-pane__btn" data-primary="true" disabled={!prompt.trim()} onClick={() => void run()}>{t.run}</button>
        )}
        <label className="local-ai__length">
          <span>{t.compare}</span>
          <select value={against} onChange={(event) => setAgainst(event.target.value)}>
            <option value="">{t.nothing}</option>
            {models.map((model) => <option key={model.value} value={model.value}>{model.label}</option>)}
          </select>
        </label>
      </div>
      {why && <p role="status">{why}</p>}
      {sides.length > 0 && (
        <div className="relay__answers">
          {sides.map((side, index) => (
            <article key={index} className="local-ai__card">
              <strong>{label(side.model)}</strong>
              <p className="relay__text">{side.error ? <span className="local-ai__warning">{side.error}</span> : side.reply?.passed ? t.passed : side.text || t.waiting}</p>
              {side.reply && <small>{t.numbers(lapse(side.reply.firstWordMs, lang), lapse(side.reply.durationMs, lang), side.reply.readTokens, side.reply.writtenTokens)}</small>}
            </article>
          ))}
        </div>
      )}
      {local?.reply && !local.reply.passed && (
        <div className="local-ai__line" role="group" aria-label={t.enough}>
          <span>{t.enough}</span>
          {[true, false].map((verdict) => (
            <button
              key={String(verdict)} type="button" className="settings-pane__btn" aria-pressed={enough === verdict} disabled={enough !== null}
              onClick={() => {
                setEnough(verdict);
                void keep(asked, choice?.kind === "local" ? rule : null, local.model, local.reply!, verdict);
              }}
            >
              {verdict ? t.yes : t.no}
            </button>
          ))}
        </div>
      )}
      {earlier.length > 0 && (
        <details className="relay__earlier">
          <summary>{t.again}</summary>
          <ul>{earlier.map((request) => <li key={request}><button type="button" onClick={() => setPrompt(request)}>{request}</button></li>)}</ul>
        </details>
      )}
    </section>
  );
}

function Results({ results, onForget }: { results: RelayResult[]; onForget: () => void }) {
  const t = useT().sections.relay;
  const lang = useLanguage();
  return (
    <section className="local-ai__block">
      <h2>{t.results}</h2>
      {results.length === 0 ? (
        <p className="local-ai__quiet">{t.noResult}</p>
      ) : (
        <>
          <div className="relay__table">
            <table>
              <thead>
                <tr><th>{t.columns.rule}</th><th>{t.columns.asked}</th><th>{t.columns.enough}</th><th>{t.columns.passed}</th><th>{t.columns.time}</th></tr>
              </thead>
              <tbody>
                {summarize(results).map((row) => (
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
