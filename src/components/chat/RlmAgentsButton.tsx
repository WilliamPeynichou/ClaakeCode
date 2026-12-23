import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useT } from "../../lib/i18n";
import type { RlmAgentInfo } from "../../types";

/** The direct sub-agents of an RLM chat: a quiet button in the composer, the list on demand. */
export function RlmAgentsButton({ agents = [] }: { agents?: RlmAgentInfo[] }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const listId = useId();

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setOpen(false);
      buttonRef.current?.focus();
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  if (agents.length === 0) return null;
  const labels = t.chat.rlmAgents;
  const withStatus = (status: RlmAgentInfo["status"]) => agents.filter((agent) => agent.status === status);
  const running = withStatus("running");
  const completed = withStatus("completed");
  const failed = withStatus("error");
  const summary = [
    running.length > 0 && labels.runningCount(running.length),
    completed.length > 0 && labels.completedCount(completed.length),
    failed.length > 0 && labels.errorCount(failed.length),
  ]
    .filter(Boolean)
    .join(" · ");
  const title = `${labels.label} · ${summary}`;
  return (
    <div className="rlm-agents" ref={rootRef}>
      <button
        type="button"
        ref={buttonRef}
        className="composer__iconbtn"
        aria-label={title}
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        onClick={() => setOpen(!open)}
      >
        <Icon icon="solar:users-group-rounded-linear" width={16} height={16} />
        {running.length > 0 && <span className="rlm-agents__count">{running.length}</span>}
        {!open && (
          <span className="composer__iconbtn-tip" role="tooltip" aria-hidden="true">
            {title}
          </span>
        )}
      </button>
      {open && (
        <div className="rlm-agents__popover" id={listId}>
          <div className="rlm-agents__head">
            <span className="rlm-agents__title">{labels.label}</span>
            <span>{summary}</span>
          </div>
          <div className="rlm-agents__list" role="list" aria-label={labels.label}>
            {[...running, ...completed, ...failed].map((agent) => (
              <div key={agent.id} className="rlm-agents__item" role="listitem" data-status={agent.status} data-agent-id={agent.id}>
                <span className="rlm-agents__dot" aria-hidden="true" />
                <span className="rlm-agents__name">{agent.name}</span>
                <span className="rlm-agents__model" title={agent.model}>
                  {agent.model.split("/").pop()}
                </span>
                <span className="rlm-agents__status">{labels[agent.status]}</span>
                {agent.activity && (
                  <span className="rlm-agents__activity" title={agent.activity}>
                    {agent.activity}
                  </span>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
