import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import type { TypeSafeSettings } from "../types";
import { useT } from "../lib/i18n";

type Props = {
  settings: TypeSafeSettings | null;
  loading: boolean;
  saving: boolean;
  status: string | null;
  onRefresh: () => void;
  onSave: (token: string) => void;
  onClear: () => void;
  workspacePath: string;
};

export function TypeSafeSection({ settings, loading, saving, status, onRefresh, onSave, onClear, workspacePath }: Props) {
  const t = useT().sections.typeSafe;
  const [token, setToken] = useState("");
  const activationKey = `claakecode:typesafe:enabled:${workspacePath}`;
  const [enabled, setEnabled] = useState(() => {
    try {
      return window.localStorage.getItem(activationKey) === "true";
    } catch {
      return false;
    }
  });
  const configured = settings?.hasToken ?? false;

  useEffect(() => {
    if (configured) return;
    setEnabled(false);
    try {
      window.localStorage.removeItem(activationKey);
    } catch {
      // Settings UI remains usable when localStorage is unavailable.
    }
  }, [activationKey, configured]);

  const toggleEnabled = () => {
    const next = !enabled;
    setEnabled(next);
    try {
      window.localStorage.setItem(activationKey, String(next));
    } catch {
      // Settings UI remains usable when localStorage is unavailable.
    }
  };

  return (
    <div className="settings-pane__body settings-pane__body--prod">
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h2 className="settings-pane__title">TypeSafe / Jev</h2>
          <p className="settings-pane__subtitle">
            {t.subtitle}
          </p>
        </div>
        <button type="button" className="settings-pane__btn" disabled={loading || saving} onClick={onRefresh}>
          <Icon icon="solar:refresh-linear" width={16} /> {t.refresh}
        </button>
      </header>

      <div className="settings-pane__database-block">
        <div className="settings-pane__detail-head">
          <div>
            <div className="settings-pane__detail-title">{t.apiKey}</div>
            <p className="settings-pane__database-help">
              {configured ? t.configuredHelp(settings?.tokenPreview ?? t.masked) : t.notConfiguredHelp}
            </p>
          </div>
          <span className="settings-pane__chip">
            <span className="settings-pane__chip-dot" data-active={configured ? "true" : "false"} />
            {configured ? t.chipConfigured : t.chipOptional}
          </span>
        </div>

        <div className="settings-pane__prod-form">
          <label className="settings-pane__tool-credential">
            <span>{t.keyLabel}</span>
            <input
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder={configured ? t.placeholderReplace : t.placeholderNew}
              value={token}
              disabled={saving}
              onChange={(event) => setToken(event.target.value)}
            />
          </label>
          <div className="settings-pane__actions">
            <button
              type="button"
              className="settings-pane__btn settings-pane__btn--primary"
              disabled={saving || token.trim().length === 0}
              onClick={() => { onSave(token); setToken(""); }}
            >
              {saving ? t.saving : configured ? t.replaceKey : t.saveKey}
            </button>
            {configured ? <button type="button" className="settings-pane__btn" disabled={saving} onClick={onClear}>{t.removeKey}</button> : null}
            <a className="settings-pane__btn" href={settings?.consoleUrl ?? "https://console.typesafe.ai/keys"} target="_blank" rel="noreferrer">{t.getKey}</a>
            <a className="settings-pane__btn" href={settings?.docsUrl ?? "https://docs.typesafe.ai"} target="_blank" rel="noreferrer">{t.documentation}</a>
          </div>
        </div>

        {configured ? (
          <div className="settings-pane__database-block">
            <div className="settings-pane__detail-head">
              <div>
                <div className="settings-pane__detail-title">{t.jevTitle}</div>
                <p className="settings-pane__database-help">
                  {enabled ? t.jevEnabledHelp : t.jevDisabledHelp}
                </p>
              </div>
              <button type="button" className="settings-pane__btn settings-pane__btn--primary" onClick={toggleEnabled}>
                {enabled ? t.disableJev : t.enableJev}
              </button>
            </div>
          </div>
        ) : null}

        <p className="settings-pane__database-help">
          {t.storage}
        </p>
        {status ? <p className="settings-pane__status">{status}</p> : null}
      </div>
    </div>
  );
}
