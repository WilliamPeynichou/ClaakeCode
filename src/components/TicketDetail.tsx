import { useState } from "react";
import { Icon } from "@iconify/react";
import type { TicketAdminDetail, TicketStatus } from "../types";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";
import { BOARD_STATUSES } from "../lib/ticketBoard";
import { TicketGitPanel } from "./TicketGitPanel";

type Props = {
  detail: TicketAdminDetail;
  workspacePath: string;
  onClose: () => void;
  onChange: (detail: TicketAdminDetail) => void;
  onFix: (ticketId: string) => void;
  onOpenChat: (worktreePath: string) => Promise<boolean>;
  onError: (message: string | null) => void;
};

export function TicketDetail({ detail, workspacePath, onClose, onChange, onFix, onOpenChat, onError }: Props) {
  const all = useT();
  const t = all.sections.adminTickets;
  const labels = all.sections.support.status;
  const [version, setVersion] = useState(detail.fixedInVersion ?? "");
  const [reply, setReply] = useState("");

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

  // The workspace creates the RLM chat first, then links its branch to the ticket.
  const fix = () => {
    onError(null);
    onFix(detail.id);
  };

  return (
    <div className="settings-pane__database-block" data-testid="admin-ticket-detail">
      <div className="settings-pane__actions">
        <button type="button" className="settings-pane__btn" onClick={onClose}>
          <Icon icon="solar:close-circle-linear" width={16} /> {t.board.close}
        </button>
        <button type="button" className="settings-pane__btn settings-pane__btn--primary" title={t.fixHelp} disabled={detail.kind !== "bug"} onClick={fix}>
          <Icon icon="solar:wrench-linear" width={16} /> {t.fix}
        </button>
      </div>
      <p className="settings-pane__database-help">
        {t.author}: {detail.login ?? t.anonymous} · {t.version}: {detail.appVersion} · {t.os}: {detail.os}
        {detail.fixBranch ? ` · ${t.fixBranch}: ${detail.fixBranch}` : ""}
      </p>
      <div className="settings-pane__detail-title">{t.description}</div>
      <pre className="support-logs">{detail.description}</pre>

      <label className="support-field">
        <span>{t.statusLabel}</span>
        <select value={detail.status} onChange={(event) => void update({ status: event.target.value as TicketStatus })}>
          {BOARD_STATUSES.map((status) => (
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
      {detail.fixBranch ? (
        <TicketGitPanel
          workspacePath={workspacePath}
          branch={detail.fixBranch}
          resolved={detail.status === "resolved"}
          onOpenChat={onOpenChat}
          onMarkResolved={() => void update({ status: "resolved", fixedInVersion: version })}
          onError={onError}
        />
      ) : null}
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
