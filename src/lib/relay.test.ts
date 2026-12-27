import assert from "node:assert/strict";
import { test } from "node:test";
import { lapse, summarize, wordsOf, type RelayResult } from "./relay";

const result = (rule: string, state: RelayResult["state"], enough: boolean | null, durationMs: number): RelayResult => ({ rule, model: "Petit", state, enough, durationMs });

test("the results are counted by rule and by model", () => {
  const results = [
    result("Traduire", "answered", true, 3_000),
    result("Résumer", "answered", null, 9_000),
    result("Traduire", "answered", false, 1_000),
    result("Traduire", "passed", null, 2_000),
    { ...result("Traduire", "failed", null, 60_000), model: "Autre" },
  ];
  assert.deepEqual(summarize(results).map((row) => [row.rule, row.model, row.asked, row.enough, row.judged, row.passed, row.failed, row.medianMs]), [
    ["Traduire", "Petit", 3, 1, 2, 1, 0, 2_000],
    ["Résumer", "Petit", 1, 0, 0, 0, 0, 9_000],
    ["Traduire", "Autre", 1, 0, 0, 0, 1, 60_000],
  ]);
  assert.deepEqual(summarize([]), []);
});

test("the words of a field are separated by commas", () => {
  assert.deepEqual(wordsOf(" tradui, c'est quoi ,, "), ["tradui", "c'est quoi"]);
});

test("a duration is short to read", () => {
  assert.deepEqual([850, 4_210, 125_000].map((ms) => lapse(ms, "fr")), ["850 ms", "4,2 s", "2 min 05"]);
  assert.equal(lapse(4_210, "en"), "4.2 s");
});
