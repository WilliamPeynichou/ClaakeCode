import { useLanguage } from "../../lib/i18n";
import { refreshUsage, useUsage } from "../../lib/usageStore";
import { useText } from "../useText";
import { SETTINGS_TEXT } from "./text";
import "./settings.css";

const NAMES: Record<string, string> = { anthropic: "Claude", openai: "ChatGPT" };

/** How much of the subscriptions is used, and when it starts again. */
export function SimpleUsage() {
  const t = useText(SETTINGS_TEXT);
  const language = useLanguage();
  const { results, loading, error } = useUsage();
  const when = (at: number) => new Intl.DateTimeFormat(language, { weekday: "long", hour: "2-digit", minute: "2-digit" }).format(at);
  const shown = results.filter((result) => result.quota?.windows.length);
  const failed = Boolean(error) || results.some((result) => result.error);
  return (
    <div className="settings-pane__body taff-usage">
      <h1 className="settings-pane__title">{t.labels.usage}</h1>
      <p>{t.usage}</p>
      {shown.map(({ provider, quota }) => (
        <section key={provider}>
          <h2>{NAMES[provider] ?? provider}</h2>
          {/* A window for a single model, such as `7d:opus`, only makes sense to a developer. */}
          {quota?.windows.filter(({ id }) => t.windows[id]).map(({ id, usedPercent, resetsAtMs }) => (
            <div key={id} className="taff-usage__gauge">
              <span>{t.windows[id]}</span>
              <meter min={0} max={100} high={85} value={usedPercent} aria-label={`${NAMES[provider] ?? provider}, ${t.windows[id]}`} />
              <small>
                {t.used(Math.round(usedPercent))}
                {resetsAtMs !== null && `, ${t.resets(when(resetsAtMs))}`}
              </small>
            </div>
          ))}
        </section>
      ))}
      {!loading && shown.length === 0 && <p role="status">{failed ? t.failed : t.none}</p>}
      <button type="button" className="taff-btn" disabled={loading} onClick={() => void refreshUsage()}>{t.refresh}</button>
    </div>
  );
}
