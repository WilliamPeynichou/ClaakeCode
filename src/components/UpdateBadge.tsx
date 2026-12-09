import { inline, parseReleaseNotes } from "./UpdaterLockScreen";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import type { UpdateInfo, UpdateProgress } from "../types";
import { useT } from "../lib/i18n";
import type { Messages } from "../i18n/en";

type Status =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "available"; info: UpdateInfo }
  | { kind: "downloading"; info: UpdateInfo; downloaded: number; total: number | null }
  | { kind: "ready"; info: UpdateInfo }
  | { kind: "error"; message: string };

/// Background check cadence once the app has booted.
const CHECK_INTERVAL_MS = 30 * 60 * 1000; // 30 min

/// Tauri events emitted by `src-tauri/src/updater.rs`.
const PROGRESS_EVENT = "updater://progress";
const FINISHED_EVENT = "updater://finished";

/// Titlebar affordance that surfaces auto-updates. Stays hidden when the app
/// is on the latest version; expands into a pill + popover when an update is
/// available, downloading, or ready to install.
export function UpdateBadge() {
  const t = useT();
  const [status, setStatus] = useState<Status>({ kind: "idle" });
  const [open, setOpen] = useState(false);

  // We keep the interval id around so manual checks reset the cadence.
  const intervalRef = useRef<number | null>(null);
  // Latest info snapshot — used to keep the popover content after a download
  // mutates the status into `ready`.
  const lastInfoRef = useRef<UpdateInfo | null>(null);

  const runCheck = useCallback(
    async ({ silent = false }: { silent?: boolean } = {}) => {
      // Don't clobber an in-flight download with a check result.
      setStatus((current) =>
        current.kind === "downloading" || current.kind === "ready"
          ? current
          : silent
            ? current
            : { kind: "checking" },
      );
      try {
        const info = await api.checkForUpdate();
        lastInfoRef.current = info;
        setStatus((current) => {
          if (current.kind === "downloading" || current.kind === "ready") {
            return current;
          }
          if (info.available && info.version) {
            return { kind: "available", info };
          }
          return { kind: "idle" };
        });
      } catch (err) {
        // Silent failures (background poll) shouldn't surface; only manual
        // checks should turn into a visible error pill.
        if (!silent) {
          setStatus({ kind: "error", message: String(err) });
        }
      }
    },
    [],
  );

  // Boot: first check + 30 min interval. We re-check on focus too so a long-
  // running session doesn't miss a release.
  useEffect(() => {
    void runCheck({ silent: true });
    intervalRef.current = window.setInterval(() => {
      void runCheck({ silent: true });
    }, CHECK_INTERVAL_MS);

    const onFocus = () => {
      void runCheck({ silent: true });
    };
    window.addEventListener("focus", onFocus);

    return () => {
      if (intervalRef.current !== null) {
        window.clearInterval(intervalRef.current);
        intervalRef.current = null;
      }
      window.removeEventListener("focus", onFocus);
    };
  }, [runCheck]);

  // Subscribe to backend progress events while mounted.
  useEffect(() => {
    let progressUnlisten: UnlistenFn | null = null;
    let finishedUnlisten: UnlistenFn | null = null;

    (async () => {
      progressUnlisten = await listen<UpdateProgress>(PROGRESS_EVENT, (e) => {
        setStatus((current) => {
          if (current.kind !== "downloading") return current;
          return {
            kind: "downloading",
            info: current.info,
            downloaded: e.payload.downloaded,
            total: e.payload.total,
          };
        });
      });
      finishedUnlisten = await listen(FINISHED_EVENT, () => {
        setStatus((current) => {
          const info = current.kind === "downloading" ? current.info : lastInfoRef.current;
          if (!info) return { kind: "idle" };
          return { kind: "ready", info };
        });
      });
    })();

    return () => {
      progressUnlisten?.();
      finishedUnlisten?.();
    };
  }, []);

  // Close the popover when clicking outside.
  const wrapRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    if (!open) return;
    const onDocClick = (ev: MouseEvent) => {
      if (!wrapRef.current) return;
      if (!wrapRef.current.contains(ev.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, [open]);

  const onInstall = useCallback(async () => {
    const info = lastInfoRef.current;
    if (!info) return;
    // Hand off to the global <UpdaterLockScreen />: <App /> listens for
    // this event, swaps the whole window to the lock screen, and the
    // lock screen auto-starts the install. We don't kick the local
    // `downloading` state — by the next frame this <UpdateBadge /> is
    // unmounted along with the Workspace.
    window.dispatchEvent(
      new CustomEvent<{ info: UpdateInfo }>("claakecode:install-update", {
        detail: { info },
      }),
    );
    setOpen(false);
  }, []);

  const onRestart = useCallback(async () => {
    try {
      await api.restartForUpdate();
    } catch (err) {
      setStatus({ kind: "error", message: String(err) });
    }
  }, []);

  const onPillClick = useCallback(() => {
    if (status.kind === "error") {
      // Retry path: re-run a check.
      void runCheck();
      return;
    }
    if (status.kind === "ready") {
      void onRestart();
      return;
    }
    if (status.kind === "available") {
      setOpen((value) => !value);
      return;
    }
    if (status.kind === "downloading") {
      setOpen((value) => !value);
      return;
    }
  }, [status, runCheck, onRestart]);

  // Render guard — keep the titlebar visually empty when there's nothing to say.
  if (status.kind === "idle" || status.kind === "checking") {
    return null;
  }

  const percent =
    status.kind === "downloading" && status.total && status.total > 0
      ? Math.min(100, Math.round((status.downloaded / status.total) * 100))
      : null;

  const dataState = statusKey(status);

  return (
    <div className="titlebar__update" ref={wrapRef} data-state={dataState}>
      <button
        type="button"
        className="titlebar__update-pill"
        onClick={onPillClick}
        title={pillTitle(status, t)}
      >
        <Icon icon={pillIcon(status)} width={12} height={12} />
        <span className="titlebar__update-label">{pillLabel(status, percent, t)}</span>
        {status.kind === "downloading" && (
          <span className="titlebar__update-bar" aria-hidden="true">
            <span
              className="titlebar__update-bar-fill"
              style={{
                width: percent !== null ? `${percent}%` : undefined,
                // When total is unknown, fall back to an animated indeterminate fill.
                animation:
                  percent === null
                    ? "updateBarIndeterminate 1.4s ease-in-out infinite"
                    : undefined,
              }}
            />
          </span>
        )}
      </button>

      {open && (status.kind === "available" || status.kind === "downloading") && (
        <UpdatePopover
          status={status}
          onInstall={onInstall}
          onDismiss={() => setOpen(false)}
        />
      )}
    </div>
  );
}

function UpdatePopover({
  status,
  onInstall,
  onDismiss,
}: {
  status: Extract<Status, { kind: "available" } | { kind: "downloading" }>;
  onInstall: () => void;
  onDismiss: () => void;
}) {
  const t = useT();
  const info = status.info;
  const isDownloading = status.kind === "downloading";

  const notes = useMemo(() => {
    const body = info.notes?.trim();
    if (!body) return null;
    // Safe rendering — we don't trust the manifest enough to dump HTML/MD into the DOM:
    // a small Markdown subset becomes React text nodes (see parseReleaseNotes).
    return parseReleaseNotes(body);
  }, [info.notes]);

  return (
    <div className="titlebar__update-popover" role="dialog" aria-label={t.app.updateBadge.dialogLabel}>
      <div className="titlebar__update-popover-head">
        <span className="titlebar__update-popover-title">
          {t.app.updateBadge.newVersion(info.version ?? "")}
        </span>
        <span className="titlebar__update-popover-sub">
          {t.app.updateBadge.currentVersion(info.currentVersion)}
        </span>
      </div>
      {notes && (
        <div className="titlebar__update-popover-notes">
          {notes.map((block, i) =>
            block.kind === "heading" ? (
              <p key={i}>
                <strong>{inline(block.text)}</strong>
              </p>
            ) : (
              <p key={i}>
                {block.kind === "item" ? "• " : ""}
                {inline(block.text)}
              </p>
            ),
          )}
        </div>
      )}
      <div className="titlebar__update-popover-actions">
        <button
          type="button"
          className="titlebar__update-popover-btn titlebar__update-popover-btn--ghost"
          onClick={onDismiss}
          disabled={isDownloading}
        >
          {t.app.updateBadge.later}
        </button>
        <button
          type="button"
          className="titlebar__update-popover-btn titlebar__update-popover-btn--primary"
          onClick={onInstall}
          disabled={isDownloading}
        >
          {isDownloading ? t.app.updateBadge.downloading : t.app.updateBadge.install}
        </button>
      </div>
    </div>
  );
}

// ── helpers ──────────────────────────────────────────────────────────────

function statusKey(status: Status): string {
  return status.kind;
}

function pillIcon(status: Status): string {
  switch (status.kind) {
    case "available":
      return "solar:arrow-up-linear";
    case "downloading":
      return "solar:download-minimalistic-linear";
    case "ready":
      return "solar:restart-linear";
    case "error":
      return "solar:danger-triangle-linear";
    default:
      return "solar:refresh-linear";
  }
}

function pillLabel(status: Status, percent: number | null, t: Messages): string {
  const m = t.app.updateBadge;
  switch (status.kind) {
    case "available":
      return m.newVersion(status.info.version ?? "").trim();
    case "downloading":
      return percent !== null ? m.downloadingPercent(percent) : m.downloading;
    case "ready":
      return m.ready;
    case "error":
      return m.failed;
    default:
      return "";
  }
}

function pillTitle(status: Status, t: Messages): string {
  const m = t.app.updateBadge;
  switch (status.kind) {
    case "available":
      return m.availableTitle(status.info.version ?? "");
    case "downloading":
      return m.downloadingTitle;
    case "ready":
      return m.readyTitle;
    case "error":
      return m.failedTitle(status.message);
    default:
      return "";
  }
}
