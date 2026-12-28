import assert from "node:assert/strict";
import test from "node:test";
import { turnEvents } from "./turnEvents";

const chunk = (sequence: number) => ({ sequence, event: { type: "text_chunk", delta: `${sequence}` } as const });

function listening() {
  const told: string[] = [];
  let answer!: (sequences: number[] | Error) => void;
  const asked: number[] = [];
  const turns = turnEvents((_, event) => void (event.type === "text_chunk" && told.push(event.delta)));
  const ask = (after: number) => {
    asked.push(after);
    return new Promise<{ events: ReturnType<typeof chunk>[] }>((resolve, reject) => {
      answer = (sequences) => (sequences instanceof Error ? reject(sequences) : resolve({ events: sequences.map(chunk) }));
    });
  };
  const receive = (...sequences: number[]) => sequences.forEach((sequence) => turns.receive("c", chunk(sequence)));
  return { turns, told, asked, ask, receive, answer: (sequences: number[] | Error) => answer(sequences) };
}

test("what was missed comes first, and nothing comes twice", async () => {
  const { turns, told, asked, ask, receive, answer } = listening();
  receive(4);
  const late = turns.catchUp("c", 7, ask);
  receive(7, 8, 9);
  await turns.catchUp("c", 9, ask);
  assert.deepEqual(told, ["4"]);
  answer([5, 6, 7, 8]);
  await late;
  receive(9, 10);
  await turns.catchUp("c", 10, ask);
  assert.deepEqual(told, ["4", "5", "6", "7", "8", "9", "10"]);
  assert.deepEqual(asked, [4]);
});

test("without an answer, what came live is still given; for another project, nothing is", async () => {
  const { turns, told, ask, receive, answer } = listening();
  const refused = turns.catchUp("c", 2, ask);
  receive(2);
  answer(new Error("closed"));
  await assert.rejects(refused, /closed/);
  assert.deepEqual(told, ["2"]);

  const late = turns.catchUp("c", 4, ask);
  turns.forget();
  answer([3, 4]);
  await late;
  assert.deepEqual(told, ["2"]);
});
