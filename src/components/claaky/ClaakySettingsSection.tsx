import { useState } from "react";
import { Claaky, type ClaakyState } from "./Claaky";
import { setClaakyEnabled, useClaakyEnabled } from "./useClaakyEnabled";
import { CompanionSettingsBlock } from "../companion/CompanionSettingsBlock";
import { useT } from "../../lib/i18n";

export function ClaakySettingsSection() {
  const t = useT().sections.claaky;
  const STATES: { state: ClaakyState; label: string }[] = [
    { state: "idle", label: t.stateIdle },
    { state: "thinking", label: t.stateThinking },
    { state: "working", label: t.stateWorking },
    { state: "planning", label: t.statePlanning },
    { state: "done", label: t.stateDone },
    { state: "error", label: t.stateError },
    { state: "sleeping", label: t.stateSleeping },
  ];
  const enabled = useClaakyEnabled();
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<ClaakyState>("idle");

  const toggle = async () => {
    try {
      setError(null);
      await setClaakyEnabled(!enabled);
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <>
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h1 className="settings-pane__title">Claaky</h1>
          <p className="settings-pane__subtitle">
            {t.subtitle}
          </p>
        </div>
      </header>
      <div className="settings-pane__body python-runtime">
        {error && <p className="python-runtime__error" role="alert">{error}</p>}
        <label className="claaky-settings__toggle">
          <input type="checkbox" checked={enabled} onChange={() => void toggle()} />
          <span>{t.toggle}</span>
        </label>
        <p className="python-runtime__muted">
          {t.toggleHint}
        </p>
        <p className="python-runtime__muted">
          {t.poseHint}
        </p>
        <div className="claaky-settings__preview">
          <Claaky state={preview} size={168} />
        </div>
        <div className="claaky-settings__states">
          {STATES.map(({ state, label }) => (
            <button
              key={state}
              type="button"
              className="claaky-settings__state"
              data-active={preview === state ? "true" : "false"}
              onClick={() => setPreview(state)}
              aria-label={t.viewPose(label)}
            >
              <Claaky state={state} size={56} decorative animated={false} textured={false} />
              <span className="python-runtime__muted">{label}</span>
            </button>
          ))}
        </div>
        <CompanionSettingsBlock />
      </div>
    </>
  );
}
