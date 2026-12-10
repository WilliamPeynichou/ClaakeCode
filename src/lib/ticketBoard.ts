import type { TicketAdminSummary, TicketStatus } from "../types";

export const BOARD_STATUSES: TicketStatus[] = ["new", "seen", "in_progress", "resolved", "rejected"];

export type KindFilter = "all" | TicketAdminSummary["kind"];

export function filterTickets(tickets: TicketAdminSummary[], query: string, kind: KindFilter): TicketAdminSummary[] {
  const needle = query.trim().toLowerCase();
  return tickets.filter((ticket) => {
    if (kind !== "all" && ticket.kind !== kind) return false;
    if (!needle) return true;
    return [ticket.description, ticket.login ?? "", ticket.id, ticket.fixBranch ?? ""].some((field) => field.toLowerCase().includes(needle));
  });
}

/** One column per status, newest ticket first. */
export function groupByStatus(tickets: TicketAdminSummary[]): Record<TicketStatus, TicketAdminSummary[]> {
  const columns = Object.fromEntries(BOARD_STATUSES.map((status) => [status, [] as TicketAdminSummary[]])) as Record<TicketStatus, TicketAdminSummary[]>;
  for (const ticket of [...tickets].sort((a, b) => b.createdAtMs - a.createdAtMs)) columns[ticket.status]?.push(ticket);
  return columns;
}
