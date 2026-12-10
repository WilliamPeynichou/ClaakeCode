import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import type { TicketAdminDetail, TicketAdminSummary, TicketStatus } from "../types";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";
import { useTicketRefresh } from "../lib/ticketEvents";
import { BOARD_STATUSES, filterTickets, groupByStatus, type KindFilter } from "../lib/ticketBoard";
import { TicketDetail } from "./TicketDetail";

type Props = {
  workspacePath: string;
  /** Starts the fix in a new RLM chat of the current workspace. */
  onFix: (ticketId: string) => void;
  /** Starts the triage agent on a snapshot of the open tickets in a new RLM chat. */
  onTriage: () => void;
  /** Switches to the RLM chat that works in this worktree. */
  onOpenChat: (worktreePath: string) => Promise<boolean>;
};

export function TicketsBoard({ workspacePath, onFix, onTriage, onOpenChat }: Props) {
  const all = useT();
  const t = all.sections.adminTickets;
  const labels = all.sections.support.status;
  const [tickets, setTickets] = useState<TicketAdminSummary[]>([]);
  const [detail, setDetail] = useState<TicketAdminDetail | null>(null);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setTickets(await api.adminTicketsList());
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  useTicketRefresh(async () => {
    await load();
    const id = detail?.id;
    if (!id) return;
    try {
      const refreshed = await api.adminTicketGet(id);
      setDetail((current) => (current?.id === id ? refreshed : current));
    } catch (err) {
      setError(String(err));
    }
  });

  const openTicket = async (id: string) => {
    try {
      setDetail(await api.adminTicketGet(id));
    } catch (err) {
      setError(String(err));
    }
  };

  const changeDetail = (next: TicketAdminDetail) => {
    setDetail(next);
    setTickets((current) => current.map((ticket) => (ticket.id === next.id ? { ...ticket, ...next } : ticket)));
  };

  const move = async (id: string, status: TicketStatus) => {
    try {
      const updated = await api.adminTicketUpdate({ id, status });
      setTickets((current) => current.map((ticket) => (ticket.id === id ? { ...ticket, ...updated } : ticket)));
      setDetail((current) => (current?.id === id ? { ...current, ...updated } : current));
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  };

  const columns = groupByStatus(filterTickets(tickets, query, kind));

  return (
    <div className="settings-pane__body settings-pane__body--prod tickets-board" data-testid="tickets-board">
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h2 className="settings-pane__title">{all.settings.nav.adminTickets}</h2>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
        <button type="button" className="settings-pane__btn" title={t.board.agentHelp} onClick={onTriage}>
          <Icon icon="solar:magic-stick-3-linear" width={16} /> {t.board.agent}
        </button>
        <button type="button" className="settings-pane__btn" onClick={() => void load()}>
          <Icon icon="solar:refresh-linear" width={16} /> {all.sections.support.refresh}
        </button>
      </header>
      {error ? <p className="settings-pane__status" data-tone="error">{error}</p> : null}
      <div className="tickets-board__toolbar">
        <input type="search" aria-label={t.board.search} placeholder={t.board.searchPlaceholder} value={query} onChange={(event) => setQuery(event.target.value)} />
        <select aria-label={t.board.kindLabel} value={kind} onChange={(event) => setKind(event.target.value as KindFilter)}>
          <option value="all">{t.board.kindAll}</option>
          <option value="bug">{t.board.kinds.bug}</option>
          <option value="contact">{t.board.kinds.contact}</option>
        </select>
      </div>
      <div className="tickets-board__body">
        <div className="tickets-board__columns">
          {BOARD_STATUSES.map((status) => (
            <section key={status} className="tickets-board__column" data-status={status} aria-label={labels[status]}>
              <h3 className="tickets-board__column-title">
                {labels[status]} <span className="settings-pane__chip" data-testid="column-count">{columns[status].length}</span>
              </h3>
              {columns[status].length === 0 ? <p className="settings-pane__database-help">{t.board.emptyColumn}</p> : null}
              {columns[status].map((ticket) => (
                <div key={ticket.id} className="tickets-board__card" data-selected={detail?.id === ticket.id ? "true" : "false"}>
                  <button type="button" className="support-ticket" data-testid="admin-ticket" onClick={() => void openTicket(ticket.id)}>
                    <span className="tickets-board__card-text">{ticket.description}</span>
                    <span className="support-ticket__meta">
                      {ticket.login ?? t.anonymous} · v{ticket.appVersion}
                      {ticket.kind !== "bug" ? ` · ${t.board.kinds[ticket.kind]}` : ""}
                      {ticket.fixBranch ? " · git" : ""}
                    </span>
                  </button>
                  <select aria-label={t.board.moveTo} value={ticket.status} onChange={(event) => void move(ticket.id, event.target.value as TicketStatus)}>
                    {BOARD_STATUSES.map((target) => (
                      <option key={target} value={target}>{labels[target]}</option>
                    ))}
                  </select>
                </div>
              ))}
            </section>
          ))}
        </div>
        {detail ? (
          <aside className="tickets-board__detail">
            <TicketDetail
              key={detail.id}
              detail={detail}
              workspacePath={workspacePath}
              onClose={() => setDetail(null)}
              onChange={changeDetail}
              onFix={onFix}
              onOpenChat={onOpenChat}
              onError={setError}
            />
          </aside>
        ) : null}
      </div>
    </div>
  );
}
