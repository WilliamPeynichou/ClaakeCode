import test from "node:test";
import assert from "node:assert/strict";
import { around, boxHeight, connect, lapse, leadsTo, removeBox, replaceBox, wayOut, wordsOf, type RelayFlow, type RelaySort } from "./relay";

const sort: RelaySort = {
  id: "sort", name: "Tri", kind: "sort", x: 200, y: 40,
  cases: [{ id: "a", name: "A", test: "any", maxWords: null }, { id: "b", name: "B", test: "file", maxWords: null }],
};
const flow: RelayFlow = {
  on: false,
  boxes: [{ id: "request", name: "Demande", kind: "request", x: 0, y: 0 }, sort, { id: "chat", name: "Chat", kind: "chat", x: 400, y: 300 }],
  wires: [{ from: "request", case: null, to: "sort" }, { from: "sort", case: "a", to: "chat" }, { from: "sort", case: null, to: "chat" }],
};

test("a way out has one wire", () => {
  const next = connect(flow, "sort", "b", "chat");
  assert.equal(leadsTo(next, "sort", "b"), "chat");
  assert.equal(next.wires.length, 4);
  const moved = connect(next, "request", null, "chat");
  assert.equal(moved.wires.length, 4);
  assert.equal(leadsTo(moved, "request", null), "chat");
  assert.equal(leadsTo(connect(moved, "sort", null, null), "sort", null), null);
});

test("a case and a box take their wires away", () => {
  const fewer = replaceBox(flow, { ...sort, cases: sort.cases.slice(1) });
  assert.deepEqual(fewer.wires.map((wire) => [wire.from, wire.case]), [["request", null], ["sort", null]]);
  assert.deepEqual(removeBox(flow, "sort").wires, []);
});

test("each way out is on its own line, inside the box", () => {
  const heights = ["a", "b", null].map((way) => wayOut(sort, way).y - sort.y);
  assert.deepEqual([...heights].sort((a, b) => a - b), heights);
  assert.equal(new Set(heights).size, 3);
  assert.ok(heights[2] < boxHeight(sort));
  const area = around(flow.boxes, 10);
  assert.deepEqual([area.x, area.y, area.x + area.width], [-10, -10, 600]);
});

test("words and durations", () => {
  assert.deepEqual(wordsOf(" tradui, , c'est quoi ,"), ["tradui", "c'est quoi"]);
  assert.deepEqual([lapse(850, "fr"), lapse(4_240, "fr"), lapse(4_240, "en"), lapse(125_000, "fr")], ["850 ms", "4,2 s", "4.2 s", "2 min 05"]);
});
