import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { open } from "@tauri-apps/plugin-dialog";
import type { AccountStatus, TicketMessage, TicketPublic } from "../types";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";
import { useTicketRefresh } from "../lib/ticketEvents";

const MAX_SCREENSHOTS = 3;
const MAX_DESCRIPTION = 5000;

type Props = { account: AccountStatus | null };

export function SupportSection({ account }: Props) {
  const all = useT();
  const t = all.sections.support;
  const [kind, setKind] = useState<"bug" | "contact">("bug");
  const [description, setDescription] = useState("");
  const [screenshots, setScreenshots] = useState<string[]>([]);
  const [includeLogs, setIncludeLogs] = useState(false);
  const [logs, setLogs] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const [status, setStatus] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [tickets, setTickets] = useState<TicketPublic[]>([]);
  const [openId, setOpenId] = useState<string | null>(null);

  const loadTickets = useCallback(async () => {
    try {
      setTickets(await api.ticketsMine());
    } catch (err) {
      setStatus({ tone: "error", text: String(err) });
    }
  }, []);
  useEffect(() => {
    void loadTickets();
  }, [loadTickets, account?.signedIn]);
  useTicketRefresh(loadTickets);

  useEffect(() => {
    if (!includeLogs) return;
    let cancelled = false;
    api.ticketLogsPreview().then((text) => !cancelled && setLogs(text)).catch(() => !cancelled && setLogs(""));
    return () => {
      cancelled = true;
    };
  }, [includeLogs]);

  const pickScreenshots = async () => {
    const picked = await open({ multiple: true, filters: [{ name: "PNG / JPEG", extensions: ["png", "jpg", "jpeg"] }] });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    setScreenshots((current) => [...new Set([...current, ...paths])].slice(0, MAX_SCREENSHOTS));
  };

  const send = async () => {
    setSending(true);
    setStatus(null);
    try {
      await api.ticketCreate({ kind, description, screenshotPaths: screenshots, includeLogs });
      setDescription("");
      setScreenshots([]);
      setIncludeLogs(false);
      setStatus({ tone: "ok", text: t.sent });
      await loadTickets();
    } catch (err) {
      setStatus({ tone: "error", text: String(err) });
    } finally {
      setSending(false);
    }
  };

  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

  return (
    <div className="settings-pane__body settings-pane__body--prod">
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h2 className="settings-pane__title">{all.settings.nav.support}</h2>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
      </header>

      <div className="settings-pane__database-block">
        <div className="settings-pane__actions" role="radiogroup" aria-label={t.kind}>
          {(["bug", "contact"] as const).map((value) => (
            <button
              key={value}
              type="button"
              role="radio"
              aria-checked={kind === value}
              className={`settings-pane__btn${kind === value ? " settings-pane__btn--primary" : ""}`}
              onClick={() => setKind(value)}
            >
              {value === "bug" ? t.kindBug : t.kindContact}
            </button>
          ))}
        </div>
        <label className="support-field">
          <span>{t.description}</span>
          <textarea
            rows={6}
            maxLength={MAX_DESCRIPTION}
            placeholder={t.descriptionPlaceholder}
            value={description}
            disabled={sending}
            onChange={(event) => setDescription(event.target.value)}
          />
        </label>

        <div className="support-field">
          <span>{t.screenshots}</span>
          <div className="settings-pane__actions">
            <button type="button" className="settings-pane__btn" disabled={sending || screenshots.length >= MAX_SCREENSHOTS} onClick={() => void pickScreenshots()}>
              <Icon icon="solar:gallery-add-linear" width={16} /> {t.addScreenshots}
            </button>
            {screenshots.map((path) => (
              <button key={path} type="button" className="settings-pane__btn" title={t.removeScreenshot} onClick={() => setScreenshots((c) => c.filter((p) => p !== path))}>
                {fileName(path)} ✕
              </button>
            ))}
          </div>
        </div>

        <label className="support-check">
          <input type="checkbox" checked={includeLogs} disabled={sending} onChange={(event) => setIncludeLogs(event.target.checked)} />
          <span>{t.includeLogs}</span>
        </label>
        {includeLogs ? (
          <>
            <p className="settings-pane__database-help">{t.logsHelp}</p>
            <pre className="support-logs" data-testid="logs-preview">{logs === null ? "…" : logs || t.logsEmpty}</pre>
          </>
        ) : null}

        <div className="settings-pane__actions">
          <button type="button" className="settings-pane__btn settings-pane__btn--primary" disabled={sending || description.trim().length === 0} onClick={() => void send()}>
            {sending ? t.sending : t.send}
          </button>
        </div>
        {!account?.signedIn ? <p className="settings-pane__database-help">{t.anonymousKeyHelp}</p> : null}
        {status ? <p className="settings-pane__status" data-tone={status.tone}>{status.text}</p> : null}
      </div>

      <div className="settings-pane__database-block">
        <div className="settings-pane__detail-head">
          <div className="settings-pane__detail-title">{t.myTickets}</div>
          <button type="button" className="settings-pane__btn" onClick={() => void loadTickets()}>
            <Icon icon="solar:refresh-linear" width={16} /> {t.refresh}
          </button>
        </div>
        {tickets.length === 0 ? <p className="settings-pane__database-help">{t.noTickets}</p> : null}
        <ul className="support-tickets">
          {tickets.map((ticket) => (
            <li key={ticket.id} data-testid="my-ticket">
              <button type="button" className="support-ticket" onClick={() => setOpenId(openId === ticket.id ? null : ticket.id)}>
                <span className="support-ticket__text">{ticket.description}</span>
                <span className="settings-pane__chip" data-tone={ticket.status === "resolved" ? "ok" : undefined}>
                  {t.status[ticket.status]}
                  {ticket.status === "resolved" && ticket.fixedInVersion ? ` · ${t.fixedIn(ticket.fixedInVersion)}` : ""}
                  {ticket.status === "resolved" && ticket.fixAvailability ? ` · ${t.fixAvailability[ticket.fixAvailability]}` : ""}
                </span>
              </button>
              {openId === ticket.id && ticket.messagingEnabled ? <Thread ticketId={ticket.id} signedIn={!!account?.signedIn} /> : null}
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}

function Thread({ ticketId, signedIn }: { ticketId: string; signedIn: boolean }) {
  const t = useT().sections.support;
  const [messages, setMessages] = useState<TicketMessage[] | null>(null);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setMessages(await api.ticketMessages(ticketId));
    } catch (err) {
      setError(String(err));
    }
  }, [ticketId]);
  useEffect(() => {
    if (signedIn) void load();
  }, [load, signedIn]);
  useTicketRefresh(load, signedIn);

  if (!signedIn) return <p className="settings-pane__database-help">{t.messagesAccountOnly}</p>;

  const reply = async () => {
    try {
      await api.ticketReply(ticketId, text);
      setText("");
      await load();
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="support-thread" data-testid="ticket-thread">
      <div className="settings-pane__detail-title">{t.messages}</div>
      {messages?.length === 0 ? <p className="settings-pane__database-help">{t.noMessages}</p> : null}
      {messages?.map((message) => (
        <p key={message.id} className="support-message" data-from={message.from}>
          <strong>{message.from === "admin" ? t.fromAdmin : t.fromUser}</strong> {message.text}
        </p>
      ))}
      <textarea rows={2} maxLength={2000} placeholder={t.replyPlaceholder} value={text} onChange={(event) => setText(event.target.value)} />
      <div className="settings-pane__actions">
        <button type="button" className="settings-pane__btn" disabled={text.trim().length === 0} onClick={() => void reply()}>
          {t.reply}
        </button>
      </div>
      {error ? <p className="settings-pane__status" data-tone="error">{error}</p> : null}
    </div>
  );
}
