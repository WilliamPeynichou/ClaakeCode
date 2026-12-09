import { useMemo, useState } from "react";
import { useT } from "../lib/i18n";
import type { DiagnosticsSnapshot } from "../lib/diagnostics";
import type { Problem } from "../lib/diagnostics";

export function ProblemsPanel({
  snapshot,
  onEnable,
  onDisable,
  onRerun,
  onOpen,
}: {
  snapshot: DiagnosticsSnapshot | null;
  onEnable: () => void;
  onDisable: () => void;
  onRerun: () => void;
  onOpen: (problem: Problem) => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const counts = useMemo(() => {
    const problems = snapshot?.problems ?? [];
    return {
      errors: problems.filter((p) => p.severity === "error").length,
      warnings: problems.filter((p) => p.severity === "warning").length,
    };
  }, [snapshot]);

  if (!snapshot?.registered) return null;

  const statusText = (status: string) => {
    const texts: Record<string, string> = {
      running: t.ide.problems.status_running,
      ok: t.ide.problems.status_ok,
      problems: t.ide.problems.status_problems,
      toolMissing: t.ide.problems.status_toolMissing,
      failed: t.ide.problems.status_failed,
      timedOut: t.ide.problems.status_timedOut,
      cancelled: t.ide.problems.status_cancelled,
    };
    return texts[status] ?? status;
  };

  const confirmEnable = () => {
    const ok = window.confirm(t.ide.problems.confirmEnable);
    if (ok) onEnable();
  };

  return (
    <div className="problems" data-open={open ? "true" : "false"}>
      <div className="problems__bar">
        <button type="button" className="problems__toggle" onClick={() => setOpen((v) => !v)} aria-expanded={open}>
          {t.ide.problems.title}
          {snapshot.enabled && (
            <span className="problems__counts">
              {t.ide.problems.counts(counts.errors, counts.warnings, snapshot.running)}
            </span>
          )}
        </button>
        {snapshot.enabled ? (
          <span className="problems__actions">
            <button type="button" className="problems__link" onClick={onRerun}>{t.ide.problems.rerun}</button>
            <button type="button" className="problems__link" onClick={onDisable}>{t.ide.problems.turnOff}</button>
          </span>
        ) : (
          <button type="button" className="problems__link" onClick={confirmEnable}>{t.ide.problems.turnOn}</button>
        )}
      </div>
      {open && snapshot.enabled && (
        <div className="problems__list">
          {snapshot.projects.map((project) => (
            <div key={project.root} className="problems__project" data-status={project.status}>
              {project.root} · {project.tool}: {statusText(project.status)}
              {project.message ? <pre>{project.message}</pre> : null}
            </div>
          ))}
          {snapshot.problems.map((problem, index) => (
            <button
              type="button"
              key={`${problem.path}:${problem.line}:${problem.column}:${index}`}
              className="problems__item"
              data-severity={problem.severity}
              onClick={() => onOpen(problem)}
            >
              <span className="problems__where">{problem.path}:{problem.line}:{problem.column}</span>
              <span className="problems__msg">{problem.message}</span>
              {problem.code ? <span className="problems__code">{problem.code}</span> : null}
            </button>
          ))}
          {snapshot.problems.length === 0 && snapshot.projects.length === 0 && (
            <div className="problems__project">{t.ide.problems.noProject}</div>
          )}
        </div>
      )}
    </div>
  );
}
