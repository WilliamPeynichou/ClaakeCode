import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import type { TicketAdminDetail, TicketAdminSummary, TicketStatus } from "../types";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";
import { useTicketRefresh } from "../lib/ticketEvents";

const STATUSES: TicketStatus[] = ["new", "seen", "in_progress", "resolved", "rejected"];

type Props = {
  /** Starts the fix in a new RLM chat of the current workspace. */
  onFix: (ticketId: string) => void;
};

export function AdminTicketsSection({ onFix }: Props) {
  const all = useT();
  const t = all.sections.adminTickets;
  const labels = all.sections.support.status;
  const [filter, setFilter] = useState<TicketStatus | "">("");
  const [tickets, setTickets] = useState<TicketAdminSummary[]>([]);
  const [detail, setDetail] = useState<TicketAdminDetail | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setTickets(await api.adminTicketsList(filter || undefined));
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, [filter]);
  useEffect(() => {
    void load();
  }, [load]);

  useTicketRefresh(async () => {
    await load();
    const id = detail?.id;
    if (!id) return;
    try {
      const refreshed = await api.adminTicketGet(id);
      setDetail((current) => current?.id === id ? refreshed : current);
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

  return (
    <div className="settings-pane__body settings-pane__body--prod">
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h2 className="settings-pane__title">{all.settings.nav.adminTickets}</h2>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
        <button type="button" className="settings-pane__btn" onClick={() => void load()}>
          <Icon icon="solar:refresh-linear" width={16} /> {all.sections.support.refresh}
        </button>
      </header>
      {error ? <p className="settings-pane__status" data-tone="error">{error}</p> : null}
      {detail ? (
        <TicketDetail
          detail={detail}
          onBack={() => {
            setDetail(null);
            void load();
          }}
          onChange={setDetail}
          onFix={onFix}
          onError={setError}
        />
      ) : (
        <div className="settings-pane__database-block">
          <label className="support-field">
            <span>{t.filter}</span>
            <select value={filter} onChange={(event) => setFilter(event.target.value as TicketStatus | "")}>
              <option value="">{t.all}</option>
              {STATUSES.map((status) => (
                <option key={status} value={status}>{labels[status]}</option>
              ))}
            </select>
          </label>
          {tickets.length === 0 ? <p className="settings-pane__database-help">{t.empty}</p> : null}
          <ul className="support-tickets">
            {tickets.map((ticket) => (
              <li key={ticket.id} data-testid="admin-ticket">
                <button type="button" className="support-ticket" onClick={() => void openTicket(ticket.id)}>
                  <span className="support-ticket__text">{ticket.description}</span>
                  <span className="support-ticket__meta">{ticket.login ?? t.anonymous} · v{ticket.appVersion}</span>
                  <span className="settings-pane__chip">{labels[ticket.status]}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

type DetailProps = {
  detail: TicketAdminDetail;
  onBack: () => void;
  onChange: (detail: TicketAdminDetail) => void;
  onFix: (ticketId: string) => void;
  onError: (message: string | null) => void;
};

function TicketDetail({ detail, onBack, onChange, onFix, onError }: DetailProps) {
  const all = useT();
  const t = all.sections.adminTickets;
  const labels = all.sections.support.status;
  const [version, setVersion] = useState(detail.fixedInVersion ?? "");
  const [reply, setReply] = useState("");
  const [note, setNote] = useState<string | null>(null);

  const update = async (patch: { status?: TicketStatus; fixedInVersion?: string; messagingEnabled?: boolean }) => {
    try {
      const ticket = await api.adminTicketUpdate({ id: detail.id, ...patch });
      onChange({ ...detail, ...ticket });
      onError(null);
    } catch (err) {
      onError(String(err));
    }
  };

  const sendReply = async () => {
    try {
      await api.adminTicketReply(detail.id, reply);
      setReply("");
      onChange(await api.adminTicketGet(detail.id));
    } catch (err) {
      onError(String(err));
    }
  };

  const fix = async () => {
    try {
      await api.adminTicketFix(detail.id);
      onChange(await api.adminTicketGet(detail.id));
      setNote(t.fixStarted);
      onFix(detail.id);
    } catch (err) {
      onError(String(err));
    }
  };

  return (
    <div className="settings-pane__database-block" data-testid="admin-ticket-detail">
      <div className="settings-pane__actions">
        <button type="button" className="settings-pane__btn" onClick={onBack}>
          <Icon icon="solar:alt-arrow-left-linear" width={16} /> {t.back}
        </button>
        <button type="button" className="settings-pane__btn settings-pane__btn--primary" title={t.fixHelp} disabled={detail.kind !== "bug"} onClick={() => void fix()}>
          <Icon icon="solar:wrench-linear" width={16} /> {t.fix}
        </button>
      </div>
      {note ? <p className="settings-pane__status" data-tone="ok">{note}</p> : null}
      <p className="settings-pane__database-help">
        {t.author}: {detail.login ?? t.anonymous} · {t.version}: {detail.appVersion} · {t.os}: {detail.os}
        {detail.fixBranch ? ` · ${t.fixBranch}: ${detail.fixBranch}` : ""}
      </p>
      <div className="settings-pane__detail-title">{t.description}</div>
      <pre className="support-logs">{detail.description}</pre>

      <label className="support-field">
        <span>{t.statusLabel}</span>
        <select value={detail.status} onChange={(event) => void update({ status: event.target.value as TicketStatus })}>
          {STATUSES.map((status) => (
            <option key={status} value={status}>{labels[status]}</option>
          ))}
        </select>
      </label>
      <div className="support-field">
        <span>{t.fixedInVersion}</span>
        <div className="settings-pane__actions">
          <input type="text" value={version} placeholder={t.fixedInPlaceholder} onChange={(event) => setVersion(event.target.value)} />
          <button type="button" className="settings-pane__btn" onClick={() => void update({ fixedInVersion: version })}>{t.saveVersion}</button>
        </div>
      </div>
      <label className="support-check">
        <input type="checkbox" checked={detail.messagingEnabled} onChange={(event) => void update({ messagingEnabled: event.target.checked })} />
        <span>{t.messaging}</span>
      </label>
      {detail.messagingEnabled && !detail.login ? <p className="settings-pane__database-help">{t.messagingAnonymous}</p> : null}

      <div className="settings-pane__detail-title">{t.logs}</div>
      <pre className="support-logs">{detail.logs || t.noLogs}</pre>

      {detail.attachments.length > 0 ? (
        <>
          <div className="settings-pane__detail-title">{t.attachments}</div>
          <div className="support-attachments">
            {detail.attachments.map((file) => (
              <img key={file.name} alt={file.name} src={`data:${file.mediaType};base64,${file.dataBase64}`} />
            ))}
          </div>
        </>
      ) : null}

      <div className="settings-pane__detail-title">{t.messages}</div>
      {detail.messages.map((message) => (
        <p key={message.id} className="support-message" data-from={message.from}>
          <strong>{message.from === "admin" ? all.sections.support.fromAdmin : detail.login ?? t.anonymous}</strong> {message.text}
        </p>
      ))}
      {detail.messagingEnabled ? (
        <>
          <textarea rows={2} maxLength={2000} placeholder={t.replyPlaceholder} value={reply} onChange={(event) => setReply(event.target.value)} />
          <div className="settings-pane__actions">
            <button type="button" className="settings-pane__btn" disabled={reply.trim().length === 0} onClick={() => void sendReply()}>{t.reply}</button>
          </div>
        </>
      ) : null}
    </div>
  );
}
