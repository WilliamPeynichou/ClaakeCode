import { createContext, useContext } from "react";
import { Icon } from "@iconify/react";
import type { MeterBar, VoicePhase } from "../../lib/useVoiceMode";
import { splitSpoken } from "../../lib/spoken";
import { useT } from "../../lib/i18n";
import { Markdown } from "./Markdown";

export type VoiceBarState = {
  phase: VoicePhase;
  level: number;
  meter: MeterBar[];
  error: string | null;
  notice: string | null;
  modelProgress: number | null;
  engineName: string | null;
  lastFinalMs: number | null;
  canSpeak: boolean;
  needsChoice: boolean;
  chooseEngine: (choice: "settings" | "apple-server" | "whisper") => void;
  stopSpeaking: () => void;
  exit: () => void;
};

export function VoiceBar({ voice }: { voice: VoiceBarState }) {
  const { phase, level, error, notice, modelProgress } = voice;
  const t = useT().voice;
  if (phase === "off") {
    return (
      <div className="voice-bar" data-phase="off" role="alert">
        <span className="voice-bar__label">{error}</span>
        <span className="voice-bar__spacer" />
        <button type="button" className="voice-bar__btn" onClick={voice.exit} title={t.close} aria-label={t.close}>
          <Icon icon="solar:close-circle-linear" width={15} height={15} />
        </button>
      </div>
    );
  }
  const label =
    modelProgress !== null
      ? t.downloadingModel(Math.round(modelProgress * 100))
      : t.phase[phase];
  return (
    <>
      {voice.needsChoice && (
        <div className="voice-choice" role="alert">
          <p>{t.dictationOff}</p>
          <div className="voice-choice__actions">
            <button type="button" className="voice-choice__btn" data-primary="true" onClick={() => voice.chooseEngine("settings")}>
              {t.enableDictation}
            </button>
            <button type="button" className="voice-choice__btn" onClick={() => voice.chooseEngine("apple-server")}>
              {t.useAppleServers}
            </button>
            <button type="button" className="voice-choice__btn" onClick={() => voice.chooseEngine("whisper")}>
              {t.keepWhisper}
            </button>
          </div>
          <small>{t.appleServersPrivacy}</small>
        </div>
      )}
      <div className="voice-bar" data-phase={phase} role="status">
        <span
          className="voice-bar__dot"
          style={{ "--voice-level": Math.min(1, Math.max(0, level)) } as React.CSSProperties}
          aria-hidden="true"
        />
        {(phase === "listening" || phase === "hearing") && !error && (
          <span
            className="voice-meter"
            aria-hidden="true"
            title={t.meterHint}
          >
            {voice.meter.map((bar, i) => (
              <span
                key={i}
                data-voice={bar.voice ? "true" : undefined}
                style={{ height: `${Math.max(12, Math.round(bar.level * 100))}%` }}
              />
            ))}
          </span>
        )}
        <span className="voice-bar__label">{error ?? notice ?? label}</span>
        {modelProgress !== null && (
          <span className="voice-bar__progress" aria-hidden="true">
            <span style={{ width: `${Math.round(modelProgress * 100)}%` }} />
          </span>
        )}
        <span className="voice-bar__spacer" />
        {voice.engineName && (
          <span
            className="voice-bar__engine"
            title={voice.lastFinalMs !== null ? t.finalIn((voice.lastFinalMs / 1000).toFixed(1)) : undefined}
          >
            {voice.engineName}
            {voice.lastFinalMs !== null && ` · ${(voice.lastFinalMs / 1000).toFixed(1)} s`}
          </span>
        )}
        {phase === "speaking" && (
          <button
            type="button"
            className="voice-bar__btn"
            onClick={voice.stopSpeaking}
            title={t.stopReadingShortcut}
            aria-label={t.stopReading}
          >
            <Icon icon="solar:stop-circle-bold" width={15} height={15} />
          </button>
        )}
        <button
          type="button"
          className="voice-bar__btn"
          onClick={voice.exit}
          title={t.exitVoice}
          aria-label={t.exitVoice}
        >
          <Icon icon="solar:close-circle-linear" width={15} height={15} />
        </button>
      </div>
    </>
  );
}

