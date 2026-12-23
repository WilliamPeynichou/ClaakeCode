import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { VoiceBar } from "../../components/chat/VoiceBar";
import { BlobAvatar } from "../../components/BlobAvatar";
import type { useVoiceMode } from "../../lib/useVoiceMode";
import { useText } from "../useText";
import { TalkSettings } from "./TalkSettings";
import { TALK_TEXT } from "./text";
import "./talk.css";

/** Talking with Claaky, in the place of the text field: the face of the conversation, what it hears, three buttons. */
export function TalkDock({ voice, seed, heard, step }: {
  voice: ReturnType<typeof useVoiceMode>;
  /** The conversation, for its character. */
  seed: string;
  /** What the user is saying. */
  heard: string;
  /** What Claaky is doing for the running request. */
  step: string | undefined;
}) {
  const t = useText(TALK_TEXT);
  const [settings, setSettings] = useState(false);
  const { phase } = voice;
  const quiet = phase === "listening" || phase === "muted";
  const busy = phase === "transcribing" || (step !== undefined && quiet);
  // Space acts on the microphone, like the button, unless the user is typing somewhere.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      if (event.code !== "Space" || event.repeat || target.closest("input, textarea, select, button, summary")) return;
      event.preventDefault();
      if (phase === "speaking") voice.stopSpeaking();
      else voice.toggleMute();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [phase, voice]);

  return (
    <section className="taff-talk" aria-label={t.label} data-phase={phase}>
      {/* A model to download, a permission to give: the shared bar explains it. */}
      {(voice.needsChoice || voice.error || voice.modelProgress !== null) && <VoiceBar voice={voice} />}
      <div className="taff-talk__main">
        <span className="taff-talk__face" data-busy={busy || undefined} style={{ "--voice-level": phase === "hearing" ? Math.min(1, voice.level) : 0 } as React.CSSProperties}>
          <BlobAvatar seed={seed} size={64} />
        </span>
        <div className="taff-talk__words">
          <strong role="status">{step && quiet ? step : t.phase[phase]}</strong>
          <p>{heard || voice.notice || (phase === "listening" && !step ? t.hint : "")}</p>
        </div>
        <div className="taff-talk__buttons">
          {phase === "speaking" ? (
            <button type="button" className="taff-btn" onClick={voice.stopSpeaking}>{t.interrupt}</button>
          ) : (
            <button type="button" className="taff-talk__round" aria-pressed={voice.muted} title={voice.muted ? t.unmute : t.mute}
              aria-label={voice.muted ? t.unmute : t.mute} onClick={voice.toggleMute}>
              <Icon icon="solar:microphone-3-linear" width={20} height={20} />
              {voice.muted && <span className="voice-bar__slash" aria-hidden="true" />}
            </button>
          )}
          <button type="button" className="taff-talk__round" aria-expanded={settings} title={t.settings} aria-label={t.settings} onClick={() => setSettings(!settings)}>
            <Icon icon="solar:tuning-2-linear" width={20} height={20} />
          </button>
          <button type="button" className="taff-btn taff-btn--main" onClick={voice.exit}>{t.end}</button>
        </div>
      </div>
      {settings && <TalkSettings />}
    </section>
  );
}
