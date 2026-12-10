import { test } from "node:test";
import assert from "node:assert/strict";
import { CorrectionFailed, VoiceFinalQueue, WhisperPhrase, correctPhrase } from "./voiceLifecycle";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

test("finalization invalidates a partial before and after the final resolves", async () => {
  for (const finalFirst of [true, false]) {
    const phrase = new WhisperPhrase();
    const partial = deferred<string>();
    const final = deferred<string>();
    const drafts: string[] = [];
    const pending = phrase.partial(partial.promise, () => true, (text) => drafts.push(text));
    const finished = phrase.finish(final.promise);
    if (finalFirst) { final.resolve("final message"); await finished; }
    partial.resolve("stale partial");
    await pending;
    assert.deepEqual(drafts, []);
    if (!finalFirst) final.resolve("final message");
    assert.equal(await finished, "final message");
  }
});

test("a split invalidates its prefix partial and accepts only the new chunk partial", async () => {
  const phrase = new WhisperPhrase();
  const prefix = deferred<string>();
  const drafts: string[] = [];
  const oldPartial = phrase.partial(prefix.promise, () => true, (text) => drafts.push(text));
  phrase.split(Promise.resolve("completed prefix"));
  prefix.resolve("duplicated prefix");
  await oldPartial;
  await phrase.partial(Promise.resolve("current suffix"), () => true, (text) => drafts.push(text));
  assert.deepEqual(drafts, ["completed prefix current suffix"]);
});

test("reset/cancel and a newer phrase both reject old partials", async () => {
  const phrase = new WhisperPhrase();
  const drafts: string[] = [];
  const cancelled = deferred<string>();
  const cancelledPartial = phrase.partial(cancelled.promise, () => true, (text) => drafts.push(text));
  phrase.invalidatePartials();
  cancelled.resolve("cancelled text");
  await cancelledPartial;
  let current = phrase;
  const old = deferred<string>();
  const oldPartial = phrase.partial(old.promise, () => current === phrase, (text) => drafts.push(text));
  current = new WhisperPhrase();
  old.resolve("previous phrase");
  await oldPartial;
  await current.partial(Promise.resolve("new phrase"), () => true, (text) => drafts.push(text));
  assert.deepEqual(drafts, ["new phrase"]);
});

test("late chunks stay with their phrase and final chunks retain audio order", async () => {
  const old = new WhisperPhrase();
  const first = deferred<string>();
  const second = deferred<string>();
  old.split(first.promise);
  old.split(second.promise);
  const final = old.finish(Promise.resolve("old ending"));
  const next = new WhisperPhrase();
  const drafts: string[] = [];
  second.resolve("old second");
  first.resolve("old first");
  assert.equal(await final, "old first old second old ending");
  await next.partial(Promise.resolve("new phrase"), () => true, (text) => drafts.push(text));
  assert.deepEqual(drafts, ["new phrase"]);
  assert.equal(await next.finish(Promise.resolve("new ending")), "new ending");
});

test("final results are consumed in phrase order without dropping newer utterances", async () => {
  const queue = new VoiceFinalQueue();
  const first = deferred<string>();
  const second = deferred<string>();
  const sent: string[] = [];
  const a = queue.enqueue(first.promise).then((text) => { sent.push(text); });
  const b = queue.enqueue(second.promise).then((text) => { sent.push(text); });
  second.resolve("second phrase");
  await Promise.resolve();
  assert.deepEqual(sent, []);
  first.resolve("first phrase");
  await Promise.all([a, b]);
  assert.deepEqual(sent, ["first phrase", "second phrase"]);
});

test("a rejected queued final is observed and does not block later utterances", async () => {
  const queue = new VoiceFinalQueue();
  const first = deferred<string>();
  const failed = deferred<string>();
  const a = queue.enqueue(first.promise);
  const b = assert.rejects(queue.enqueue(failed.promise), /decode failed/);
  const c = queue.enqueue(Promise.resolve("third phrase"));
  failed.reject(new Error("decode failed"));
  first.resolve("first phrase");
  assert.equal(await a, "first phrase");
  await b;
  assert.equal(await c, "third phrase");
});

test("a phrase is replaced by its Gemini correction", async () => {
  const heard: string[] = [];
  const text = await correctPhrase(Promise.resolve("bonjour le monde"), async (apple) => {
    heard.push(apple);
    return "Bonjour, le monde.";
  });
  assert.equal(text, "Bonjour, le monde.");
  assert.deepEqual(heard, ["bonjour le monde"]);
});

test("a failed correction keeps the Apple text and is never a plain result", async () => {
  await assert.rejects(
    correctPhrase(Promise.resolve("lance les tests"), async () => {
      throw new Error("timeout");
    }),
    (e: unknown) => e instanceof CorrectionFailed && e.fallback === "lance les tests",
  );
});

test("an empty Apple phrase skips the correction and an Apple error passes through", async () => {
  let called = false;
  const never = async () => {
    called = true;
    return "x";
  };
  assert.equal(await correctPhrase(Promise.resolve("  "), never), "  ");
  assert.equal(called, false);
  await assert.rejects(correctPhrase(Promise.reject(new Error("dictation_disabled")), never), /dictation_disabled/);
});
