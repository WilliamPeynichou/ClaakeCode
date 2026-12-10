import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";
import {
  VOICE_GEMINI_MODELS,
  WHISPER_MODELS,
  readVoiceEngine,
  readVoiceGeminiModel,
  readWhisperModel,
  saveVoiceEngine,
  saveVoiceGeminiModel,
  saveWhisperModel,
  type VoiceEngine,
  type WhisperModelId,
} from "../lib/voiceSettings";

type ModelStatus = { id: string; installed: boolean; downloading: boolean; sizeBytes: number };

export function VoiceSettingsSection() {
  const t = useT().voice.settings;
  const [engine, setEngine] = useState<VoiceEngine>(readVoiceEngine);
  const [whisperModel, setWhisperModel] = useState<WhisperModelId>(readWhisperModel);
  const [geminiModel, setGeminiModel] = useState(readVoiceGeminiModel);
  const [appleAvailable, setAppleAvailable] = useState(false);
  const [geminiConnected, setGeminiConnected] = useState(false);
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [progress, setProgress] = useState<Record<string, number>>({});
  const [error, setError] = useState<string | null>(null);

  const refreshModels = useCallback(() => {
    api.dictationModels().then(setModels, (e) => setError(String(e)));
  }, []);

  useEffect(() => {
    refreshModels();
    void api.speechSupported().then(setAppleAvailable, () => setAppleAvailable(false));
    void api.getGeminiApiProviderStatus().then((s) => setGeminiConnected(s.connected), () => setGeminiConnected(false));
    const unlisten = listen<{ model: string; received: number; total: number }>("dictation-model-progress", (e) => {
      const { model, received, total } = e.payload;
      setProgress((p) => (model in p ? { ...p, [model]: total > 0 ? received / total : 0 } : p));
    });
    return () => void unlisten.then((u) => u());
  }, [refreshModels]);

  const chooseEngine = (next: VoiceEngine) => {
    saveVoiceEngine(next);
    setEngine(next);
  };

  const download = async (model: string) => {
    setError(null);
    setProgress((p) => ({ ...p, [model]: 0 }));
    try {
      await api.dictationDownloadModel(model);
    } catch (e) {
      setError(String(e));
    }
    setProgress(({ [model]: _done, ...rest }) => rest);
    refreshModels();
  };

  const remove = async (model: string) => {
    setError(null);
    try {
      await api.dictationDeleteModel(model);
    } catch (e) {
      setError(String(e));
    }
    refreshModels();
  };

  const effective: VoiceEngine = appleAvailable ? engine : "whisper";
  const engines: { id: VoiceEngine; label: string; hint: string; disabled?: boolean }[] = [
    ...(appleAvailable
      ? [
          { id: "apple" as const, label: t.apple, hint: t.appleHint },
          { id: "apple-gemini" as const, label: t.appleGemini, hint: t.appleGeminiHint, disabled: !geminiConnected },
        ]
      : []),
    { id: "whisper", label: t.whisper, hint: t.whisperHint },
  ];

  return (
    <div className="voice-settings">
      <p className="settings-pane__subtitle">{t.intro}</p>
      {!appleAvailable && <p className="settings-pane__subtitle">{t.onlyMac}</p>}
      {error && <p className="python-runtime__error" role="alert">{error}</p>}
      <fieldset className="voice-settings__group">
        <legend>{t.engine}</legend>
        {engines.map((e) => (
          <label key={e.id} className="voice-settings__option" data-disabled={e.disabled ? "true" : undefined}>
            <input
              type="radio"
              name="voice-engine"
              checked={e.id === "apple" ? effective === "apple" || effective === "apple-server" : effective === e.id}
              disabled={e.disabled}
              onChange={() => chooseEngine(e.id)}
            />
            <span>
              <strong>{e.label}</strong>
              <small>{e.hint}</small>
              {e.id === "apple-gemini" && !geminiConnected && (
                <small>
                  {t.geminiNeedsKey}{" "}
                  <button
                    type="button"
                    className="settings-pane__btn"
                    onClick={() =>
                      window.dispatchEvent(new CustomEvent("claakecode:open-settings-section", { detail: { section: "providers" } }))
                    }
                  >
                    {t.openProviders}
                  </button>
                </small>
              )}
            </span>
          </label>
        ))}
      </fieldset>
      {effective === "apple-gemini" && (
        <label className="voice-settings__row">
          <span>{t.geminiModel}</span>
          <select
            value={geminiModel}
            onChange={(e) => {
              saveVoiceGeminiModel(e.target.value);
              setGeminiModel(e.target.value);
            }}
          >
            {VOICE_GEMINI_MODELS.map((m) => (
              <option key={m.id} value={m.id}>
                {m.label}
              </option>
            ))}
          </select>
        </label>
      )}
      {effective === "whisper" && (
        <fieldset className="voice-settings__group">
          <legend>{t.whisperModel}</legend>
          {WHISPER_MODELS.map((m) => {
            const status = models.find((s) => s.id === m.id);
            const pct = progress[m.id];
            const busy = pct !== undefined || status?.downloading;
            return (
              <div key={m.id} className="voice-settings__option">
                <input
                  type="radio"
                  name="whisper-model"
                  aria-label={m.label}
                  checked={whisperModel === m.id}
                  onChange={() => {
                    saveWhisperModel(m.id);
                    setWhisperModel(m.id);
                  }}
                />
                <span>
                  <strong>{m.label}</strong>
                  <small>{t.modelHints[m.id]}</small>
                  <small>
                    {status ? t.sizeMb(Math.round(status.sizeBytes / 1_000_000)) : ""} ·{" "}
                    {busy ? t.downloading(Math.round((pct ?? 0) * 100)) : status?.installed ? t.installed : t.notInstalled}
                  </small>
                </span>
                {status && !busy && (
                  <button
                    type="button"
                    className="settings-pane__btn"
                    onClick={() => void (status.installed ? remove(m.id) : download(m.id))}
                  >
                    {status.installed ? t.remove : t.download}
                  </button>
                )}
              </div>
            );
          })}
        </fieldset>
      )}
    </div>
  );
}