/**
 * The composer's mic: off → turns voice mode on; on → mutes/unmutes the mic (Discord-style),
 * its halo following the voice level. Leaving voice mode is the ✕ in the voice bar.
 */
export function VoiceMicButton({
  voice,
}: {
  voice: { active: boolean; phase: VoicePhase; muted: boolean; level: number; start: () => Promise<void>; toggleMute: () => void };
}) {
  const { active, phase, muted } = voice;
  const t = useT().voice;
  const label = !active ? t.enableVoice : muted ? t.resume : t.pause;
  return (
    <button
      type="button"
      className="composer__iconbtn composer__voice"
      data-active={active ? "true" : undefined}
      data-phase={active ? phase : undefined}
      data-muted={active && muted ? "true" : undefined}
      style={{ "--voice-level": active && !muted ? Math.min(1, Math.max(0, voice.level)) : 0 } as React.CSSProperties}
      onClick={() => (active ? voice.toggleMute() : void voice.start())}
      title={label}
      aria-label={label}
      aria-pressed={active ? !muted : false}
    >
      <Icon icon={active && !muted ? "solar:microphone-3-bold" : "solar:microphone-3-linear"} width={16} height={16} />
      {active && muted && <span className="voice-bar__slash" aria-hidden="true" />}
    </button>
  );
}

/** Mutes the agent's voice (Discord-style headphones), shown next to the voice-mode button. */
export function DeafenButton({ deafened, onToggle }: { deafened: boolean; onToggle: () => void }) {
  const t = useT().voice;
  return (
    <button
      type="button"
      className="composer__iconbtn composer__deafen"
      data-active={deafened ? "true" : undefined}
      onClick={onToggle}
      title={`${deafened ? t.unmuteAgent : t.muteAgent} (⌘⇧D)`}
      aria-label={deafened ? t.unmuteAgent : t.muteAgent}
      aria-pressed={deafened}
    >
      <Icon
        icon={deafened ? "solar:headphones-round-bold" : "solar:headphones-round-linear"}
        width={16}
        height={16}
      />
      {deafened && <span className="voice-bar__slash" aria-hidden="true" />}
    </button>
  );
}

export function SpokenCard({
  text,
  pending,
  onReplay,
}: {
  text: string;
  pending?: boolean;
  onReplay?: () => void;
}) {
  const t = useT().voice;
  return (
    <aside className="spoken-card" data-pending={pending ? "true" : undefined}>
      <div className="spoken-card__head">
        <Icon icon="solar:soundwave-linear" width={14} height={14} />
        <span>{t.summary}</span>
        {onReplay && !pending && (
          <button
            type="button"
            className="spoken-card__replay"
            onClick={onReplay}
            title={t.replaySummary}
            aria-label={t.replaySummary}
          >
            <Icon icon="solar:play-circle-linear" width={15} height={15} />
          </button>
        )}
      </div>
      <p>{text}</p>
    </aside>
  );
}

/** Set while voice mode is active: report cards get a ▶ button that reads them aloud. */
export const VoiceReadContext = createContext<((text: string) => void) | null>(null);

/** Assistant reply as Markdown; the <spoken> block becomes a summary card. */
export function AssistantMarkdown({ text, onOpenFile }: { text: string; onOpenFile: (path: string) => void }) {
  const { body, spoken, pending } = splitSpoken(text);
  const read = useContext(VoiceReadContext);
  return (
    <>
      {body.trim() && <Markdown text={body} onOpenFile={onOpenFile} />}
      {spoken !== null && (
        <SpokenCard text={spoken} pending={pending} onReplay={read ? () => read(spoken) : undefined} />
      )}
    </>
  );
}
