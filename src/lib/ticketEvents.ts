import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";

type TicketsChanged = { ticketId: string | null; updatedAtMs: number | null };
const FALLBACK_MS = 60_000;

/** Events are hints: refresh REST data, also when offline or returning to the app. */
export function useTicketRefresh(refresh: () => Promise<void>, enabled = true) {
  const latest = useRef(refresh);
  latest.current = refresh;
  useEffect(() => {
    if (!enabled) return;
    let disposed = false;
    let running = false;
    let pending = false;
    let unlisten: (() => void) | undefined;
    const run = async () => {
      if (disposed) return;
      if (running) { pending = true; return; }
      running = true;
      try {
        do {
          pending = false;
          await latest.current();
        } while (pending && !disposed);
      } finally {
        running = false;
      }
    };
    const trigger = () => { void run().catch(() => {}); };
    void listen<TicketsChanged>("tickets-changed", trigger).then((stop) => {
      if (disposed) stop(); else unlisten = stop;
    }).catch(() => {});
    const interval = window.setInterval(trigger, FALLBACK_MS);
    const visible = () => { if (document.visibilityState === "visible") trigger(); };
    window.addEventListener("focus", trigger);
    document.addEventListener("visibilitychange", visible);
    return () => {
      disposed = true;
      unlisten?.();
      window.clearInterval(interval);
      window.removeEventListener("focus", trigger);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [enabled]);
}
