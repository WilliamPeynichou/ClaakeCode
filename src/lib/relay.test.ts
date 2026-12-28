import test from "node:test";
import assert from "node:assert/strict";
import { lapse } from "./relay";

test("a duration is written as the user writes it", () => {
  assert.deepEqual([lapse(850, "fr"), lapse(4_240, "fr"), lapse(4_240, "en"), lapse(125_000, "fr")], ["850 ms", "4,2 s", "4.2 s", "2 min 05"]);
});
