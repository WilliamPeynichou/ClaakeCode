import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useT } from "../lib/i18n";
import type { FixAvailability } from "../types";

type Resolved = { fixedInVersion: string | null; fixAvailability?: FixAvailability };

/** In-app notice when a ticket of the user becomes resolved (the system notification comes from Rust). */
export function TicketResolvedToast() {
  const t = useT().sections.support;
  const [resolved, setResolved] = useState<Resolved | null>(null);

  useEffect(() => {
    const unlisten = listen<Resolved>("ticket-resolved", (event) => {
      setResolved(event.payload);
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  if (!resolved) return null;
  const availability = resolved.fixAvailability ? t.fixAvailability[resolved.fixAvailability] : null;
  return (
    <div className="ticket-toast" role="status">
      <span>{t.resolvedToast(resolved.fixedInVersion, availability)}</span>
      <button type="button" className="settings-pane__btn" onClick={() => setResolved(null)}>{t.close}</button>
    </div>
  );
}
