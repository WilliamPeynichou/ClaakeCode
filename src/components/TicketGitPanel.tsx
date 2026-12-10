import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import type { TicketBranchStatus } from "../types";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";

type Props = {
  workspacePath: string;
  branch: string;
  resolved: boolean;
  onOpenChat: (worktreePath: string) => Promise<boolean>;
  onMarkResolved: () => void;
  onError: (message: string | null) => void;
};

export function TicketGitPanel({ workspacePath, branch, resolved, onOpenChat, onMarkResolved, onError }: Props) {
  const all = useT();
  const t = all.sections.adminTickets.git;
  const [status, setStatus] = useState<TicketBranchStatus | null>(null);
  const [diff, setDiff] = useState<{ text: string; truncated: boolean } | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setStatus(await api.ticketBranchStatus(workspacePath, branch));
      onError(null);
    } catch (err) {
      onError(t.failed(String(err)));
    }
  }, [workspacePath, branch, onError, t]);

  useEffect(() => {
    setStatus(null);
    setDiff(null);
    void refresh();
  }, [refresh]);

  const toggleDiff = async () => {
    if (diff) {
      setDiff(null);
      return;
    }
    try {
      const result = await api.ticketBranchDiff(workspacePath, branch);
      setDiff({ text: result.diff, truncated: result.truncated });
    } catch (err) {
      onError(t.failed(String(err)));
    }
  };

  const openChat = async (worktreePath: string | null) => {
    if (!worktreePath) return;
    if (!(await onOpenChat(worktreePath))) onError(all.sections.adminTickets.board.chatNotFound);
  };

  const merge = async () => {
    if (!status || !window.confirm(t.mergeConfirm(branch, status.defaultBranch))) return;
    setBusy(true);
    try {
      setStatus(await api.ticketBranchMerge(workspacePath, branch));
      setDiff(null);
      onError(null);
    } catch (err) {
      onError(t.failed(String(err)));
      await refresh();
    } finally {
      setBusy(false);
    }
  };

  const blocked = !status ? null
    : status.merged || status.commits.length === 0 ? t.blockedNothing
    : status.uncommitted > 0 ? t.blockedBranch
    : !status.mainClean ? t.blockedMain(status.defaultBranch)
    : null;

  return (
    <div className="ticket-git" data-testid="ticket-git">
      <div className="settings-pane__detail-title">
        {t.title}
        <button type="button" className="settings-pane__btn" onClick={() => void refresh()} title={all.sections.support.refresh}>
          <Icon icon="solar:refresh-linear" width={14} />
        </button>
      </div>
      {!status ? null : !status.exists ? (
        <p className="settings-pane__database-help">{t.branchMissing(branch)}</p>
      ) : (
        <>
          <p className="settings-pane__database-help">
            <span className="settings-pane__chip" data-tone={status.merged ? "ok" : "pending"}>
              {status.merged ? t.merged(status.defaultBranch) : t.notMerged(status.defaultBranch)}
            </span>{" "}
            {t.worktree}: {status.worktreePath ?? t.noWorktree}
          </p>
          <p className="settings-pane__database-help">
            {t.commits(status.commits.length, status.defaultBranch)}
            {status.files > 0 ? ` · ${t.stat(status.files, status.insertions, status.deletions)}` : ""}
            {status.worktreePath ? ` · ${t.uncommitted(status.uncommitted)}` : ""}
          </p>
          {status.commits.length > 0 ? (
            <ul className="ticket-git__commits">
              {status.commits.map((commit) => (
                <li key={commit.hash}>
                  <code>{commit.hash}</code> {commit.subject} <span className="support-ticket__meta">{commit.date.slice(0, 10)}</span>
                </li>
              ))}
            </ul>
          ) : null}
          <div className="settings-pane__actions">
            <button type="button" className="settings-pane__btn" disabled={!status.worktreePath} onClick={() => void openChat(status.worktreePath)}>
              <Icon icon="solar:chat-round-dots-linear" width={16} /> {t.openChat}
            </button>
            <button type="button" className="settings-pane__btn" onClick={() => void toggleDiff()}>
              <Icon icon="solar:code-file-linear" width={16} /> {diff ? t.hideDiff : t.showDiff}
            </button>
            <button type="button" className="settings-pane__btn settings-pane__btn--primary" title={blocked ?? t.mergeHelp(status.defaultBranch)} disabled={busy || blocked !== null} onClick={() => void merge()}>
              <Icon icon="solar:code-circle-linear" width={16} /> {t.merge(status.defaultBranch)}
            </button>
            {status.merged && !resolved ? (
              <button type="button" className="settings-pane__btn" title={t.markResolvedHelp} onClick={onMarkResolved}>
                <Icon icon="solar:check-circle-linear" width={16} /> {t.markResolved}
              </button>
            ) : null}
          </div>
          {blocked && !status.merged ? <p className="settings-pane__database-help">{blocked}</p> : null}
          {diff ? (
            <>
              <pre className="support-logs ticket-git__diff" data-testid="ticket-diff">{diff.text || t.diffEmpty}</pre>
              {diff.truncated ? <p className="settings-pane__database-help">{t.diffTruncated}</p> : null}
            </>
          ) : null}
        </>
      )}
    </div>
  );
}
