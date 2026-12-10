import { joinDraft } from "./voiceLogic";

/** Async Whisper work belongs to one phrase, even after the next phrase starts. */
export class WhisperPhrase {
  private revision = 0;
  private chunks: Promise<string>[] = [];
  private texts: string[] = [];

  invalidatePartials() {
    this.revision += 1;
  }

  async partial(transcript: Promise<string>, isCurrent: () => boolean, onDraft: (text: string) => void) {
    const revision = this.revision;
    const text = await transcript;
    if (revision === this.revision && isCurrent()) onDraft(joinDraft(...this.texts, text));
  }

  split(transcript: Promise<string>) {
    this.invalidatePartials();
    const texts = this.texts;
    const index = this.chunks.length;
    const chunk = transcript.then((text) => (texts[index] = text)).catch(() => "");
    this.chunks.push(chunk);
  }

  finish(transcript: Promise<string>): Promise<string> {
    this.invalidatePartials();
    return Promise.all([...this.chunks, transcript]).then((parts) => joinDraft(...parts));
  }
}

/** Decode phrases concurrently, but consume their final results in spoken order. */
export class VoiceFinalQueue {
  private tail: Promise<unknown> = Promise.resolve();

  enqueue<T>(transcript: Promise<T>): Promise<T> {
    // Observe rejection immediately, even while an earlier phrase is still pending.
    const settled = transcript.then(
      (value) => ({ ok: true as const, value }),
      (error: unknown) => ({ ok: false as const, error }),
    );
    const next = this.tail.then(() => settled).then((result) => {
      if (!result.ok) throw result.error;
      return result.value;
    });
    this.tail = next.catch(() => {});
    return next;
  }
}

/** The Gemini correction failed: `fallback` is the on-device text, to keep for review but never to send. */
export class CorrectionFailed extends Error {
  constructor(readonly fallback: string) {
    super("correction failed");
  }
}

/** Replaces the on-device text with the corrected one; silence is not sent to the correction. */
export async function correctPhrase(heard: Promise<string>, correct: (heard: string) => Promise<string>): Promise<string> {
  const text = await heard;
  if (!text.trim()) return text;
  try {
    return await correct(text);
  } catch {
    throw new CorrectionFailed(text);
  }
}
