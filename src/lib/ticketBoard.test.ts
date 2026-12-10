import { test } from "node:test";
import assert from "node:assert/strict";
import type { TicketAdminSummary } from "../types";
import { filterTickets, groupByStatus } from "./ticketBoard";

const ticket = (id: string, patch: Partial<TicketAdminSummary>): TicketAdminSummary => ({
  id, kind: "bug", description: `desc ${id}`, status: "new", fixedInVersion: null, messagingEnabled: false,
  createdAtMs: 0, updatedAtMs: 0, login: null, appVersion: "0.6.0", os: "macos", hasLogs: false, attachmentCount: 0, fixBranch: null,
  ...patch,
});

const tickets = [
  ticket("a", { createdAtMs: 1, description: "Crash au démarrage", login: "Octocat" }),
  ticket("b", { createdAtMs: 3, status: "in_progress", fixBranch: "claakecode/rlm-9" }),
  ticket("c", { createdAtMs: 2, kind: "contact", description: "Une idée" }),
  ticket("d", { createdAtMs: 4, status: "resolved" }),
];

test("groupByStatus fills every column and sorts newest first", () => {
  const columns = groupByStatus(tickets);
  assert.deepEqual(columns.new.map((t) => t.id), ["c", "a"]);
  assert.deepEqual(columns.in_progress.map((t) => t.id), ["b"]);
  assert.deepEqual(columns.seen, []);
  assert.deepEqual(columns.rejected, []);
});

test("filterTickets matches text case-insensitively across description, author, id and branch", () => {
  assert.deepEqual(filterTickets(tickets, "  DÉMARRAGE ", "all").map((t) => t.id), ["a"]);
  assert.deepEqual(filterTickets(tickets, "octocat", "all").map((t) => t.id), ["a"]);
  assert.deepEqual(filterTickets(tickets, "rlm-9", "all").map((t) => t.id), ["b"]);
  assert.equal(filterTickets(tickets, "", "all").length, 4);
});

test("filterTickets narrows by kind", () => {
  assert.deepEqual(filterTickets(tickets, "", "contact").map((t) => t.id), ["c"]);
  assert.deepEqual(filterTickets(tickets, "idée", "bug"), []);
});
